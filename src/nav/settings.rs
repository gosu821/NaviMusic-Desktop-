//! Settings in %APPDATA%\NaviMusicDesktop\settings.json, same file and keys as the C# app
//! (so the GitHub token and choices carry over). Tokens stay on this computer only.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub theme: String,
    pub auto_start: bool,
    pub gh_token: String,
    pub upd_check: bool,
    pub upd_notify: bool,
    pub upd_auto: bool,
    /// 0 = clock, 1 = Windows wallpaper, 2 = own pictures
    pub saver_mode: i32,
    pub saver_sec: i32,
    pub saver_images: Vec<String>,
    pub lyrics: bool,
    pub last_addr: u64,
    // ---- 2.0
    pub volume: f32,
    pub autoplay: bool,
    pub shuffle: bool,
    /// "off" | "all" | "one"
    pub repeat: String,
    /// Browser whose YouTube sign-in yt-dlp may use when YouTube asks to verify ("" = none).
    pub cookies_browser: String,
    pub hl: String,
    pub gl: String,
    pub recent_searches: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            auto_start: true,
            gh_token: String::new(),
            upd_check: true,
            upd_notify: true,
            upd_auto: false,
            saver_mode: 1,
            saver_sec: 60,
            saver_images: vec![],
            lyrics: true,
            last_addr: 0,
            volume: 0.8,
            autoplay: true,
            shuffle: false,
            repeat: "off".into(),
            cookies_browser: String::new(),
            hl: "vi".into(),
            gl: "VN".into(),
            recent_searches: vec![],
        }
    }
}

pub fn dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("NaviMusicDesktop")
}

fn file() -> PathBuf {
    dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        match std::fs::read_to_string(file()) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
                crate::nav::log::add("CÀI ĐẶT", &format!("Lỗi đọc cài đặt: {e}"));
                Settings::default()
            }),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self) {
        let r = std::fs::create_dir_all(dir()).and_then(|_| std::fs::write(file(), serde_json::to_string_pretty(self).unwrap_or_default()));
        if let Err(e) = r {
            crate::nav::log::add("CÀI ĐẶT", &format!("Lỗi lưu cài đặt: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_csharp_file() {
        let s: Settings = serde_json::from_str(r#"{"Theme":"dark","AutoStart":false,"GhToken":"x","SaverMode":2,"SaverSec":30,"SaverImages":["a.jpg"],"Lyrics":true,"LastAddr":123}"#).unwrap();
        assert_eq!((s.theme.as_str(), s.auto_start, s.gh_token.as_str(), s.saver_mode, s.last_addr), ("dark", false, "x", 2, 123));
        assert!(s.autoplay && (s.volume - 0.8).abs() < 1e-6);
        let back = serde_json::to_string(&s).unwrap();
        assert!(back.contains("\"GhToken\":\"x\"") && back.contains("\"SaverImages\""));
    }
}
