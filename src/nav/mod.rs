//! NaviMusic: the ESP32-S3 display ("desktop mode") on top of ytm-rs. Sends what plays here (or in
//! another Windows player), its cover, lyrics, laptop stats and screensaver pictures to the ESP32 over
//! Bluetooth LE, takes its buttons back as media keys, and updates its firmware. Also the app's own
//! update from the NaviMusic-Desktop- releases.
// Brought over from NaviMusic Desktop 2.x as they were; not every helper is used here.
#![allow(dead_code)]

pub mod desk;
pub mod esp;
pub mod geo;
pub mod http;
pub mod img;
pub mod log;
pub mod lrc;
pub mod lyrics;
pub mod page;
pub mod proto;
pub mod settings;
pub mod sys;
pub mod updater;
pub mod ver;

use crossbeam_channel::Sender;
use parking_lot::Mutex;
use crate::media::ForWindow;
use souvlaki::MediaControlEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

/// Saving songs to disk is off in NaviMusic: it only streams.
pub const DOWNLOADS: bool = false;

/// ytm-rs's own updater (from its GitHub releases) stays off; NaviMusic updates from its own.
pub const UPSTREAM_UPDATES: bool = false;

/// What the app's player has on, as the UI last saw it.
#[derive(Clone, Debug, Default)]
pub struct NowSnap {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub next_title: String,
    pub next_artist: String,
    pub thumb_url: String,
    pub playing: bool,
    pub loading: bool,
    pub pos_ms: i64,
    pub dur_ms: i64,
    /// The app's own timed lyrics for this song (what Now playing shows, word timing included).
    pub lyrics: Option<Arc<AppLyrics>>,
    /// The app is still looking the song's lyrics up.
    pub lyrics_loading: bool,
}

#[derive(Debug, Default)]
pub struct AppLyrics {
    /// Changes when the song, the source or the offset changes.
    pub key: String,
    pub lines: Vec<lrc::LrcLine>,
    /// Source name, shown in Settings › ESP32.
    pub src: String,
}

/// The app's lyrics for `key`, made by `make` only when the key changes (the UI calls this every frame).
pub fn app_lyrics(key: &str, make: impl FnOnce() -> AppLyrics) -> Arc<AppLyrics> {
    static LAST: Mutex<Option<Arc<AppLyrics>>> = Mutex::new(None);
    let mut last = LAST.lock();
    if let Some(a) = last.as_ref().filter(|a| a.key == key) {
        return a.clone();
    }
    let a = Arc::new(AppLyrics { key: key.to_string(), ..make() });
    *last = Some(a.clone());
    a
}

/// ytm-rs's lyrics as the ESP32 lines, shifted by the listener's lyrics offset (seconds).
pub fn from_app(l: &crate::lyrics::Lyrics, offset_s: f64) -> Vec<lrc::LrcLine> {
    let sh = (offset_s * 1000.0).round() as i64;
    l.lines
        .iter()
        .filter(|x| !x.instrumental)
        .map(|x| {
            let parts: Vec<&crate::lyrics::Part> = x.parts.iter().filter(|p| !p.bg).collect();
            lrc::LrcLine {
                t: i64::from(x.start) + sh,
                text: x.text.clone(),
                words: parts.iter().map(|p| lrc::Word { t: i64::from(p.start) + sh, dur: i64::from(p.dur), text: p.text.clone() }).collect(),
            }
        })
        .collect()
}

/// Between the UI's player and the ESP32 loop: the song from the UI, play state and position straight
/// from the audio thread, and the ESP32's buttons sent in as media keys.
pub struct Bridge {
    now: Mutex<NowSnap>,
    tx: Sender<ForWindow>,
    wake: Arc<dyn Fn() + Send + Sync>,
    audio: crate::audio::AudioHandle,
}

impl Bridge {
    pub fn now(&self) -> NowSnap {
        let mut n = self.now.lock().clone();
        if !n.loading {
            n.playing = self.audio.status.playing.load(Ordering::Relaxed);
            n.pos_ms = self.audio.status.position().as_millis() as i64;
        }
        n
    }

    fn key(&self, e: MediaControlEvent) {
        let _ = self.tx.send(ForWindow::Event(e));
        (self.wake)();
    }

    pub fn toggle(&self) {
        self.key(MediaControlEvent::Toggle)
    }

    pub fn next(&self) {
        self.key(MediaControlEvent::Next)
    }

    pub fn prev(&self) {
        self.key(MediaControlEvent::Previous)
    }
}

pub struct Nav {
    pub desk: Arc<desk::Desk>,
    pub bridge: Arc<Bridge>,
    pub settings: Arc<Mutex<settings::Settings>>,
    pub busy: Arc<AtomicBool>,
    pub msg: Arc<Mutex<String>>,
}

static NAV: OnceLock<Nav> = OnceLock::new();
static QUIT: AtomicBool = AtomicBool::new(false);

pub fn get() -> Option<&'static Nav> {
    NAV.get()
}

/// The app should close (an update is waiting to be installed).
pub fn take_quit() -> bool {
    QUIT.swap(false, Ordering::Relaxed)
}

/// Start the ESP32 link and the update checks. Once, from main, when the window exists.
pub fn start(tx: Sender<ForWindow>, wake: Arc<dyn Fn() + Send + Sync>, audio: crate::audio::AudioHandle) {
    if NAV.get().is_some() {
        return;
    }
    log::add("APP", &format!("NaviMusic Desktop {} khởi động", updater::CURRENT));
    let settings = Arc::new(Mutex::new(settings::Settings::load()));
    let bridge = Arc::new(Bridge { now: Mutex::new(NowSnap::default()), tx, wake, audio });
    let desk = desk::Desk::new(bridge.clone(), settings.clone());
    if std::env::var_os("NAVIMUSIC_NO_BLE").is_none() {
        desk.start();
    }
    let nav = Nav { desk, bridge, settings, busy: Arc::new(AtomicBool::new(false)), msg: Arc::new(Mutex::new(String::new())) };
    if NAV.set(nav).is_ok()
        && let Some(n) = NAV.get()
    {
        update_loop(n);
    }
}

/// The ESP32 is connected with its lyrics on: the app's lyrics are wanted as if on screen.
pub fn esp_wants_lyrics() -> bool {
    NAV.get().is_some_and(|n| n.desk.link.is_connected() && n.settings.lock().lyrics)
}

/// Called every frame by the UI with what the player shows.
pub fn sync(n: NowSnap) {
    if let Some(nav) = NAV.get() {
        *nav.bridge.now.lock() = n;
    }
}

pub fn stop() {
    if let Some(n) = NAV.get() {
        n.desk.stop();
    }
}

fn update_loop(n: &'static Nav) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(8));
        loop {
            let st = n.settings.lock().clone();
            if st.upd_check && !st.gh_token.trim().is_empty() && updater::check(&st.gh_token) {
                if updater::app_new() {
                    let tag = updater::STATE.lock().app.as_ref().map(|a| a.tag.clone()).unwrap_or_default();
                    log::add("CẬP NHẬT", &format!("Có bản app mới {tag}"));
                    if st.upd_auto {
                        install_app_update(n);
                    }
                }
                let fw = n.desk.view.lock().esp_ver(&n.desk.link);
                if updater::fw_new(&fw) {
                    log::add("CẬP NHẬT", "Có firmware ESP32 mới: vào Cài đặt > ESP32 để cập nhật");
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
        }
    });
}

/// Download the newest app release and hand it to the installer script; the app then closes.
pub fn install_app_update(n: &'static Nav) {
    let Some(a) = updater::STATE.lock().app.clone() else { return };
    if n.busy.swap(true, Ordering::Relaxed) {
        return;
    }
    let tok = n.settings.lock().gh_token.clone();
    let msg = n.msg.clone();
    let busy = n.busy.clone();
    let wake = n.bridge.wake.clone();
    std::thread::spawn(move || {
        let tag = a.tag.clone();
        match updater::download(&tok, &a.url, |pc| *msg.lock() = format!("Đang tải {tag}: {pc}%")) {
            Ok(exe) => {
                *msg.lock() = "Đang cài, app sẽ tự mở lại…".into();
                match updater::install_app(&exe) {
                    Ok(()) => QUIT.store(true, Ordering::Relaxed),
                    Err(e) => *msg.lock() = format!("Lỗi cài: {e}"),
                }
            }
            Err(e) => *msg.lock() = format!("Lỗi cập nhật: {e}"),
        }
        busy.store(false, Ordering::Relaxed);
        wake();
    });
}

/// A picture's bytes (cover art for the ESP32).
pub fn get_bytes(url: &str) -> Option<Vec<u8>> {
    let r = http::get(url, &[], std::time::Duration::from_secs(15), true, &|_, _| {}).ok()?;
    r.ok().then_some(r.body)
}

/// First start after NaviMusic Desktop 2.x: its Google sign-in (%APPDATA%\NaviMusicDesktop\account.json,
/// kept on this computer only) becomes this app's, so there is no need to sign in again.
pub fn import_sign_in(data_dir: &std::path::Path) {
    if crate::webmusic::Session::load(data_dir).is_some() {
        return;
    }
    let file = settings::dir().join("account.json");
    let Ok(t) = std::fs::read_to_string(&file) else { return };
    let Some(cookie) = serde_json::from_str::<serde_json::Value>(&t).ok().and_then(|v| v["cookie"].as_str().map(str::to_owned)) else { return };
    let s = crate::webmusic::Session::new(cookie, 0, None);
    if s.has_auth_cookie() && s.save(data_dir) {
        log::add("TÀI KHOẢN", "Đã dùng lại đăng nhập Google của bản 2.x");
    }
}

/// NaviMusic keeps its own profile, apart from a ytm-rs installed on the same computer: its own data
/// folder (%APPDATA%\NaviMusicDesktop\ytm), and with it its own single-instance pipe and sign-in
/// entries. Without this, a running ytm-rs would take this app's launch as its own and show itself.
/// First thing in main, while the process has one thread.
pub fn own_profile() {
    if std::env::var_os("YTM_DATA_DIR").is_some() {
        return;
    }
    let dir = settings::dir().join("ytm");
    let _ = std::fs::create_dir_all(&dir);
    // SAFETY: called before any other thread starts.
    unsafe { std::env::set_var("YTM_DATA_DIR", &dir) };
    import_sign_in(&dir);
}
