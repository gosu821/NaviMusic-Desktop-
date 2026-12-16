//! Cai dat: %APPDATA%\NaviMusicDesktop\settings.json, cung ten khoa voi ban C# de giu token va cai dat cu.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    /// light | dark | system
    pub theme: String,
    pub auto_start: bool,
    pub gh_token: String,
    pub upd_check: bool,
    pub upd_notify: bool,
    pub upd_auto: bool,
    /// 0 = dong ho, 1 = anh nen Windows, 2 = anh tu chon
    pub saver_mode: i32,
    /// giay doi anh (trinh chieu)
    pub saver_sec: i32,
    pub saver_images: Vec<String>,
    pub lyrics: bool,
    pub last_addr: u64,
    /// Nguon nhac uu tien cho tab NHAC: "auto" | "builtin" | "ytm-rs" (moi o ban Rust; ban C# bo qua khoa la).
    pub player: String,
    /// Am luong trinh phat rieng 0..100.
    pub player_vol: i32,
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
            saver_images: Vec::new(),
            lyrics: true,
            last_addr: 0,
            player: "auto".into(),
            player_vol: 80,
        }
    }
}

impl Settings {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    pub fn load(dir: &Path) -> Settings {
        let f = Self::file(dir);
        match std::fs::read_to_string(&f) {
            Ok(t) => match serde_json::from_str::<Settings>(t.trim_start_matches('\u{feff}')) {
                Ok(s) => s,
                Err(e) => {
                    crate::log::add("CÀI ĐẶT", &format!("Lỗi đọc cài đặt: {e}"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, dir: &Path) {
        let r = std::fs::create_dir_all(dir).and_then(|_| {
            let tmp = dir.join("settings.json.tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default())?;
            std::fs::rename(&tmp, Self::file(dir))
        });
        if let Err(e) = r {
            crate::log::add("CÀI ĐẶT", &format!("Lỗi lưu cài đặt: {e}"));
        }
    }
}
