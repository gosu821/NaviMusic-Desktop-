//! Finds the audio stream address of a song with yt-dlp (separate program, Unlicense) and deno
//! (JavaScript runtime yt-dlp needs for YouTube). Both are fetched from their GitHub releases on first use
//! and kept in the app's local data folder. Only the address is asked for: nothing is saved to disk.

use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct StreamInfo {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub size: Option<u64>,
    pub duration_ms: u64,
    pub got: Instant,
}

#[cfg(windows)]
mod names {
    pub const YTDLP: &str = "yt-dlp.exe";
    pub const YTDLP_ASSET: &str = "yt-dlp.exe";
    pub const DENO: &str = "deno.exe";
    pub const DENO_ASSET: &str = "deno-x86_64-pc-windows-msvc.zip";
}
#[cfg(not(windows))]
mod names {
    pub const YTDLP: &str = "yt-dlp";
    pub const YTDLP_ASSET: &str = "yt-dlp_linux";
    pub const DENO: &str = "deno";
    pub const DENO_ASSET: &str = "deno-x86_64-unknown-linux-gnu.zip";
}

pub struct Tools {
    pub dir: PathBuf,
    pub status: Mutex<String>,
    busy: Mutex<()>,
    cache: Mutex<HashMap<String, StreamInfo>>,
    pending: Mutex<std::collections::HashSet<String>>,
    /// e.g. "firefox", "edge", "chrome": let yt-dlp use that browser's YouTube sign-in when YouTube asks to verify.
    pub cookies_browser: Mutex<String>,
    /// Netscape cookies of the signed in account (preferred over `cookies_browser`).
    pub cookie_file: Mutex<Option<PathBuf>>,
}

pub fn tools_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("NaviMusic Desktop").join("tools")
}

fn no_window(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

impl Tools {
    pub fn new(dir: PathBuf) -> Self {
        Tools { dir, status: Mutex::new(String::new()), busy: Mutex::new(()), cache: Mutex::new(HashMap::new()), pending: Mutex::new(Default::default()), cookies_browser: Mutex::new(String::new()), cookie_file: Mutex::new(None) }
    }

    pub fn ytdlp(&self) -> PathBuf {
        self.dir.join(names::YTDLP)
    }
    pub fn deno(&self) -> PathBuf {
        self.dir.join(names::DENO)
    }
    pub fn ready(&self) -> bool {
        self.ytdlp().exists() && self.deno().exists()
    }

    fn set(&self, s: impl Into<String>) {
        *self.status.lock() = s.into();
    }

    fn download(&self, http: &reqwest::blocking::Client, url: &str, what: &str) -> Result<Vec<u8>, String> {
        let mut r = http.get(url).timeout(Duration::from_secs(600)).send().map_err(|e| format!("không tải được {what}: {e}"))?;
        if !r.status().is_success() {
            return Err(format!("không tải được {what}: HTTP {}", r.status().as_u16()));
        }
        let total = r.content_length().unwrap_or(0);
        let mut out = Vec::with_capacity(total as usize);
        let mut buf = vec![0u8; 1 << 16];
        let mut last = 101;
        loop {
            let n = r.read(&mut buf).map_err(|e| format!("tải {what} bị ngắt: {e}"))?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            if let Some(p) = (out.len() as u64 * 100).checked_div(total)
                && p != last
            {
                last = p;
                self.set(format!("Đang tải {what}: {p}%"));
            }
        }
        Ok(out)
    }

    fn write_exe(path: &Path, data: &[u8]) -> Result<(), String> {
        let part = path.with_extension("part");
        std::fs::write(&part, data).map_err(|e| format!("không ghi được {}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&part, path).map_err(|e| format!("không ghi được {}: {e}", path.display()))
    }

    /// Fetch yt-dlp and deno if missing (first song played).
    pub fn ensure(&self, http: &reqwest::blocking::Client) -> Result<(), String> {
        let _g = self.busy.lock();
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("không tạo được thư mục {}: {e}", self.dir.display()))?;
        if !self.ytdlp().exists() {
            let b = self.download(http, &format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{}", names::YTDLP_ASSET), "yt-dlp")?;
            Self::write_exe(&self.ytdlp(), &b)?;
        }
        if !self.deno().exists() {
            let z = self.download(http, &format!("https://github.com/denoland/deno/releases/latest/download/{}", names::DENO_ASSET), "deno")?;
            let mut ar = zip::ZipArchive::new(std::io::Cursor::new(z)).map_err(|e| format!("file deno lỗi: {e}"))?;
            let mut f = ar.by_name(names::DENO).map_err(|e| format!("file deno lỗi: {e}"))?;
            let mut b = vec![];
            f.read_to_end(&mut b).map_err(|e| format!("file deno lỗi: {e}"))?;
            Self::write_exe(&self.deno(), &b)?;
        }
        self.set("");
        Ok(())
    }

    /// Run a tool with a time limit, returning (exit ok, stdout, stderr).
    fn run(&self, exe: &Path, args: &[String], limit: Duration) -> Result<(bool, String, String), String> {
        let mut c = Command::new(exe);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut ch = no_window(&mut c).spawn().map_err(|e| format!("không chạy được {}: {e}", exe.display()))?;
        let mut so = ch.stdout.take().unwrap();
        let mut se = ch.stderr.take().unwrap();
        // read bytes: yt-dlp on Windows may print in the console code page, not UTF-8
        let t1 = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = so.read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        });
        let t2 = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = se.read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        });
        let end = Instant::now() + limit;
        let ok = loop {
            match ch.try_wait() {
                Ok(Some(st)) => break st.success(),
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                _ => {
                    let _ = ch.kill();
                    let _ = ch.wait();
                    return Err("yt-dlp chạy quá lâu".into());
                }
            }
        };
        Ok((ok, t1.join().unwrap_or_default(), t2.join().unwrap_or_default()))
    }

    /// Run yt-dlp with `args` (2 minute limit).
    pub fn run_tool(&self, args: &[String]) -> Result<(bool, String, String), String> {
        self.run(&self.ytdlp(), args, Duration::from_secs(120))
    }

    pub fn version(&self) -> Option<String> {
        if !self.ytdlp().exists() {
            return None;
        }
        self.run(&self.ytdlp(), &["--version".into()], Duration::from_secs(30)).ok().map(|r| r.1.trim().to_string())
    }

    /// Update yt-dlp to its newest release (YouTube changes often).
    pub fn update(&self) -> Result<String, String> {
        let _g = self.busy.lock();
        let (_, out, err) = self.run(&self.ytdlp(), &["-U".into()], Duration::from_secs(180))?;
        Ok(format!("{}{}", out.trim(), err.trim()))
    }

    pub fn cached(&self, id: &str) -> Option<StreamInfo> {
        let c = self.cache.lock();
        c.get(id).filter(|s| s.got.elapsed() < Duration::from_secs(3 * 3600)).cloned()
    }

    /// true when no lookup for `id` was running (then it is marked as running).
    pub fn mark_pending(&self, id: &str) -> bool {
        self.pending.lock().insert(id.to_string())
    }

    pub fn unmark_pending(&self, id: &str) {
        self.pending.lock().remove(id);
    }

    pub fn forget(&self, id: &str) {
        self.cache.lock().remove(id);
    }

    /// Address of the AAC (m4a) audio of a song.
    pub fn resolve(&self, http: &reqwest::blocking::Client, id: &str) -> Result<StreamInfo, String> {
        if let Some(s) = self.cached(id) {
            return Ok(s);
        }
        if !self.ready() {
            self.ensure(http)?;
        }
        let mut args: Vec<String> = ["--ignore-config", "--encoding", "utf-8", "--no-playlist", "--no-warnings", "--no-progress", "-J", "-f", "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        if self.deno().exists() {
            args.push("--js-runtimes".into());
            args.push(format!("deno:{}", self.deno().display()));
        }
        let url = format!("https://music.youtube.com/watch?v={id}");
        let base = args.clone();
        let cb = self.cookies_browser.lock().clone();
        let cf = self.cookie_file.lock().clone();
        let with_cookies = if let Some(f) = cf.filter(|f| f.exists()) {
            // signed in to YouTube Music in the app
            args.push("--cookies".into());
            args.push(f.display().to_string());
            true
        } else if !cb.trim().is_empty() {
            args.push("--cookies-from-browser".into());
            args.push(cb.trim().to_string());
            true
        } else {
            false
        };
        args.push(url.clone());
        let (mut ok, mut out, mut err) = self.run(&self.ytdlp(), &args, Duration::from_secs(60))?;
        if !ok && with_cookies && cookie_failed(&err) {
            // e.g. Chrome open and its cookie file locked: play without the sign-in
            crate::log::add("NHẠC", &format!("Không đọc được cookie ({}), phát không kèm đăng nhập", err.lines().rfind(|l| l.contains("ERROR")).unwrap_or("").trim()));
            let mut a = base;
            a.push(url);
            (ok, out, err) = self.run(&self.ytdlp(), &a, Duration::from_secs(60))?;
        }
        if !ok || out.trim().is_empty() {
            crate::log::add("NHẠC", &format!("yt-dlp lỗi: {}", err.trim().chars().take(400).collect::<String>()));
            return Err(explain(&err));
        }
        let v: Value = serde_json::from_str(&out).map_err(|e| format!("yt-dlp trả dữ liệu lạ: {e}"))?;
        let info = stream_info(&v).ok_or_else(|| "yt-dlp không có luồng âm thanh m4a cho bài này".to_string())?;
        self.cache.lock().insert(id.to_string(), info.clone());
        Ok(info)
    }
}

/// yt-dlp could not read the cookies (browser database locked or encrypted, bad cookie file).
pub fn cookie_failed(err: &str) -> bool {
    let l = err.to_lowercase();
    l.contains("cookie") && (l.contains("could not copy") || l.contains("failed to decrypt") || l.contains("could not find") || l.contains("permission denied") || l.contains("invalid") || l.contains("cookies-from-browser") || l.contains("cookie database") || l.contains("load cookies"))
}

/// Short Vietnamese reason from yt-dlp's error output.
pub fn explain(err: &str) -> String {
    let e = err.lines().rfind(|l| l.contains("ERROR")).unwrap_or(err.trim()).to_string();
    let l = e.to_lowercase();
    if l.contains("sign in to confirm") || l.contains("not a bot") {
        "YouTube yêu cầu xác minh không phải bot. Hãy Đăng nhập Google (góc dưới bên trái hoặc Cài đặt).".into()
    } else if l.contains("unavailable") || l.contains("private video") {
        "Bài này không phát được (bị ẩn hoặc chặn ở khu vực này).".into()
    } else if l.contains("age") && l.contains("confirm") {
        "Bài này giới hạn độ tuổi, cần đăng nhập YouTube.".into()
    } else if e.is_empty() {
        "yt-dlp không trả kết quả".into()
    } else {
        format!("yt-dlp: {}", e.chars().take(200).collect::<String>())
    }
}

/// Stream fields of a yt-dlp `-J` result with one selected format.
pub fn stream_info(v: &Value) -> Option<StreamInfo> {
    let fid = v.get("format_id").and_then(|x| x.as_str()).unwrap_or("");
    let fmt = v
        .get("formats")
        .and_then(|f| f.as_array())
        .and_then(|a| a.iter().find(|f| f.get("format_id").and_then(|x| x.as_str()) == Some(fid)));
    let pick = |k: &str| v.get(k).filter(|x| !x.is_null()).or_else(|| fmt.and_then(|f| f.get(k)).filter(|x| !x.is_null()));
    let url = pick("url")?.as_str()?.to_string();
    let headers = pick("http_headers")
        .and_then(|h| h.as_object())
        .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
        .unwrap_or_default();
    let size = pick("filesize").and_then(|x| x.as_u64()).or_else(|| pick("filesize_approx").and_then(|x| x.as_u64()));
    let duration_ms = v.get("duration").and_then(|x| x.as_f64()).map(|d| (d * 1000.0) as u64).unwrap_or(0);
    Some(StreamInfo { url, headers, size, duration_ms, got: Instant::now() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_errors() {
        assert!(cookie_failed("ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp/issues/7271"));
        assert!(cookie_failed("ERROR: Failed to decrypt with DPAPI. cookies"));
        assert!(!cookie_failed("ERROR: [youtube] abc: Sign in to confirm you're not a bot"));
    }

    #[test]
    fn info_fields() {
        let v: Value = serde_json::from_str(
            r#"{"id":"x","duration":205.1,"format_id":"140","url":"https://rr1---sn.googlevideo.com/videoplayback?a=1",
               "http_headers":{"User-Agent":"UA","Accept":"*/*"},"filesize":3318420,
               "formats":[{"format_id":"140","url":"https://other"}]}"#,
        )
        .unwrap();
        let s = stream_info(&v).unwrap();
        assert!(s.url.starts_with("https://rr1"));
        assert_eq!((s.size, s.duration_ms), (Some(3318420), 205100));
        assert!(s.headers.contains(&("User-Agent".into(), "UA".into())));
        // url only inside formats
        let v2: Value = serde_json::from_str(r#"{"format_id":"140","formats":[{"format_id":"251","url":"a"},{"format_id":"140","url":"b","filesize_approx":10}]}"#).unwrap();
        let s2 = stream_info(&v2).unwrap();
        assert_eq!((s2.url.as_str(), s2.size), ("b", Some(10)));
        assert!(stream_info(&serde_json::json!({"id":"x"})).is_none());
    }

    #[test]
    fn errors_in_vietnamese() {
        assert!(explain("WARNING: x\nERROR: [youtube] abc: Sign in to confirm you're not a bot.").contains("xác minh"));
        assert!(explain("ERROR: [youtube] abc: Video unavailable").contains("không phát được"));
    }

    /// Fetches yt-dlp and deno into a temp folder and runs them (CI "online" job).
    #[test]
    #[ignore]
    fn live_tools() {
        let dir = std::env::temp_dir().join("navimusic-tools-test");
        let t = Tools::new(dir);
        let http = reqwest::blocking::Client::builder().user_agent("NaviMusicDesktop").build().unwrap();
        t.ensure(&http).unwrap();
        println!("yt-dlp {:?}", t.version());
        assert!(t.version().is_some_and(|v| v.len() >= 8));
        let (ok, out, _) = t.run(&t.deno(), &["--version".into()], Duration::from_secs(30)).unwrap();
        println!("deno {}", out.lines().next().unwrap_or(""));
        assert!(ok);
        // datacenter IPs usually get a bot check; just report what happens
        match t.resolve(&http, "L9igl6Q7LM4") {
            Ok(s) => println!("resolve ok: size {:?} dur {}", s.size, s.duration_ms),
            Err(e) => {
                println!("resolve: {e}");
                let args: Vec<String> = vec!["-v".into(), "--js-runtimes".into(), format!("deno:{}", t.deno().display()), "-J".into(), "https://music.youtube.com/watch?v=L9igl6Q7LM4".into()];
                if let Ok((ok, out, err)) = t.run(&t.ytdlp(), &args, Duration::from_secs(90)) {
                    println!("ok={ok} out={} bytes\n{}", out.len(), err.lines().filter(|l| !l.contains("[debug] Loaded")).take(40).collect::<Vec<_>>().join("\n"));
                }
            }
        }
    }
}
