//! InnerTube WEB_REMIX client (music.youtube.com/youtubei/v1). Signed out, or signed in with the cookies of
//! the user's Google account (kept on this computer, sent only to YouTube).

use super::model::*;
use super::parse;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::time::Duration;

const BASE: &str = "https://music.youtube.com/youtubei/v1/";
pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
/// Used until the real version is read from music.youtube.com (seen 2026-12-16).
pub const FALLBACK_VERSION: &str = "1.20261213.16.00";

pub struct Api {
    http: reqwest::blocking::Client,
    version: Mutex<Option<String>>,
    visitor: Mutex<String>,
    /// (cookie header, SAPISID) of the signed in account
    auth: Mutex<Option<(String, String)>>,
    pub hl: String,
    pub gl: String,
}

pub type Res<T> = Result<T, String>;

impl Api {
    pub fn new(hl: &str, gl: &str) -> Self {
        let http = reqwest::blocking::Client::builder()
            .user_agent(UA)
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("http client");
        Api { http, version: Mutex::new(None), visitor: Mutex::new(String::new()), auth: Mutex::new(None), hl: hl.into(), gl: gl.into() }
    }

    pub fn http(&self) -> &reqwest::blocking::Client {
        &self.http
    }

    /// Use (Some) or stop using (None) the cookies of a Google account.
    pub fn set_cookie(&self, cookie: Option<&str>) {
        *self.auth.lock() = cookie.and_then(|c| crate::account::sapisid(c).map(|s| (c.to_string(), s)));
        self.visitor.lock().clear();
    }

    pub fn signed_in(&self) -> bool {
        self.auth.lock().is_some()
    }

    fn version(&self) -> String {
        if let Some(v) = self.version.lock().clone() {
            return v;
        }
        let v = self
            .http
            .get("https://music.youtube.com/")
            .header("Accept-Language", &self.hl)
            .send()
            .and_then(|r| r.text())
            .ok()
            .and_then(|h| parse::client_version(&h))
            .unwrap_or_else(|| FALLBACK_VERSION.to_string());
        *self.version.lock() = Some(v.clone());
        v
    }

    fn context(&self) -> Value {
        let mut c = json!({"clientName": "WEB_REMIX", "clientVersion": self.version(), "hl": self.hl, "gl": self.gl});
        let vd = self.visitor.lock().clone();
        if !vd.is_empty() {
            c["visitorData"] = json!(vd);
        }
        json!({ "client": c })
    }

    /// POST an endpoint with `body` (context added) and optional query string.
    pub fn call(&self, ep: &str, mut body: Value, query: &str) -> Res<Value> {
        body["context"] = self.context();
        let url = format!("{BASE}{ep}?prettyPrint=false{query}");
        let mut rq = self
            .http
            .post(&url)
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("X-Goog-Visitor-Id", self.visitor.lock().clone());
        if let Some((cookie, sid)) = self.auth.lock().clone() {
            let ts = chrono::Utc::now().timestamp() as u64;
            rq = rq
                .header("Cookie", cookie)
                .header("Authorization", crate::account::auth_header(&sid, ts, "https://music.youtube.com"))
                .header("X-Goog-AuthUser", "0")
                .header("X-Origin", "https://music.youtube.com");
        }
        let r = rq
            .json(&body)
            .send()
            .map_err(|e| format!("không kết nối được YouTube Music ({e})"))?;
        let st = r.status();
        if !st.is_success() {
            return Err(format!("YouTube Music trả lỗi HTTP {}", st.as_u16()));
        }
        let v: Value = r.json().map_err(|e| format!("dữ liệu lạ từ YouTube Music ({e})"))?;
        if let Some(vd) = v.pointer("/responseContext/visitorData").and_then(|x| x.as_str()) {
            let mut cur = self.visitor.lock();
            if cur.is_empty() {
                *cur = vd.to_string();
            }
        }
        Ok(v)
    }

    pub fn browse(&self, browse_id: &str, params: Option<&str>) -> Res<Page> {
        let mut b = json!({ "browseId": browse_id });
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        Ok(parse::page(&self.call("browse", b, "")?))
    }

    pub fn open(&self, e: &Endpoint) -> Res<Page> {
        match e {
            Endpoint::Browse { browse_id, params, .. } => self.browse(browse_id, params.as_deref()),
            Endpoint::Search { query, params } => self.search(query, params.as_deref()),
            _ => Err("không phải trang".into()),
        }
    }

    pub fn browse_more(&self, token: &str) -> Res<Page> {
        let t = urlenc(token);
        Ok(parse::page(&self.call("browse", json!({}), &format!("&ctoken={t}&continuation={t}&type=next"))?))
    }

    pub fn search(&self, query: &str, params: Option<&str>) -> Res<Page> {
        let mut b = json!({ "query": query });
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        let mut p = parse::page(&self.call("search", b, "")?);
        p.chips.retain(|c| !c.0.trim().is_empty());
        Ok(p)
    }

    /// Name, @handle and picture of the signed in account.
    pub fn account_info(&self) -> Res<(String, String, String)> {
        let v = self.call("account/account_menu", json!({}), "")?;
        parse::account(&v).ok_or_else(|| "YouTube Music chưa nhận đăng nhập (cookie hết hạn?)".to_string())
    }

    /// Like (true) or remove the like (false) of a song.
    pub fn like(&self, video_id: &str, on: bool) -> Res<()> {
        self.call(if on { "like/like" } else { "like/removelike" }, json!({ "target": { "videoId": video_id } }), "").map(|_| ())
    }

    /// Whether the signed in user liked a song.
    pub fn liked(&self, video_id: &str) -> Res<bool> {
        let v = self.call("next", json!({ "videoId": video_id, "isAudioOnly": true }), "")?;
        Ok(parse::like_status(&v).unwrap_or(false))
    }

    pub fn suggestions(&self, input: &str) -> Res<Suggest> {
        Ok(parse::suggestions(&self.call("music/get_search_suggestions", json!({ "input": input }), "")?))
    }

    /// Up next for a song (radio when `playlist_id` is None).
    pub fn next(&self, video_id: &str, playlist_id: Option<&str>, params: Option<&str>) -> Res<WatchNext> {
        let mut b = json!({ "videoId": video_id, "isAudioOnly": true, "enablePersistentPlaylistPanel": true });
        b["playlistId"] = json!(playlist_id.map(|s| s.to_string()).unwrap_or_else(|| format!("RDAMVM{video_id}")));
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        Ok(parse::watch_next(&self.call("next", b, "")?))
    }

    /// Whole playlist (or mix) as a queue.
    pub fn next_playlist(&self, playlist_id: &str, params: Option<&str>) -> Res<WatchNext> {
        let mut b = json!({ "playlistId": playlist_id, "isAudioOnly": true, "enablePersistentPlaylistPanel": true });
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        Ok(parse::watch_next(&self.call("next", b, "")?))
    }

    pub fn next_more(&self, token: &str, playlist_id: Option<&str>) -> Res<WatchNext> {
        let mut b = json!({ "continuation": token, "isAudioOnly": true, "enablePersistentPlaylistPanel": true });
        if let Some(p) = playlist_id {
            b["playlistId"] = json!(p);
        }
        Ok(parse::watch_next(&self.call("next", b, "")?))
    }

    pub fn lyrics(&self, browse_id: &str) -> Res<Option<(String, String)>> {
        Ok(parse::lyrics(&self.call("browse", json!({ "browseId": browse_id }), "")?))
    }

    pub fn get_bytes(&self, url: &str) -> Res<Vec<u8>> {
        let r = self.http.get(url).send().map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status().as_u16()));
        }
        r.bytes().map(|b| b.to_vec()).map_err(|e| e.to_string())
    }
}

pub fn urlenc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

#[cfg(test)]
mod online {
    //! Live calls to YouTube Music. Run with `cargo test -- --ignored` (CI job "online").
    use super::*;

    #[test]
    #[ignore]
    fn live_pages() {
        let a = Api::new("vi", "VN");
        let home = a.browse("FEmusic_home", None).unwrap();
        assert!(home.shelves.len() >= 2, "home shelves");
        if let Some(c) = &home.continuation {
            let more = a.browse_more(c).unwrap();
            println!("home more: {} shelves", more.shelves.len());
            assert!(!more.shelves.is_empty(), "home continuation");
        }
        let s = a.search("Paris in the Rain Lauv", None).unwrap();
        let songs: Vec<_> = s.shelves.iter().flat_map(|x| x.items.iter()).filter_map(|i| i.song.clone()).collect();
        assert!(!songs.is_empty(), "search songs");
        assert!(!s.chips.is_empty(), "search chips");
        let f = a.open(&s.chips[0].1).unwrap();
        assert!(!f.shelves.is_empty(), "filtered search");
        let w = a.next(&songs[0].id, None, None).unwrap();
        assert!(w.songs.len() > 5, "radio");
        if let Some(c) = &w.continuation {
            let m = a.next_more(c, w.playlist_id.as_deref()).unwrap();
            println!("radio more: {}", m.songs.len());
            assert!(!m.songs.is_empty(), "radio continuation");
        }
        if let Some(l) = &w.lyrics_id {
            println!("lyrics: {:?}", a.lyrics(l).unwrap().map(|x| x.0.len()));
        }
        let pl = a.browse("VLPLL6O4RnjOZCVbxKNDznzuBYtI9cQfFmkY", None).unwrap();
        assert!(!pl.songs().is_empty(), "playlist");
        if let Some(c) = &pl.continuation {
            let more = a.browse_more(c).unwrap();
            println!("playlist more: {}", more.songs().len());
        }
        println!("suggest {:?}", a.suggestions("son tung").unwrap());
    }
}
