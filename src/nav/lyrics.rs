//! Timed lyrics, same sources and scoring as the Android app:
//! Musixmatch (free desktop token) -> LRCLIB -> NetEase. A source scoring >= 85 wins at once,
//! otherwise the best one scoring >= 45.

use crate::nav::lrc::{self, LrcCand, LrcLine};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

const UA: &str = "NaviMusicDesktop (ESP32 lyrics; Windows)";

static HTTP: LazyLock<reqwest::blocking::Client> =
    LazyLock::new(|| reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).user_agent(UA).build().expect("http"));

type Found = (Option<Vec<LrcLine>>, String);
static CACHE: LazyLock<Mutex<HashMap<String, Found>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn get(url: &str, hdr: &[(&str, &str)]) -> Option<String> {
    let mut rq = HTTP.get(url);
    for (k, v) in hdr {
        rq = rq.header(*k, *v);
    }
    let r = rq.send().ok()?;
    if !r.status().is_success() {
        return None;
    }
    r.text().ok()
}

fn e(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn sv(o: &Value, k: &str) -> String {
    o.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
}
fn nv(o: &Value, k: &str) -> i64 {
    o.get(k).and_then(|v| v.as_i64()).unwrap_or(0)
}

/// (lines, "source · khớp N%") or (None, "") when nothing fits.
pub fn fetch(title0: &str, artist0: &str, album: &str, dur_ms: i64) -> Found {
    let title = lrc::clean_title(title0);
    let artist = lrc::clean_artist(artist0);
    if title.trim().is_empty() {
        return (None, String::new());
    }
    let key = format!("{title}|{artist}|{}", dur_ms / 1000);
    if let Some(c) = CACHE.lock().get(&key) {
        return c.clone();
    }
    let dur_s = dur_ms / 1000;
    let mut best: Option<LrcCand> = None;
    let mut best_sc = -1;
    type Src<'a> = (&'a str, Box<dyn Fn() -> Option<LrcCand> + 'a>);
    let srcs: Vec<Src> = vec![
        ("Musixmatch", Box::new(|| musixmatch(&title, &artist, dur_s))),
        ("LRCLIB", Box::new(|| lrclib(&title, &artist, album, dur_s, dur_ms))),
        ("NetEase", Box::new(|| netease(&title, &artist, dur_ms))),
    ];
    for (_name, run) in srcs {
        let Some(c) = run() else { continue };
        let sc = lrc::score(&c, dur_ms);
        if sc > best_sc {
            best = Some(c);
            best_sc = sc;
        }
        if sc >= 85 {
            break;
        }
    }
    let res = match best {
        Some(b) if best_sc >= 45 => (Some(b.lines.into_iter().take(220).collect()), format!("{} · khớp {best_sc}%", b.src)),
        _ => (None, String::new()),
    };
    let mut c = CACHE.lock();
    if c.len() > 50 {
        c.clear();
    }
    c.insert(key, res.clone());
    res
}

// ------------------------------------------------------------ Musixmatch
const MX: &str = "https://apic-desktop.musixmatch.com/ws/1.1/";
const MX_H: &[(&str, &str)] = &[("Cookie", "AWSELB=0; AWSELBCORS=0"), ("Accept", "application/json")];
static MX_TOK: LazyLock<Mutex<(String, Option<Instant>)>> = LazyLock::new(|| Mutex::new((String::new(), None)));

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn mx_token(force: bool) -> Option<String> {
    {
        let t = MX_TOK.lock();
        if !force && !t.0.is_empty() && t.1.is_some_and(|a| a.elapsed() < Duration::from_secs(540)) {
            return Some(t.0.clone());
        }
    }
    let r = get(&format!("{MX}token.get?user_language=en&app_id=web-desktop-app-v1.0&t={}", now_ms()), MX_H)?;
    let d: Value = serde_json::from_str(&r).ok()?;
    let m = &d["message"];
    if m["header"]["status_code"].as_i64() != Some(200) {
        return None;
    }
    let t = m["body"]["user_token"].as_str().unwrap_or("").to_string();
    if t.trim().is_empty() || t.starts_with("UpgradedUnitedToken") {
        return None;
    }
    *MX_TOK.lock() = (t.clone(), Some(Instant::now()));
    Some(t)
}

fn mx_call(ep: &str, q: &str) -> Option<Value> {
    for attempt in 0..2 {
        let tok = mx_token(attempt == 1)?;
        let r = get(&format!("{MX}{ep}?{q}&app_id=web-desktop-app-v1.0&usertoken={}&t={}", e(&tok), now_ms()), MX_H)?;
        let d: Value = serde_json::from_str(&r).ok()?;
        let m = &d["message"];
        let code = m["header"]["status_code"].as_i64().unwrap_or(0);
        if code == 401 {
            MX_TOK.lock().0.clear();
            continue;
        }
        if code != 200 || !m["body"].is_object() {
            return None;
        }
        return Some(m["body"].clone());
    }
    None
}

fn musixmatch(title: &str, artist: &str, dur_s: i64) -> Option<LrcCand> {
    let sb = mx_call("track.search", &format!("q={}&page_size=6&page=1", e(format!("{title} {artist}").trim())))?;
    let mut best = (0i64, 0i64, 0f64);
    for it in sb["track_list"].as_array()? {
        let t = &it["track"];
        if nv(t, "has_subtitles") != 1 {
            continue;
        }
        let st = lrc::sim(title, &sv(t, "track_name"));
        let sa = if artist.trim().is_empty() { 0.7 } else { lrc::sim(artist, &sv(t, "artist_name")) };
        if st < 0.7 || sa < 0.5 {
            continue;
        }
        let len = nv(t, "track_length") * 1000;
        let mut sc = st * 2.0 + sa;
        if dur_s > 0 && len > 0 {
            sc -= 1.5f64.min((len / 1000 - dur_s).abs() as f64 / 10.0);
        }
        if sc > best.2 {
            best = (nv(t, "track_id"), len, sc);
        }
    }
    if best.0 == 0 {
        return None;
    }
    let lb = mx_call("track.subtitle.get", &format!("track_id={}&subtitle_format=lrc", best.0))?;
    let body = sv(&lb["subtitle"], "subtitle_body");
    if body.trim().is_empty() { None } else { lrc::cand(&body, "Musixmatch", best.1) }
}

// ------------------------------------------------------------ LRCLIB
fn lrclib_cand(o: &Value) -> Option<LrcCand> {
    if !o.is_object() || o["instrumental"].as_bool() == Some(true) {
        return None;
    }
    let s = sv(o, "syncedLyrics");
    if s.trim().is_empty() {
        return None;
    }
    let dur = o["duration"].as_f64().unwrap_or(0.0);
    lrc::cand(&s, "LRCLIB", (dur * 1000.0) as i64)
}

fn lrclib(title: &str, artist: &str, album: &str, dur_s: i64, dur_ms: i64) -> Option<LrcCand> {
    let b = "https://lrclib.net/api/";
    let mut q = format!("get?track_name={}&artist_name={}", e(title), e(artist));
    if !album.trim().is_empty() {
        q += &format!("&album_name={}", e(album));
    }
    if dur_s > 0 {
        q += &format!("&duration={dur_s}");
    }
    if let Some(r1) = get(&format!("{b}{q}"), &[])
        && let Ok(v) = serde_json::from_str::<Value>(&r1)
        && let Some(c) = lrclib_cand(&v)
    {
        return Some(c);
    }
    let a = if artist.trim().is_empty() { String::new() } else { format!("&artist_name={}", e(artist)) };
    let r2 = get(&format!("{b}search?track_name={}{a}", e(title)), &[])?;
    let v: Value = serde_json::from_str(&r2).ok()?;
    let mut best: Option<LrcCand> = None;
    let mut best_d = i64::MAX;
    for o in v.as_array()? {
        let Some(c) = lrclib_cand(o) else { continue };
        let dd = if dur_ms > 0 && c.rep_dur_ms > 0 { (c.rep_dur_ms - dur_ms).abs() } else { 0 };
        if dur_ms > 0 && dd > 6000 {
            continue;
        }
        if dd < best_d {
            best_d = dd;
            best = Some(c);
        }
    }
    best
}

// ------------------------------------------------------------ NetEase
const NE_H: &[(&str, &str)] = &[("Referer", "https://music.163.com/"), ("Cookie", "appver=2.0.2; os=pc")];

fn netease(title: &str, artist: &str, dur_ms: i64) -> Option<LrcCand> {
    let sr = get(
        &format!(
            "https://music.163.com/api/search/get/web?csrf_token=&hlpretag=&hlposttag=&s={}&type=1&offset=0&total=true&limit=8",
            e(format!("{title} {artist}").trim())
        ),
        NE_H,
    )?;
    let d: Value = serde_json::from_str(&sr).ok()?;
    let mut best = (0i64, 0i64, 0f64);
    for o in d["result"]["songs"].as_array()? {
        let art = o["artists"].get(0).map(|a| sv(a, "name")).unwrap_or_default();
        let st = lrc::sim(title, &sv(o, "name"));
        let sa = if artist.trim().is_empty() { 0.7 } else { lrc::sim(artist, &art) };
        if st < 0.7 || sa < 0.5 {
            continue;
        }
        let len = nv(o, "duration");
        let mut sc = st * 2.0 + sa;
        if dur_ms > 0 && len > 0 {
            sc -= 1.5f64.min((len - dur_ms).abs() as f64 / 10000.0);
        }
        if sc > best.2 {
            best = (nv(o, "id"), len, sc);
        }
    }
    if best.0 == 0 {
        return None;
    }
    let lr = get(&format!("https://music.163.com/api/song/lyric?id={}&lv=1&kv=1&tv=-1", best.0), NE_H)?;
    let d: Value = serde_json::from_str(&lr).ok()?;
    let txt = sv(&d["lrc"], "lyric");
    if txt.trim().is_empty() { None } else { lrc::cand(&txt, "NetEase", best.1) }
}
