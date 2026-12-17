//! GitHub Releases (private repos, read-only token kept on this computer) for the app and the ESP32 firmware.

use crate::nav::ver;
use parking_lot::Mutex;
use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

pub const OWNER: &str = "gosu821";
pub const APP_REPO: &str = "NaviMusic-Desktop-";
pub const FW_REPO: &str = "NaviMusicESP32-S3";
pub const APP_ASSET: &str = "NaviMusicDesktop.exe";
pub const FW_ASSET: &str = "firmware_ota.bin";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default)]
pub struct Rel {
    pub tag: String,
    pub notes: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default)]
pub struct UpdState {
    pub app: Option<Rel>,
    pub fw: Option<Rel>,
    pub last_error: String,
    pub checked_at: Option<chrono::DateTime<chrono::Local>>,
}

pub static STATE: LazyLock<Mutex<UpdState>> = LazyLock::new(|| Mutex::new(UpdState::default()));

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .user_agent("NaviMusicDesktop")
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("http")
}

fn rq(c: &reqwest::blocking::Client, url: &str, tok: Option<&str>, accept: &str) -> reqwest::blocking::RequestBuilder {
    let mut r = c.get(url).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(t) = tok.filter(|t| !t.is_empty()) {
        r = r.bearer_auth(t);
    }
    r
}

fn latest(c: &reqwest::blocking::Client, tok: &str, repo: &str, asset: &str) -> Result<Option<Rel>, String> {
    let r = rq(c, &format!("https://api.github.com/repos/{OWNER}/{repo}/releases/latest"), Some(tok), "application/vnd.github+json")
        .send()
        .map_err(|e| e.to_string())?;
    match r.status().as_u16() {
        404 => return Ok(None),
        401 => return Err("token sai hoặc hết hạn".into()),
        s if !(200..300).contains(&s) => return Err(format!("GitHub HTTP {s}")),
        _ => {}
    }
    let j: Value = r.json().map_err(|e| e.to_string())?;
    let mut rel = Rel {
        tag: j["tag_name"].as_str().unwrap_or("").to_string(),
        notes: j["body"].as_str().unwrap_or("").trim().to_string(),
        ..Default::default()
    };
    for a in j["assets"].as_array().into_iter().flatten() {
        if a["name"].as_str() == Some(asset) {
            rel.url = a["url"].as_str().unwrap_or("").to_string();
            rel.size = a["size"].as_u64().unwrap_or(0);
        }
    }
    Ok(Some(rel))
}

pub fn check(token: &str) -> bool {
    let tok = token.trim();
    if tok.is_empty() {
        STATE.lock().last_error = "Chưa nhập token GitHub".into();
        return false;
    }
    let c = http();
    match latest(&c, tok, APP_REPO, APP_ASSET) {
        Ok(app) => {
            let fw = latest(&c, tok, FW_REPO, FW_ASSET).unwrap_or_else(|e| {
                crate::nav::log::add("CẬP NHẬT", &format!("Firmware: {e}"));
                None
            });
            let mut s = STATE.lock();
            s.app = app;
            s.fw = fw;
            s.last_error.clear();
            s.checked_at = Some(chrono::Local::now());
            true
        }
        Err(e) => {
            crate::nav::log::add("CẬP NHẬT", &format!("Lỗi kiểm tra: {e}"));
            STATE.lock().last_error = e;
            false
        }
    }
}

pub fn app_new() -> bool {
    STATE.lock().app.as_ref().is_some_and(|a| !a.url.is_empty() && ver::newer(&a.tag, CURRENT))
}

pub fn fw_new(esp_fw: &str) -> bool {
    STATE.lock().fw.as_ref().is_some_and(|f| !f.url.is_empty() && !esp_fw.is_empty() && ver::newer(&f.tag, esp_fw))
}

/// Download an asset through the API (octet-stream), following the redirect without the token.
pub fn download(token: &str, api_url: &str, progress: impl Fn(u32)) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let c = http();
    let mut r = rq(&c, api_url, Some(token.trim()), "application/octet-stream").send().map_err(|e| e.to_string())?;
    if r.status().is_redirection() {
        let loc = r.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("không có link tải")?.to_string();
        r = rq(&c, &loc, None, "application/octet-stream").send().map_err(|e| e.to_string())?;
    }
    if !r.status().is_success() {
        return Err(format!("tải lỗi HTTP {}", r.status().as_u16()));
    }
    let total = r.content_length().unwrap_or(0);
    let mut out = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut last = 101;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if let Some(p) = (out.len() as u64 * 100).checked_div(total).map(|x| x as u32)
            && p != last
        {
            last = p;
            progress(p);
        }
    }
    Ok(out)
}

pub fn md5_hex(b: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Write the new exe next to the temp folder, run a script that waits for this app to exit,
/// replaces the exe and starts it again.
pub fn install_app(exe: &[u8]) -> Result<(), String> {
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    let tmp = std::env::temp_dir();
    let neu = tmp.join("NaviMusicDesktop.new.exe");
    std::fs::write(&neu, exe).map_err(|e| e.to_string())?;
    let cmd = tmp.join("navimusic_update.cmd");
    let pid = std::process::id();
    let script = format!(
        "@echo off\r\nchcp 65001 >nul\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul && (timeout /t 1 /nobreak >nul & goto wait)\r\ncopy /Y \"{n}\" \"{c}\" >nul\r\ndel \"{n}\" >nul 2>&1\r\nstart \"\" \"{c}\"\r\ndel \"%~f0\"\r\n",
        n = neu.display(),
        c = cur.display()
    );
    std::fs::write(&cmd, script).map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new("cmd.exe");
    c.arg("/c").arg(&cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn md5() {
        assert_eq!(super::md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }
}
