//! Tra loi co thoi gian, cung nguon va cach cham diem voi app Android va ban C#:
//! Musixmatch (token mien phi nhu app desktop) -> LRCLIB -> NetEase. Nguon >= 85 diem dung ngay,
//! khong thi lay diem cao nhat (>= 45). HTTP that do app Windows cung cap qua trait `Http`.

use crate::lrc::{self, LrcCand, LrcLine};
use crate::util::url_enc as e;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// GET tra Ok(None) khi HTTP khong thanh cong, Err khi loi mang.
pub trait Http: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Option<String>, String>;
}

pub type Found = (Option<Vec<LrcLine>>, String);

#[derive(Default)]
pub struct Lyrics {
    cache: Mutex<HashMap<String, Found>>,
    mx: Mutex<(String, Option<Instant>)>,
}

const MX: &str = "https://apic-desktop.musixmatch.com/ws/1.1/";
const MX_H: &[(&str, &str)] = &[
    ("Cookie", "AWSELB=0; AWSELBCORS=0"),
    ("Accept", "application/json"),
];
const NE_H: &[(&str, &str)] = &[
    ("Referer", "https://music.163.com/"),
    ("Cookie", "appver=2.0.2; os=pc"),
];

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
fn st<'a>(o: &'a Value, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}
fn lg(o: &Value, k: &str) -> i64 {
    o.get(k).and_then(Value::as_i64).unwrap_or(0)
}
fn json(s: &str) -> Result<Value, String> {
    serde_json::from_str(s).map_err(|x| x.to_string())
}

impl Lyrics {
    pub fn fetch(
        &self,
        http: &dyn Http,
        title0: &str,
        artist0: &str,
        album: &str,
        dur_ms: i64,
    ) -> Found {
        let title = lrc::clean_title(title0);
        let artist = lrc::clean_artist(artist0);
        if title.trim().is_empty() {
            return (None, String::new());
        }
        let key = format!("{title}|{artist}|{}", dur_ms / 1000);
        if let Some(c) = self.cache.lock().unwrap().get(&key) {
            return c.clone();
        }
        let dur_s = dur_ms / 1000;
        let mut best: Option<LrcCand> = None;
        let mut best_sc = -1;
        type Src<'a> = (
            &'a str,
            Box<dyn Fn() -> Result<Option<LrcCand>, String> + 'a>,
        );
        let srcs: Vec<Src> = vec![
            (
                "Musixmatch",
                Box::new(|| self.musixmatch(http, &title, &artist, dur_s)),
            ),
            (
                "LRCLIB",
                Box::new(|| lrclib(http, &title, &artist, album, dur_s, dur_ms)),
            ),
            (
                "NetEase",
                Box::new(|| netease(http, &title, &artist, dur_ms)),
            ),
        ];
        for (name, run) in srcs {
            let c = match run() {
                Ok(c) => c,
                Err(x) => {
                    crate::log::add("LỜI", &format!("{name} lỗi: {x}"));
                    None
                }
            };
            let Some(c) = c else { continue };
            let sc = lrc::score(&c, dur_ms);
            if sc > best_sc {
                best = Some(c);
                best_sc = sc;
            }
            if sc >= 85 {
                break;
            }
        }
        let res: Found = match best {
            Some(b) if best_sc >= 45 => (
                Some(b.lines.into_iter().take(220).collect()),
                format!("{} · khớp {}%", b.src, best_sc),
            ),
            _ => (None, String::new()),
        };
        let mut c = self.cache.lock().unwrap();
        if c.len() > 50 {
            c.clear();
        }
        c.insert(key, res.clone());
        res
    }

    // ------------------------------------------------------------ Musixmatch
    fn mx_token(&self, http: &dyn Http, force: bool) -> Result<Option<String>, String> {
        {
            let m = self.mx.lock().unwrap();
            if !force
                && !m.0.is_empty()
                && m.1
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(9 * 60))
            {
                return Ok(Some(m.0.clone()));
            }
        }
        self.mx.lock().unwrap().0.clear();
        let url = format!(
            "{MX}token.get?user_language=en&app_id=web-desktop-app-v1.0&t={}",
            now_ms()
        );
        let Some(r) = http.get(&url, MX_H)? else {
            return Ok(None);
        };
        let d = json(&r)?;
        let m = &d["message"];
        let code = m["header"]["status_code"].as_i64().unwrap_or(0);
        let t = if code == 200 {
            m["body"]["user_token"].as_str().unwrap_or("")
        } else {
            ""
        };
        if t.trim().is_empty() || t.starts_with("UpgradedUnitedToken") {
            return Ok(None);
        }
        *self.mx.lock().unwrap() = (t.to_string(), Some(Instant::now()));
        Ok(Some(t.to_string()))
    }

    fn mx_call(&self, http: &dyn Http, ep: &str, q: &str) -> Result<Option<Value>, String> {
        for attempt in 0..2 {
            let Some(tok) = self.mx_token(http, attempt == 1)? else {
                return Ok(None);
            };
            let url = format!(
                "{MX}{ep}?{q}&app_id=web-desktop-app-v1.0&usertoken={}&t={}",
                e(&tok),
                now_ms()
            );
            let Some(r) = http.get(&url, MX_H)? else {
                return Ok(None);
            };
            let d = json(&r)?;
            let m = &d["message"];
            let code = m["header"]["status_code"].as_i64().unwrap_or(0);
            if code == 401 {
                self.mx.lock().unwrap().0.clear();
                continue;
            }
            let b = &m["body"];
            if code != 200 || !b.is_object() {
                return Ok(None);
            }
            return Ok(Some(b.clone()));
        }
        Ok(None)
    }

    fn musixmatch(
        &self,
        http: &dyn Http,
        title: &str,
        artist: &str,
        dur_s: i64,
    ) -> Result<Option<LrcCand>, String> {
        let q = format!(
            "q={}&page_size=6&page=1",
            e(format!("{title} {artist}").trim())
        );
        let Some(sb) = self.mx_call(http, "track.search", &q)? else {
            return Ok(None);
        };
        let Some(list) = sb.get("track_list").and_then(Value::as_array) else {
            return Ok(None);
        };
        let (mut best_id, mut best_len, mut best_sc) = (0i64, 0i64, 0f64);
        for it in list {
            let Some(t) = it.get("track") else { continue };
            if lg(t, "has_subtitles") != 1 {
                continue;
            }
            let s_t = lrc::sim(title, st(t, "track_name"));
            let s_a = if artist.trim().is_empty() {
                0.7
            } else {
                lrc::sim(artist, st(t, "artist_name"))
            };
            if s_t < 0.7 || s_a < 0.5 {
                continue;
            }
            let len = lg(t, "track_length") * 1000;
            let mut sc = s_t * 2.0 + s_a;
            if dur_s > 0 && len > 0 {
                sc -= 1.5f64.min((len / 1000 - dur_s).abs() as f64 / 10.0);
            }
            if sc > best_sc {
                best_sc = sc;
                best_id = lg(t, "track_id");
                best_len = len;
            }
        }
        if best_id == 0 {
            return Ok(None);
        }
        let Some(lb) = self.mx_call(
            http,
            "track.subtitle.get",
            &format!("track_id={best_id}&subtitle_format=lrc"),
        )?
        else {
            return Ok(None);
        };
        let body = lb
            .get("subtitle")
            .map(|s| st(s, "subtitle_body"))
            .unwrap_or("");
        Ok(if body.trim().is_empty() {
            None
        } else {
            lrc::cand(body, "Musixmatch", best_len)
        })
    }
}

// ------------------------------------------------------------ LRCLIB
fn lrclib(
    http: &dyn Http,
    title: &str,
    artist: &str,
    album: &str,
    dur_s: i64,
    dur_ms: i64,
) -> Result<Option<LrcCand>, String> {
    let b = "https://lrclib.net/api/";
    let mut q = format!("get?track_name={}&artist_name={}", e(title), e(artist));
    if !album.trim().is_empty() {
        q += &format!("&album_name={}", e(album));
    }
    if dur_s > 0 {
        q += &format!("&duration={dur_s}");
    }
    // ban "get" khop ten + thoi luong nhung loi co the lech (vd dong cuoi qua thoi luong bai);
    // khi diem chua cao thi xem them ket qua tim va lay ban tot hon
    let mut got: Option<LrcCand> = None;
    if let Some(r1) = http.get(&format!("{b}{q}"), &[])? {
        if let Some(c) = lrclib_cand(&json(&r1)?) {
            if lrc::score(&c, dur_ms) >= 85 {
                return Ok(Some(c));
            }
            got = Some(c);
        }
    }
    let mut u = format!("{b}search?track_name={}", e(title));
    if !artist.trim().is_empty() {
        u += &format!("&artist_name={}", e(artist));
    }
    let Some(r2) = http.get(&u, &[])? else {
        return Ok(got);
    };
    let d = json(&r2)?;
    let Some(arr) = d.as_array() else {
        return Ok(got);
    };
    let mut best = None;
    let mut best_d = i64::MAX;
    for o in arr {
        let Some(c) = lrclib_cand(o) else { continue };
        let dd = if dur_ms > 0 && c.rep_dur_ms > 0 {
            (c.rep_dur_ms - dur_ms).abs()
        } else {
            0
        };
        if dur_ms > 0 && dd > 6000 {
            continue;
        }
        if dd < best_d {
            best_d = dd;
            best = Some(c);
        }
    }
    Ok(match (got, best) {
        (Some(g), Some(s)) => Some(if lrc::score(&s, dur_ms) > lrc::score(&g, dur_ms) {
            s
        } else {
            g
        }),
        (g, s) => s.or(g),
    })
}

fn lrclib_cand(o: &Value) -> Option<LrcCand> {
    if !o.is_object() || o.get("instrumental").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let s = st(o, "syncedLyrics");
    if s.trim().is_empty() {
        return None;
    }
    let dur = o.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
    lrc::cand(s, "LRCLIB", (dur * 1000.0) as i64)
}

// ------------------------------------------------------------ NetEase
fn netease(
    http: &dyn Http,
    title: &str,
    artist: &str,
    dur_ms: i64,
) -> Result<Option<LrcCand>, String> {
    let u = format!(
        "https://music.163.com/api/search/get/web?csrf_token=&hlpretag=&hlposttag=&s={}&type=1&offset=0&total=true&limit=8",
        e(format!("{title} {artist}").trim())
    );
    let Some(sr) = http.get(&u, NE_H)? else {
        return Ok(None);
    };
    let d = json(&sr)?;
    let Some(songs) = d
        .get("result")
        .and_then(|r| r.get("songs"))
        .and_then(Value::as_array)
    else {
        return Ok(None);
    };
    let (mut best_id, mut best_len, mut best_sc) = (0i64, 0i64, 0f64);
    for o in songs {
        let art = o
            .get("artists")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .map(|a| st(a, "name"))
            .unwrap_or("");
        let s_t = lrc::sim(title, st(o, "name"));
        let s_a = if artist.trim().is_empty() {
            0.7
        } else {
            lrc::sim(artist, art)
        };
        if s_t < 0.7 || s_a < 0.5 {
            continue;
        }
        let len = lg(o, "duration");
        let mut sc = s_t * 2.0 + s_a;
        if dur_ms > 0 && len > 0 {
            sc -= 1.5f64.min((len - dur_ms).abs() as f64 / 10000.0);
        }
        if sc > best_sc {
            best_sc = sc;
            best_id = lg(o, "id");
            best_len = len;
        }
    }
    if best_id == 0 {
        return Ok(None);
    }
    let Some(lr) = http.get(
        &format!("https://music.163.com/api/song/lyric?id={best_id}&lv=1&kv=1&tv=-1"),
        NE_H,
    )?
    else {
        return Ok(None);
    };
    let d = json(&lr)?;
    let txt = d.get("lrc").map(|l| st(l, "lyric")).unwrap_or("");
    Ok(if txt.trim().is_empty() {
        None
    } else {
        lrc::cand(txt, "NetEase", best_len)
    })
}
