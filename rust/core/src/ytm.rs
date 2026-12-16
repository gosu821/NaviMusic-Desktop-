//! YouTube Music (InnerTube WEB_REMIX): tim bai, danh sach phat tu dong (bai tiep theo),
//! va giao tiep voi ytm-rs nhu mot chuong trinh rieng qua cong ws://127.0.0.1:26540.

use crate::util::json_esc;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub thumb: String,
    pub duration_sec: i64,
    /// Vi tri trong hang cho cua ytm-rs (up_next), -1 neu khong co.
    pub index: i64,
}

/// Anh chup trang thai ytm-rs gui qua WebSocket (Settings > Connections > Stream Deck).
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: String,
    pub playing: bool,
    pub position_sec: i64,
    pub duration_sec: i64,
    pub volume: f32,
    pub up_next: Vec<Song>,
    /// ytm-rs co gui hang cho (tu ban 0.4.3 nightly; 0.4.2 chua co up_next / enqueue / jump).
    pub has_queue: bool,
}

impl Snap {
    pub fn next(&self) -> Option<&Song> {
        self.up_next.first()
    }
}

pub const PORT: u16 = 26540;
/// Bo loc "Bai hat" khi tim (chip Songs tren music.youtube.com).
pub const SONGS_FILTER: &str = "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D";
/// Phien ban client WEB_REMIX du phong.
pub const CLIENT_VERSION: &str = "1.20261006.10.00";
pub const ORIGIN: &str = "https://music.youtube.com";
pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

fn s(o: &Value, k: &str) -> String {
    o.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}
fn l(o: &Value, k: &str) -> i64 {
    o.get(k).and_then(Value::as_i64).unwrap_or(0)
}

/// Duong dan trong JSON: chuoi = khoa, so = chi so mang.
pub fn path<'a>(o: &'a Value, p: &[PathKey]) -> Option<&'a Value> {
    let mut cur = o;
    for k in p {
        cur = match k {
            PathKey::K(k) => cur.get(*k)?,
            PathKey::I(i) => cur.get(*i)?,
        };
    }
    Some(cur)
}

#[derive(Clone, Copy)]
pub enum PathKey {
    K(&'static str),
    I(usize),
}
use PathKey::{I, K};

pub fn parse_snapshot(json: &str) -> Option<Snap> {
    let o: Value = serde_json::from_str(json).ok()?;
    if !o.is_object() {
        return None;
    }
    let mut sn = Snap {
        id: s(&o, "id"),
        title: s(&o, "title"),
        artist: s(&o, "artist"),
        album: s(&o, "album"),
        cover_url: s(&o, "cover_url"),
        playing: o.get("playing").and_then(Value::as_bool).unwrap_or(false),
        position_sec: l(&o, "position"),
        duration_sec: l(&o, "duration"),
        volume: o.get("volume").and_then(Value::as_f64).unwrap_or(1.0) as f32,
        ..Default::default()
    };
    if let Some(arr) = o.get("up_next").and_then(Value::as_array) {
        sn.has_queue = true;
        for it in arr {
            sn.up_next.push(Song {
                id: s(it, "id"),
                title: s(it, "title"),
                artist: s(it, "artist"),
                thumb: s(it, "cover_url"),
                duration_sec: l(it, "duration"),
                index: l(it, "index"),
                ..Default::default()
            });
        }
    }
    Some(sn)
}

/// Lenh gui ytm-rs: toggle, next, prev.
pub fn cmd(c: &str) -> String {
    format!("{{\"cmd\":\"{}\"}}", json_esc(c))
}
pub fn enqueue(id: &str, next: bool) -> String {
    format!(
        "{{\"cmd\":\"enqueue\",\"value\":\"{}\",\"next\":{}}}",
        json_esc(id),
        next
    )
}
pub fn jump(index: i64, id: &str) -> String {
    format!(
        "{{\"cmd\":\"jump\",\"value\":{},\"id\":\"{}\"}}",
        index,
        json_esc(id)
    )
}

fn context(hl: &str, gl: &str) -> String {
    format!(
        "{{\"client\":{{\"clientName\":\"WEB_REMIX\",\"clientVersion\":\"{CLIENT_VERSION}\",\"hl\":\"{hl}\",\"gl\":\"{gl}\"}}}}"
    )
}

/// Than yeu cau tim bai (POST music.youtube.com/youtubei/v1/search).
pub fn search_body(query: &str) -> String {
    format!(
        "{{\"context\":{},\"query\":\"{}\",\"params\":\"{}\"}}",
        context("vi", "VN"),
        json_esc(query),
        SONGS_FILTER
    )
}

/// Than yeu cau danh sach phat tu dong theo bai (POST youtubei/v1/next): "radio" cua bai dang nghe.
pub fn next_body(video_id: &str) -> String {
    format!(
        "{{\"context\":{},\"videoId\":\"{id}\",\"playlistId\":\"RDAMVM{id}\",\"isAudioOnly\":true,\"enablePersistentPlaylistPanel\":true,\"tunerSettingValue\":\"AUTOMIX_SETTING_NORMAL\"}}",
        context("vi", "VN"),
        id = json_esc(video_id)
    )
}

pub fn parse_duration(t: &str) -> i64 {
    let t = t.trim();
    let p: Vec<&str> = t.split(':').collect();
    if !(2..=3).contains(&p.len())
        || p[0].is_empty()
        || p[0].len() > 2
        || !p.iter().all(|x| x.bytes().all(|b| b.is_ascii_digit()))
    {
        return 0;
    }
    if p[1..].iter().any(|x| x.len() != 2) {
        return 0;
    }
    p.iter()
        .fold(0, |s, x| s * 60 + x.parse::<i64>().unwrap_or(0))
}

/// Cac bai trong ket qua tim (bo loc Bai hat).
pub fn parse_search(json: &str) -> Vec<Song> {
    let mut o = Vec::new();
    let Ok(d) = serde_json::from_str::<Value>(json) else {
        return o;
    };
    let p = [
        K("contents"),
        K("tabbedSearchResultsRenderer"),
        K("tabs"),
        I(0),
        K("tabRenderer"),
        K("content"),
        K("sectionListRenderer"),
        K("contents"),
    ];
    let Some(secs) = path(&d, &p).and_then(Value::as_array) else {
        return o;
    };
    for sec in secs {
        let Some(items) =
            path(sec, &[K("musicShelfRenderer"), K("contents")]).and_then(Value::as_array)
        else {
            continue;
        };
        for it in items {
            if let Some(r) = it.get("musicResponsiveListItemRenderer") {
                if let Some(s) = row(r) {
                    o.push(s);
                }
            }
        }
    }
    o
}

fn row(r: &Value) -> Option<Song> {
    let c0 = path(
        r,
        &[
            K("flexColumns"),
            I(0),
            K("musicResponsiveListItemFlexColumnRenderer"),
            K("text"),
            K("runs"),
        ],
    )?
    .as_array()?;
    let first = c0.first()?;
    let mut sg = Song {
        title: s(first, "text"),
        index: -1,
        ..Default::default()
    };
    sg.id = path(r, &[K("playlistItemData"), K("videoId")])
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if sg.id.is_empty() {
        sg.id = path(
            first,
            &[K("navigationEndpoint"), K("watchEndpoint"), K("videoId")],
        )
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    }
    if sg.id.is_empty() || sg.title.is_empty() {
        return None;
    }
    if let Some(c1) = path(
        r,
        &[
            K("flexColumns"),
            I(1),
            K("musicResponsiveListItemFlexColumnRenderer"),
            K("text"),
            K("runs"),
        ],
    )
    .and_then(Value::as_array)
    {
        let mut art = String::new();
        let mut in_art = true;
        for run in c1 {
            let t = s(run, "text");
            if t.trim() == "•" {
                in_art = false;
                continue;
            }
            let page = path(
                run,
                &[
                    K("navigationEndpoint"),
                    K("browseEndpoint"),
                    K("browseEndpointContextSupportedConfigs"),
                    K("browseEndpointContextMusicConfig"),
                    K("pageType"),
                ],
            )
            .and_then(Value::as_str)
            .unwrap_or("");
            if in_art {
                if !(art.is_empty() && (t == "Song" || t == "Bài hát")) {
                    art.push_str(&t);
                }
                continue;
            }
            if page == "MUSIC_PAGE_TYPE_ALBUM" {
                sg.album = t;
            } else if sg.duration_sec == 0 && parse_duration(&t) > 0 {
                sg.duration_sec = parse_duration(&t);
            }
        }
        sg.artist = art.trim().to_string();
    }
    if let Some(th) = path(
        r,
        &[
            K("thumbnail"),
            K("musicThumbnailRenderer"),
            K("thumbnail"),
            K("thumbnails"),
        ],
    )
    .and_then(Value::as_array)
    {
        if let Some(lst) = th.last() {
            sg.thumb = s(lst, "url");
        }
    }
    Some(sg)
}

fn runs_text(v: Option<&Value>) -> String {
    v.and_then(|x| x.get("runs"))
        .and_then(Value::as_array)
        .map_or(String::new(), |r| r.iter().map(|x| s(x, "text")).collect())
}

/// Danh sach phat tu dong (youtubei/v1/next): moi `playlistPanelVideoRenderer` trong cay JSON, theo thu tu.
/// Tim de quy de khong vo khi YouTube doi lop boc ben ngoai.
pub fn parse_next(json: &str) -> Vec<Song> {
    let mut o = Vec::new();
    let Ok(d) = serde_json::from_str::<Value>(json) else {
        return o;
    };
    fn walk(v: &Value, o: &mut Vec<Song>) {
        match v {
            Value::Object(m) => {
                if let Some(r) = m.get("playlistPanelVideoRenderer") {
                    if let Some(sg) = panel_row(r) {
                        if !o.iter().any(|x: &Song| x.id == sg.id) {
                            o.push(sg);
                        }
                    }
                    return;
                }
                for (_, x) in m {
                    walk(x, o);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, o)),
            _ => {}
        }
    }
    walk(&d, &mut o);
    o
}

fn panel_row(r: &Value) -> Option<Song> {
    let id = s(r, "videoId");
    let title = runs_text(r.get("title"));
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let mut sg = Song {
        id,
        title,
        index: -1,
        ..Default::default()
    };
    // longBylineText: "Ca si • Album • Nam" (ca si truoc dau cham dau tien)
    if let Some(runs) = r
        .get("longBylineText")
        .or_else(|| r.get("shortBylineText"))
        .and_then(|x| x.get("runs"))
        .and_then(Value::as_array)
    {
        let mut art = String::new();
        let mut in_art = true;
        for run in runs {
            let t = s(run, "text");
            if t.trim() == "•" {
                in_art = false;
                continue;
            }
            let page = path(
                run,
                &[
                    K("navigationEndpoint"),
                    K("browseEndpoint"),
                    K("browseEndpointContextSupportedConfigs"),
                    K("browseEndpointContextMusicConfig"),
                    K("pageType"),
                ],
            )
            .and_then(Value::as_str)
            .unwrap_or("");
            if in_art {
                art.push_str(&t);
            } else if page == "MUSIC_PAGE_TYPE_ALBUM" && sg.album.is_empty() {
                sg.album = t;
            }
        }
        sg.artist = art.trim().to_string();
    }
    sg.duration_sec = parse_duration(&runs_text(r.get("lengthText")));
    if let Some(th) = path(r, &[K("thumbnail"), K("thumbnails")]).and_then(Value::as_array) {
        if let Some(lst) = th.last() {
            sg.thumb = s(lst, "url");
        }
    }
    Some(sg)
}

/// Anh bia to hon: link googleusercontent "=w60-h60-..." => "=w544-h544-...".
pub fn big_thumb(url: &str) -> String {
    if let Some(i) = url.rfind("=w") {
        if url.contains("googleusercontent.com") || url.contains("ggpht.com") {
            return format!("{}=w544-h544-l90-rj", &url[..i]);
        }
    }
    url.to_string()
}
