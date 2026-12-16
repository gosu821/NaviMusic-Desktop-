//! Doc GitHub Release (repo private, token chi doc luu tren may nay) cho app Windows va firmware ESP32. Giong ban C#.

use crate::{install, net};
use navimusic_core::log;
use navimusic_core::util::ver_newer;
use serde_json::Value;
use std::process::Command;
use std::sync::{LazyLock, Mutex};

pub const OWNER: &str = "gosu821";
pub const APP_REPO: &str = "NaviMusic-Desktop-";
pub const FW_REPO: &str = "NaviMusicESP32-S3";
pub const APP_ASSET: &str = "NaviMusicDesktop.exe";
pub const FW_ASSET: &str = "firmware_ota.bin";

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default)]
pub struct Rel {
    pub tag: String,
    #[allow(dead_code)]
    pub notes: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub app: Option<Rel>,
    pub fw: Option<Rel>,
    pub last_error: String,
    /// Gio:phut lan kiem tra thanh cong gan nhat (trong neu chua kiem tra).
    pub checked_at: String,
}

pub static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn get(
    url: &str,
    tok: Option<&str>,
    accept: &str,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut rq = net::GH
        .get(url)
        .header("Accept", accept)
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "NaviMusicDesktop");
    if let Some(t) = tok.filter(|t| !t.is_empty()) {
        rq = rq.header("Authorization", &format!("Bearer {t}"));
    }
    rq.call().map_err(|e| e.to_string())
}

fn latest(tok: &str, repo: &str, asset: &str) -> Result<Option<Rel>, String> {
    let mut r = get(
        &format!("https://api.github.com/repos/{OWNER}/{repo}/releases/latest"),
        Some(tok),
        "application/vnd.github+json",
    )?;
    match r.status().as_u16() {
        404 => return Ok(None),
        401 => return Err("token sai hoặc hết hạn".into()),
        s if !(200..300).contains(&s) => return Err(format!("GitHub HTTP {s}")),
        _ => {}
    }
    let j: Value = serde_json::from_str(&r.body_mut().read_to_string().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut rel = Rel {
        tag: j["tag_name"].as_str().unwrap_or("").into(),
        notes: j["body"].as_str().unwrap_or("").trim().into(),
        ..Default::default()
    };
    for a in j["assets"].as_array().into_iter().flatten() {
        if a["name"].as_str() == Some(asset) {
            rel.url = a["url"].as_str().unwrap_or("").into();
            rel.size = a["size"].as_u64().unwrap_or(0);
        }
    }
    Ok(Some(rel))
}

pub fn check(token: &str) -> bool {
    let tok = token.trim();
    if tok.is_empty() {
        STATE.lock().unwrap().last_error = "Chưa nhập token GitHub".into();
        return false;
    }
    match latest(tok, APP_REPO, APP_ASSET) {
        Ok(app) => {
            let fw = latest(tok, FW_REPO, FW_ASSET).unwrap_or_else(|e| {
                log::add("CẬP NHẬT", &format!("Firmware: {e}"));
                None
            });
            let mut s = STATE.lock().unwrap();
            s.app = app;
            if fw.is_some() {
                s.fw = fw;
            }
            s.last_error.clear();
            s.checked_at = chrono::Local::now().format("%H:%M").to_string();
            true
        }
        Err(e) => {
            log::add("CẬP NHẬT", &format!("Lỗi kiểm tra: {e}"));
            STATE.lock().unwrap().last_error = e;
            false
        }
    }
}

pub fn app_new() -> Option<Rel> {
    STATE
        .lock()
        .unwrap()
        .app
        .clone()
        .filter(|a| !a.url.is_empty() && ver_newer(&a.tag, CURRENT))
}

pub fn fw_new(esp_fw: &str) -> Option<Rel> {
    STATE
        .lock()
        .unwrap()
        .fw
        .clone()
        .filter(|f| !f.url.is_empty() && !esp_fw.is_empty() && ver_newer(&f.tag, esp_fw))
}

/// Tai asset qua API (Accept octet-stream), tu theo 302 sang link tai khong kem token.
pub fn download(token: &str, api_url: &str, progress: impl FnMut(i32)) -> Result<Vec<u8>, String> {
    let mut r = get(api_url, Some(token.trim()), "application/octet-stream")?;
    let s = r.status().as_u16();
    if (300..400).contains(&s) {
        let loc = r
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or("không có link tải")?
            .to_string();
        r = get(&loc, None, "application/octet-stream")?;
    }
    let s = r.status().as_u16();
    if !(200..300).contains(&s) {
        return Err(format!("tải lỗi HTTP {s}"));
    }
    net::read_progress(&mut r, progress)
}

/// Ghi exe moi vao thu muc tam, chay script doi app thoat roi thay file va mo lai.
pub fn install_app(exe: &[u8]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let cur = install::current_exe();
    let dir = cur.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let tmp = std::env::temp_dir();
    let neu = tmp.join("NaviMusicDesktop.new.exe");
    std::fs::write(&neu, exe).map_err(|e| e.to_string())?;
    let cmd = tmp.join("navimusic_update.cmd");
    let pid = std::process::id();
    let (c, n) = (cur.display(), neu.display());
    let script = format!(
        "@echo off\r\nchcp 65001 >nul\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul && (timeout /t 1 /nobreak >nul & goto wait)\r\ncopy /Y \"{n}\" \"{c}\" >nul\r\ndel \"{n}\" >nul 2>&1\r\nstart \"\" \"{c}\"\r\ndel \"%~f0\"\r\n"
    );
    std::fs::write(&cmd, script).map_err(|e| e.to_string())?;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("cmd.exe")
        .raw_arg(format!("/c \"{}\"", cmd.display()))
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// File firmware hop le: >= 100000 byte va bat dau bang 0xE9 (anh ESP32).
pub fn fw_valid(b: &[u8]) -> bool {
    b.len() >= 100_000 && b[0] == 0xE9
}

/// Tai va cai ban app moi (giong App.InstallAppUpdate ban C#). Tra ve true khi script cai da chay, luc do app phai thoat.
pub fn install_update(token: &str, rel: &Rel, mut status: impl FnMut(String, Option<f32>)) -> bool {
    status(format!("Đang tải {}…", rel.tag), Some(0.0));
    let tag = rel.tag.clone();
    let r = download(token, &rel.url, |p| {
        status(format!("Đang tải {tag}: {p}%"), Some(p as f32))
    })
    .and_then(|exe| {
        status("Đang cài, app sẽ tự mở lại…".into(), Some(100.0));
        install_app(&exe)
    });
    match r {
        Ok(()) => true,
        Err(e) => {
            log::add("CẬP NHẬT", &format!("Lỗi: {e}"));
            status(format!("Lỗi cập nhật: {e}"), None);
            false
        }
    }
}
