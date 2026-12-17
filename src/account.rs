//! Google account for YouTube Music: cookies saved only on this computer
//! (%APPDATA%\NaviMusicDesktop\account.json), sent only to YouTube.
//! Sign in happens in a separate window (`--login`, WebView2) or by copying the sign-in of a browser (yt-dlp).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Account {
    /// "name=value; name2=value2" for music.youtube.com
    pub cookie: String,
    pub name: String,
    pub handle: String,
    pub photo: String,
}

fn file() -> PathBuf {
    crate::settings::dir().join("account.json")
}

/// Netscape cookie file handed to yt-dlp (it may rewrite it).
pub fn cookie_file() -> PathBuf {
    crate::settings::dir().join("yt-cookies.txt")
}

/// WebView2 profile of the sign-in window.
pub fn webview_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("NaviMusic Desktop").join("webview")
}

impl Account {
    pub fn load() -> Option<Account> {
        let a: Account = serde_json::from_str(&std::fs::read_to_string(file()).ok()?).ok()?;
        sapisid(&a.cookie).is_some().then_some(a)
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::settings::dir());
        if let Err(e) = std::fs::write(file(), serde_json::to_string_pretty(self).unwrap_or_default()) {
            crate::log::add("TÀI KHOẢN", &format!("Không lưu được tài khoản: {e}"));
        }
        let _ = std::fs::write(cookie_file(), netscape(&self.cookie));
    }

    /// Sign out: forget the cookies here and in the sign-in window.
    pub fn clear() {
        let _ = std::fs::remove_file(file());
        let _ = std::fs::remove_file(cookie_file());
        let _ = std::fs::remove_dir_all(webview_dir());
    }
}

/// Pairs of a cookie header.
pub fn pairs(cookie: &str) -> Vec<(String, String)> {
    cookie
        .split(';')
        .filter_map(|p| {
            let (k, v) = p.trim().split_once('=')?;
            (!k.is_empty()).then(|| (k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

/// SAPISID (or its secure twin): the key of the Authorization header.
pub fn sapisid(cookie: &str) -> Option<String> {
    let p = pairs(cookie);
    for want in ["SAPISID", "__Secure-3PAPISID"] {
        if let Some((_, v)) = p.iter().find(|(k, v)| k == want && !v.is_empty()) {
            return Some(v.clone());
        }
    }
    None
}

/// `SAPISIDHASH <ts>_<sha1(ts SAPISID origin)>`, what music.youtube.com sends for a signed in user.
pub fn auth_header(sapisid: &str, ts: u64, origin: &str) -> String {
    use sha1::{Digest, Sha1};
    let h = Sha1::digest(format!("{ts} {sapisid} {origin}").as_bytes());
    let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
    format!("SAPISIDHASH {ts}_{hex}")
}

/// Cookie header as a Netscape cookies.txt for yt-dlp.
pub fn netscape(cookie: &str) -> String {
    let exp = chrono::Utc::now().timestamp() + 365 * 86400;
    let mut o = String::from("# Netscape HTTP Cookie File\n");
    for (k, v) in pairs(cookie) {
        o.push_str(&format!(".youtube.com\tTRUE\t/\tTRUE\t{exp}\t{k}\t{v}\n"));
    }
    o
}

/// youtube.com cookies of a Netscape cookies.txt as a cookie header.
pub fn from_netscape(txt: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for l in txt.lines() {
        let l = l.strip_prefix("#HttpOnly_").unwrap_or(l);
        if l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 7 || !f[0].trim_start_matches('.').ends_with("youtube.com") {
            continue;
        }
        if seen.insert(f[5].to_string()) {
            out.push(format!("{}={}", f[5], f[6]));
        }
    }
    out.join("; ")
}

/// Open the sign-in window (separate process) and wait for its cookies.
pub fn sign_in_window() -> Result<String, String> {
    let out = std::env::temp_dir().join(format!("navimusic-login-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let st = std::process::Command::new(exe).arg("--login").arg(&out).status().map_err(|e| format!("không mở được cửa sổ đăng nhập: {e}"))?;
    let c = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    if sapisid(&c).is_some() {
        Ok(c.trim().to_string())
    } else if st.code() == Some(3) {
        Err("máy chưa có Microsoft Edge WebView2. Hãy dùng cách lấy đăng nhập từ trình duyệt.".into())
    } else {
        Err("chưa đăng nhập xong (cửa sổ đã đóng)".into())
    }
}

/// Copy the YouTube sign-in of a browser on this computer (yt-dlp reads its cookies).
pub fn from_browser(tools: &crate::player::resolve::Tools, http: &reqwest::blocking::Client, browser: &str) -> Result<String, String> {
    if !tools.ready() {
        tools.ensure(http)?;
    }
    let jar = std::env::temp_dir().join(format!("navimusic-jar-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&jar);
    let args: Vec<String> = [
        "--ignore-config",
        "--no-warnings",
        "--cookies-from-browser",
        browser,
        "--cookies",
        &jar.display().to_string(),
        "--skip-download",
        "--flat-playlist",
        "--playlist-items",
        "1",
        "-J",
        "https://www.youtube.com/feed/history",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (_, _, err) = tools.run_tool(&args)?;
    let txt = std::fs::read_to_string(&jar).unwrap_or_default();
    let _ = std::fs::remove_file(&jar);
    let c = from_netscape(&txt);
    if sapisid(&c).is_some() {
        return Ok(c);
    }
    Err(browser_error(browser, &err))
}

/// Plain Vietnamese reason and what to do when a browser's cookies could not be read.
pub fn browser_error(browser: &str, err: &str) -> String {
    let l = err.to_lowercase();
    let chromium = matches!(browser, "chrome" | "edge" | "brave" | "opera");
    if l.contains("could not copy") || l.contains("database is locked") || l.contains("permission denied") {
        if chromium {
            return format!("{browser} đang mở và khóa file cookie (và các bản mới còn mã hóa cookie). Hãy bấm \"Đăng nhập Google\" ở bên trái, hoặc dùng Firefox.");
        }
        return format!("{browser} đang mở và khóa file cookie. Đóng hẳn {browser} rồi thử lại, hoặc bấm \"Đăng nhập Google\".");
    }
    if l.contains("failed to decrypt") || l.contains("dpapi") || l.contains("app-bound") {
        return format!("{browser} mã hóa cookie nên app không đọc được. Hãy bấm \"Đăng nhập Google\" ở bên trái, hoặc dùng Firefox.");
    }
    if l.contains("could not find") && l.contains("cookies") {
        return format!("không thấy {browser} trên máy này.");
    }
    let e = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("").trim();
    if e.is_empty() { format!("{browser} chưa đăng nhập YouTube trên máy này") } else { format!("không đọc được đăng nhập của {browser}: {e}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies() {
        let c = "PREF=a; SAPISID=abc/def; __Secure-3PAPISID=zzz";
        assert_eq!(sapisid(c).as_deref(), Some("abc/def"));
        assert_eq!(sapisid("__Secure-3PAPISID=zzz").as_deref(), Some("zzz"));
        assert_eq!(sapisid("PREF=a"), None);
        // known value: sha1("1700000000 abc https://music.youtube.com")
        let h = auth_header("abc", 1_700_000_000, "https://music.youtube.com");
        assert_eq!(h, "SAPISIDHASH 1700000000_2f3ec011e870f3fbd0238c090c2062c208cead32");
        let n = netscape(c);
        assert_eq!(from_netscape(&n), "PREF=a; SAPISID=abc/def; __Secure-3PAPISID=zzz");
        let jar = "# Netscape\n#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tx\n.google.com\tTRUE\t/\tTRUE\t0\tNID\ty\n";
        assert_eq!(from_netscape(jar), "SID=x");
        assert!(browser_error("chrome", "ERROR: Could not copy Chrome cookie database. See x").contains("Đăng nhập Google"));
        assert!(browser_error("firefox", "ERROR: Could not copy Firefox cookie database").contains("Đóng hẳn firefox"));
        assert!(browser_error("edge", "").contains("chưa đăng nhập"));
    }
}
