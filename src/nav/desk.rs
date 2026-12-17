//! Sends the music (this app's player, or another Windows player), cover art, lyrics, laptop stats, clock and
//! screensaver pictures to the ESP32; handles its commands (play / pause, next, previous, volume);
//! updates the ESP32 firmware over Bluetooth.

use crate::nav::lrc::LrcLine;
use crate::nav::proto;
use crate::nav::esp::{Event, Link, Q};
use crate::nav::Bridge;
use crate::nav::settings::Settings;
use crate::nav::sys::{self, OtherPlayer};
use crate::nav::{img, log};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the ESP32 shows, from whichever source is active.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub next_title: String,
    pub next_artist: String,
    pub playing: bool,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub internal: bool,
    pub thumb_url: String,
}

impl Shown {
    pub fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
}

/// State for the UI.
#[derive(Clone, Debug, Default)]
pub struct DeskView {
    pub esp_fw: String,
    pub land: bool,
    pub vol: i32,
    pub cpu: i32,
    pub ram: i32,
    pub bat: i32,
    pub chg: bool,
    pub cover_status: String,
    pub lyr_status: String,
    pub saver_status: String,
    pub ota_status: String,
    pub ota_busy: bool,
    pub ota_pct: u32,
    pub aod_pool_kb: i32,
    pub lyr_lines: Option<Vec<LrcLine>>,
    pub shown: Shown,
    pub other: OtherPlayer,
}

impl DeskView {
    /// Version to show / compare: as reported; none reported but OTA present = 8.36 (first OTA build often lost it).
    pub fn esp_ver(&self, link: &Link) -> String {
        if !self.esp_fw.is_empty() {
            self.esp_fw.clone()
        } else if link.is_connected() && link.has(proto::OTA) {
            "8.36".into()
        } else {
            String::new()
        }
    }
}

pub enum Act {
    Ota(Vec<u8>),
    SaverChanged,
    Resend,
    OtherToggle,
    OtherNext,
    OtherPrev,
    Volume(i32),
}

pub struct Desk {
    pub view: Mutex<DeskView>,
    pub link: Arc<Link>,
    music: Arc<Bridge>,
    settings: Arc<Mutex<Settings>>,
    acts: (crossbeam_channel::Sender<Act>, crossbeam_channel::Receiver<Act>),
    other_thumb: Mutex<(String, Option<Vec<u8>>)>,
}

struct Loop {
    last_media: String,
    track_key: String,
    track_at: Instant,
    clock_at: Option<Instant>,
    stats_sent: String,
    stats_sent_at: Option<Instant>,
    // cover
    cover_key: String,
    cover_done: bool,
    cover_frame: u8,
    cover_jpg: Option<Vec<u8>>,
    cover_tries: u32,
    cover_sent_at: Instant,
    cover_wait: bool,
    thumbs: Arc<Mutex<HashMap<String, Option<Vec<u8>>>>>,
    // lyrics
    lyr_key: String,
    lyr_sent_key: String,
    lyr_id: u8,
    lyr_busy: Arc<Mutex<bool>>,
    lyr_result: Arc<Mutex<Option<LyrFound>>>,
    lyr_sync_pos: i64,
    lyr_sync_playing: bool,
    lyr_sync_at: Option<Instant>,
    // screensaver
    aod_sig: String,
    aod_building: Arc<Mutex<bool>>,
    aod_built: Arc<Mutex<Option<AodBuild>>>,
    sig_at: Option<Instant>,
    aod_queue: Option<Vec<(u8, u8, Vec<u8>)>>,
    aod_idx: usize,
    aod_tries: u32,
    aod_seq: u8,
    aod_sent_at: Instant,
    aod_wait: bool,
    aod_want: String,
    // ota
    ota_bin: Option<Vec<u8>>,
    ota_sent: usize,
    ota_acked: usize,
    ota_ack_at: Instant,
}

/// (song key, lines, source)
type LyrFound = (String, Option<Vec<LrcLine>>, String);

struct AodBuild {
    sig: String,
    mode: i32,
    sec: i32,
    q: Vec<(u8, u8, Vec<u8>)>,
    status: String,
}

impl Desk {
    pub fn new(music: Arc<Bridge>, settings: Arc<Mutex<Settings>>) -> Arc<Desk> {
        let last = settings.lock().last_addr;
        Arc::new(Desk {
            view: Mutex::new(DeskView { vol: -1, cpu: -1, ram: -1, bat: -1, ..Default::default() }),
            link: Link::new(last),
            music,
            settings,
            acts: crossbeam_channel::unbounded(),
            other_thumb: Mutex::new((String::new(), None)),
        })
    }

    pub fn act(&self, a: Act) {
        let _ = self.acts.0.send(a);
    }

    pub fn start(self: &Arc<Self>) {
        self.link.start();
        let me = self.clone();
        std::thread::Builder::new().name("desk".into()).spawn(move || me.run()).ok();
    }

    pub fn stop(&self) {
        if self.link.is_connected() {
            self.link.cfg("PC0");
            std::thread::sleep(Duration::from_millis(250));
        }
        self.link.stop();
    }

    /// Cover of a song playing in another app (for the UI).
    pub fn other_thumb(&self, key: &str) -> Option<Vec<u8>> {
        let t = self.other_thumb.lock();
        if t.0 == key { t.1.clone() } else { None }
    }

    fn run(self: Arc<Self>) {
        sys::com_init();
        let mut watcher = sys::Watcher::new();
        let now = Instant::now();
        let mut l = Loop {
            last_media: String::new(),
            track_key: String::new(),
            track_at: now,
            clock_at: None,
            stats_sent: String::new(),
            stats_sent_at: None,
            cover_key: String::new(),
            cover_done: false,
            cover_frame: 0,
            cover_jpg: None,
            cover_tries: 0,
            cover_sent_at: now,
            cover_wait: false,
            thumbs: Default::default(),
            lyr_key: String::new(),
            lyr_sent_key: String::new(),
            lyr_id: 0,
            lyr_busy: Default::default(),
            lyr_result: Default::default(),
            lyr_sync_pos: 0,
            lyr_sync_playing: false,
            lyr_sync_at: None,
            aod_sig: String::new(),
            aod_building: Default::default(),
            aod_built: Default::default(),
            sig_at: None,
            aod_queue: None,
            aod_idx: 0,
            aod_tries: 0,
            aod_seq: 0,
            aod_sent_at: now,
            aod_wait: false,
            aod_want: String::new(),
            ota_bin: None,
            ota_sent: 0,
            ota_acked: 0,
            ota_ack_at: now,
        };
        let mut media_at: Option<Instant> = None;
        let mut stats_at: Option<Instant> = None;
        loop {
            while let Ok(ev) = self.link.events.1.try_recv() {
                match ev {
                    Event::Connected => self.on_connected(&mut l),
                    Event::Disconnected => self.ota_reset(&mut l),
                    Event::Cmd(c) => self.handle(&mut l, &watcher, &c),
                }
            }
            while let Ok(a) = self.acts.1.try_recv() {
                match a {
                    Act::Ota(b) => self.start_ota(&mut l, b),
                    Act::SaverChanged => l.aod_sig.clear(),
                    Act::Resend => {
                        l.last_media.clear();
                        l.cover_key.clear();
                        l.lyr_sent_key.clear();
                        l.aod_sig.clear();
                    }
                    Act::OtherToggle => watcher.toggle(),
                    Act::OtherNext => watcher.next(),
                    Act::OtherPrev => watcher.prev(),
                    Act::Volume(v) => self.send_vol(sys::volume_set(v)),
                }
            }
            if stats_at.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
                stats_at = Some(Instant::now());
                self.stats_tick(&mut l);
            }
            if media_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
                media_at = Some(Instant::now());
                let other = watcher.poll();
                if !other.title.is_empty() {
                    let k = other.key();
                    let mut t = self.other_thumb.lock();
                    if t.0 != k
                        && let Some(b) = watcher.thumb(&k)
                    {
                        *t = (k, Some(b));
                    }
                }
                self.media_tick(&mut l, other);
            }
            if self.link.is_connected() {
                self.cover_tick(&mut l);
                self.lyr_tick(&mut l);
                self.saver_tick(&mut l);
                self.ota_watch(&mut l);
                if l.clock_at.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                    l.clock_at = Some(Instant::now());
                    self.link.cfg(&proto::clock(&chrono::Local::now()));
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn on_connected(&self, l: &mut Loop) {
        self.link.cfg("PC1"); // this connection is the laptop: desktop mode
        self.link.cfg("FV"); // ask the firmware version
        self.view.lock().esp_fw.clear();
        self.link.cfg(&proto::clock(&chrono::Local::now()));
        l.clock_at = Some(Instant::now());
        l.last_media.clear();
        l.cover_key.clear();
        l.cover_done = false;
        l.lyr_sent_key.clear();
        l.aod_sig.clear();
        l.stats_sent.clear();
        l.stats_sent_at = None;
        l.aod_queue = None;
        self.ota_reset(l);
        let addr = self.link.addr.load(std::sync::atomic::Ordering::Relaxed);
        let mut s = self.settings.lock();
        if s.last_addr != addr && addr != 0 {
            s.last_addr = addr;
            s.save();
        }
    }

    fn handle(&self, l: &mut Loop, watcher: &sys::Watcher, c: &str) {
        let (name, arg) = proto::parse_cmd(c);
        let internal = self.view.lock().shown.internal;
        match name.as_str() {
            "PLAY_PAUSE" => {
                if internal {
                    self.music.toggle()
                } else {
                    watcher.toggle()
                }
            }
            "NEXT" => {
                if internal {
                    self.music.next()
                } else {
                    watcher.next()
                }
            }
            "PREV" => {
                if internal {
                    self.music.prev()
                } else {
                    watcher.prev()
                }
            }
            "VOL_UP" => self.send_vol(sys::volume_step(1)),
            "VOL_DOWN" => self.send_vol(sys::volume_step(-1)),
            "VOLS" => {
                if let Ok(n) = arg.trim_start_matches('+').parse::<i32>() {
                    self.send_vol(sys::volume_step(n.clamp(-5, 5)));
                }
            }
            "SYNC" => {
                l.last_media.clear();
                l.cover_key.clear();
                l.lyr_sent_key.clear();
                log::add("ESP32", "Yêu cầu nạp lại nhạc");
            }
            "ACK" => self.cover_ack(l, &arg),
            "AODACK" => self.aod_ack(l, &arg),
            "OTA" => self.ota_msg(l, &arg),
            "FWV" => {
                self.view.lock().esp_fw = arg.trim().to_string();
                log::add("ESP32", &format!("Firmware {}", arg.trim()));
            }
            "AODS" => {
                let p: Vec<&str> = arg.split(':').collect();
                if p.len() >= 5
                    && let Ok(kb) = p[4].parse()
                {
                    self.view.lock().aod_pool_kb = kb;
                }
            }
            n if n.len() == 4 && n.starts_with("ROT") && n.as_bytes()[3].is_ascii_digit() => {
                let land = ((n.as_bytes()[3] - b'0') & 1) == 1;
                let mut v = self.view.lock();
                if land != v.land {
                    v.land = land;
                    l.cover_key.clear(); // rotated: send the cover again at the right size
                }
            }
            _ => {}
        }
    }

    fn send_vol(&self, v: i32) {
        self.view.lock().vol = v;
        if v >= 0 {
            self.link.cfg(&format!("V{v}"));
        }
    }

    // ------------------------------------------------------------ stats
    fn stats_tick(&self, l: &mut Loop) {
        let (cpu, ram) = (sys::cpu(), sys::ram());
        let (bat, chg) = sys::battery();
        {
            let mut v = self.view.lock();
            v.cpu = cpu;
            v.ram = ram;
            v.bat = bat;
            v.chg = chg;
            if v.vol < 0 {
                v.vol = sys::volume_get();
            }
        }
        if !self.link.is_connected() {
            return;
        }
        let cpu5 = ((cpu as f64 / 5.0).round() as i32) * 5; // round to 5 %: fewer redraws on the ESP32
        let s = proto::stats(cpu5, ram, bat, chg);
        if s != l.stats_sent || l.stats_sent_at.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            l.stats_sent = s.clone();
            l.stats_sent_at = Some(Instant::now());
            self.link.cfg(&s);
        }
    }

    // ------------------------------------------------------------ music
    fn media_tick(&self, l: &mut Loop, other: OtherPlayer) {
        let m = self.music.now();
        let use_internal = !m.title.is_empty() && (m.playing || m.loading || !other.playing);
        let n = match use_internal {
            true => Shown {
                title: m.title.clone(),
                artist: m.artist.clone(),
                album: m.album.clone(),
                app: "NaviMusic".into(),
                next_title: m.next_title.clone(),
                next_artist: m.next_artist.clone(),
                playing: m.playing,
                pos_ms: m.pos_ms,
                dur_ms: m.dur_ms,
                internal: true,
                thumb_url: m.thumb_url.clone(),
            },
            _ => Shown {
                title: other.title.clone(),
                artist: other.artist.clone(),
                album: other.album.clone(),
                app: other.app.clone(),
                playing: other.playing,
                pos_ms: other.pos_now(),
                dur_ms: other.dur_ms,
                ..Default::default()
            },
        };
        if n.key() != l.track_key {
            l.track_key = n.key();
            l.track_at = Instant::now();
        }
        let line = proto::media_line(&n.title, &n.artist, &n.next_title, &n.next_artist, n.playing);
        {
            let mut v = self.view.lock();
            v.shown = n;
            v.other = other;
        }
        if self.link.is_connected() && line != l.last_media {
            l.last_media = line.clone();
            self.link.send(proto::MEDIA, line.into_bytes(), Q::Hi);
        }
    }

    fn thumb(&self, l: &Loop, n: &Shown) -> Option<Vec<u8>> {
        if !n.internal {
            return self.other_thumb(&n.key());
        }
        let key = n.thumb_url.clone();
        if key.is_empty() {
            return None;
        }
        let mut t = l.thumbs.lock();
        if let Some(v) = t.get(&key) {
            return v.clone();
        }
        t.insert(key.clone(), None);
        if t.len() > 20 {
            t.clear();
        }
        drop(t);
        let cache = l.thumbs.clone();
        std::thread::spawn(move || {
            let b = crate::nav::get_bytes(&key);
            cache.lock().insert(key, b);
        });
        None
    }

    // ------------------------------------------------------------ cover
    fn cover_tick(&self, l: &mut Loop) {
        let (n, land) = {
            let v = self.view.lock();
            (v.shown.clone(), v.land)
        };
        let set = |s: &str| self.view.lock().cover_status = s.to_string();
        if n.key() != l.cover_key {
            l.cover_key = n.key();
            l.cover_done = false;
            l.cover_jpg = None;
            l.cover_tries = 0;
            l.cover_wait = false;
            l.cover_frame = l.cover_frame.wrapping_add(1);
            self.link.clear(Q::Bulk);
            self.link.send_all(proto::COVER, proto::image_frames(l.cover_frame, None, self.link.mtu()), Q::Bulk); // clear the old cover
            set(if n.title.is_empty() { "Chưa có bài đang phát" } else { "Đang lấy ảnh bìa…" });
            return;
        }
        if l.cover_done || n.title.is_empty() {
            return;
        }
        if l.cover_wait {
            if l.cover_sent_at.elapsed() < Duration::from_secs(6) {
                return;
            }
            l.cover_wait = false;
            if l.cover_tries >= 3 {
                l.cover_done = true;
                set("ESP32 không xác nhận ảnh bìa");
                return;
            }
        }
        if l.cover_jpg.is_none() {
            if l.track_at.elapsed() < Duration::from_millis(800) {
                return; // let the player load its picture
            }
            let Some(th) = self.thumb(l, &n) else {
                if l.track_at.elapsed() > Duration::from_secs(8) {
                    l.cover_done = true;
                    set("Trình phát không có ảnh bìa");
                }
                return;
            };
            let size = if land { 288 } else { 320 };
            match img::fill_bytes(&th, size, size, 60000) {
                Ok(j) => l.cover_jpg = Some(j),
                Err(e) => {
                    l.cover_done = true;
                    set(&format!("Ảnh bìa lỗi: {e}"));
                    return;
                }
            }
        }
        let j = l.cover_jpg.clone().unwrap();
        l.cover_tries += 1;
        l.cover_frame = l.cover_frame.wrapping_add(1);
        self.link.send_all(proto::COVER, proto::image_frames(l.cover_frame, Some(&j), self.link.mtu()), Q::Bulk);
        l.cover_wait = true;
        l.cover_sent_at = Instant::now();
        set(&format!("Đang gửi ảnh bìa ({} KB)", j.len() / 1024));
    }

    fn cover_ack(&self, l: &mut Loop, arg: &str) {
        let p: Vec<&str> = arg.split(':').collect(); // C:<frame>:<1|0>
        if p.len() < 3 || p[0] != "C" || !l.cover_wait {
            return;
        }
        let Ok(f) = p[1].parse::<i64>() else { return };
        if f as u8 != l.cover_frame {
            return;
        }
        l.cover_wait = false;
        if p[2] == "1" {
            l.cover_done = true;
            self.view.lock().cover_status = "Đã gửi ảnh bìa".into();
        }
    }

    // ------------------------------------------------------------ lyrics
    fn lyr_tick(&self, l: &mut Loop) {
        let n = self.view.lock().shown.clone();
        let on = self.settings.lock().lyrics;
        if !on || n.title.is_empty() {
            if l.lyr_sent_key != "off" {
                l.lyr_sent_key = "off".into();
                l.lyr_key.clear();
                self.link.send(proto::LYR, proto::lyr_clear(l.lyr_id), Q::Lyr);
                let mut v = self.view.lock();
                v.lyr_lines = None;
                v.lyr_status = if on { String::new() } else { "Đã tắt lời bài hát".into() };
            }
            return;
        }
        // this app's player: the lyrics Now playing shows (ytm-rs's sources, word timing when they have it)
        if n.internal {
            let m = self.music.now();
            let (key, lines, status) = match (&m.lyrics, m.lyrics_loading) {
                (Some(a), _) => {
                    let words = a.lines.iter().any(|x| !x.words.is_empty());
                    (format!("{}|{}", n.key(), a.key), Some(a.lines.clone()).filter(|x| !x.is_empty()), format!("{} · {} dòng{}", a.src, a.lines.len(), if words { " · chạy từng chữ" } else { "" }))
                }
                (None, true) => ("loading".to_string(), None, "Đang tra lời…".to_string()),
                (None, false) => (format!("{}|none", n.key()), None, "Không có lời có thời gian cho bài này".to_string()),
            };
            if key != l.lyr_key {
                l.lyr_key = key;
                l.lyr_id = l.lyr_id.wrapping_add(1);
                self.link.clear(Q::Lyr);
                self.link.send(proto::LYR, proto::lyr_clear(l.lyr_id), Q::Lyr);
                l.lyr_sent_key.clear();
                let mut v = self.view.lock();
                v.lyr_lines = lines;
                v.lyr_status = status;
            }
            self.lyr_send(l, &n);
            return;
        }
        // result of a lookup
        if let Some((key, lines, src)) = l.lyr_result.lock().take()
            && key == l.lyr_key
        {
            let mut v = self.view.lock();
            v.lyr_status = match &lines {
                Some(x) => format!("{src} · {} dòng", x.len()),
                None => "Không có lời có thời gian cho bài này".into(),
            };
            v.lyr_lines = lines;
        }
        let busy = *l.lyr_busy.lock();
        if n.key() != l.lyr_key && !busy && l.track_at.elapsed() > Duration::from_millis(600) {
            l.lyr_key = n.key();
            *l.lyr_busy.lock() = true;
            l.lyr_id = l.lyr_id.wrapping_add(1);
            self.link.clear(Q::Lyr);
            self.link.send(proto::LYR, proto::lyr_clear(l.lyr_id), Q::Lyr);
            l.lyr_sent_key.clear();
            {
                let mut v = self.view.lock();
                v.lyr_lines = None;
                v.lyr_status = "Đang tra lời…".into();
            }
            let (busy, res, key) = (l.lyr_busy.clone(), l.lyr_result.clone(), n.key());
            std::thread::spawn(move || {
                let (lines, src) = crate::nav::lyrics::fetch(&n.title, &n.artist, &n.album, n.dur_ms);
                *res.lock() = Some((key, lines, src));
                *busy.lock() = false;
            });
            return;
        }
        if busy || n.key() != l.lyr_key {
            return;
        }
        self.lyr_send(l, &n);
    }

    /// Send the lyrics once, then keep the ESP32's position in step.
    fn lyr_send(&self, l: &mut Loop, n: &Shown) {
        let lines = self.view.lock().lyr_lines.clone();
        let Some(lines) = lines else { return };
        if l.lyr_sent_key != l.lyr_key {
            self.link.send_all(proto::LYR, proto::lyr_all(l.lyr_id, &lines, self.link.mtu()), Q::Lyr);
            l.lyr_sent_key = l.lyr_key.clone();
            l.lyr_sync_at = None;
            return;
        }
        if self.link.pending(Q::Lyr) > 0 {
            return;
        }
        let pos = n.pos_ms;
        let est = l.lyr_sync_pos + if l.lyr_sync_playing { l.lyr_sync_at.map_or(0, |t| t.elapsed().as_millis() as i64) } else { 0 };
        if l.lyr_sync_at.is_none_or(|t| t.elapsed() > Duration::from_secs(4)) || n.playing != l.lyr_sync_playing || (est - pos).abs() > 350 {
            l.lyr_sync_at = Some(Instant::now());
            l.lyr_sync_pos = pos;
            l.lyr_sync_playing = n.playing;
            self.link.send(proto::LYR, proto::lyr_sync(l.lyr_id, pos, n.playing), Q::Lyr);
        }
    }

    // ------------------------------------------------------------ screensaver
    pub fn saver_files(s: &Settings) -> Vec<String> {
        match s.saver_mode {
            1 => {
                let w = sys::wallpaper();
                if w.is_empty() { vec![] } else { vec![w] }
            }
            2 => s.saver_images.iter().filter(|p| std::path::Path::new(p).exists()).take(20).cloned().collect(),
            _ => vec![],
        }
    }

    fn sig(s: &Settings) -> String {
        let mut o = format!("{}|{}", s.saver_mode, s.saver_sec);
        for p in Self::saver_files(s) {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            o += &format!("|{p}@{t}");
        }
        o
    }

    fn saver_tick(&self, l: &mut Loop) {
        if let Some(b) = l.aod_built.lock().take() {
            self.link.cfg(if b.mode == 0 || b.q.is_empty() { "DK0" } else { "DK1" });
            self.link.cfg(&format!("AS{}", b.sec.clamp(5, 3600)));
            self.link.send(proto::AOD, proto::aod_clear(), Q::Bulk);
            l.aod_want = b.sig.clone();
            self.view.lock().saver_status = b.status;
            if b.mode == 0 || b.q.is_empty() {
                l.aod_sig = b.sig;
            } else {
                l.aod_idx = 0;
                l.aod_tries = 0;
                l.aod_wait = false;
                l.aod_queue = Some(b.q);
            }
        }
        if l.aod_queue.is_some() {
            self.aod_pump(l);
            return;
        }
        if *l.aod_building.lock() || (!l.aod_sig.is_empty() && l.sig_at.is_some_and(|t| t.elapsed() < Duration::from_secs(15))) {
            return;
        }
        l.sig_at = Some(Instant::now());
        let s = self.settings.lock().clone();
        let sig = Self::sig(&s);
        if sig == l.aod_sig {
            return;
        }
        *l.aod_building.lock() = true;
        let pool_kb = self.view.lock().aod_pool_kb;
        let (building, built) = (l.aod_building.clone(), l.aod_built.clone());
        std::thread::spawn(move || {
            let files = Self::saver_files(&s);
            let budget = (if pool_kb > 0 { pool_kb } else { 2048 }) as usize * 1024 - 64 * 1024;
            let (mut q, mut used, mut item, mut skipped) = (vec![], 0usize, 0u8, 0);
            for f in &files {
                let (Ok(a), Ok(b)) = (img::fill_file(f, 480, 320, 70000), img::fill_file(f, 320, 480, 70000)) else {
                    skipped += 1;
                    continue;
                };
                if used + a.len() + b.len() > budget || q.len() + 2 > 64 {
                    skipped += 1;
                    continue;
                }
                used += a.len() + b.len();
                q.push((item, 0, a));
                q.push((item, 1, b));
                item += 1;
            }
            let status = if s.saver_mode == 0 {
                "Màn chờ: đồng hồ".to_string()
            } else if q.is_empty() {
                if s.saver_mode == 1 { "Không đọc được ảnh nền Windows, dùng đồng hồ".into() } else { "Chưa chọn ảnh, dùng đồng hồ".into() }
            } else {
                format!("Đang gửi ảnh màn chờ 0/{} ({} KB){}", q.len(), used / 1024, if skipped > 0 { format!(", bỏ qua {skipped} ảnh") } else { String::new() })
            };
            *built.lock() = Some(AodBuild { sig, mode: s.saver_mode, sec: s.saver_sec, q, status });
            *building.lock() = false;
        });
    }

    fn aod_pump(&self, l: &mut Loop) {
        let Some(q) = l.aod_queue.as_ref() else { return };
        if l.aod_wait {
            if l.aod_sent_at.elapsed() < Duration::from_secs(8) {
                return;
            }
            l.aod_wait = false;
            if l.aod_tries >= 3 {
                l.aod_idx += 1;
                l.aod_tries = 0;
            }
        }
        if l.aod_idx >= q.len() {
            let n = q.len() / 2;
            l.aod_queue = None;
            l.aod_sig = l.aod_want.clone();
            self.view.lock().saver_status = format!("Đã gửi {n} ảnh màn chờ lên ESP32");
            return;
        }
        if self.link.pending(Q::Bulk) > 0 {
            return;
        }
        let (item, orient, jpg) = &q[l.aod_idx];
        if l.aod_tries == 0 {
            l.aod_seq = l.aod_seq.wrapping_add(1); // a resend keeps its seq: the ESP32 spots the duplicate
        }
        l.aod_tries += 1;
        self.link.send_all(proto::AOD, proto::aod_frames(l.aod_seq, *item, *orient, 1000, jpg, self.link.mtu()), Q::Bulk);
        l.aod_wait = true;
        l.aod_sent_at = Instant::now();
    }

    fn aod_ack(&self, l: &mut Loop, arg: &str) {
        let p: Vec<&str> = arg.split(':').collect(); // <seq>:<1|0>
        let Some(q) = l.aod_queue.as_ref() else { return };
        if p.len() < 2 || p[0].parse::<i64>().map(|s| s as u8) != Ok(l.aod_seq) {
            return;
        }
        l.aod_wait = false;
        if p[1] == "1" {
            l.aod_idx += 1;
            l.aod_tries = 0;
            self.view.lock().saver_status = format!("Đang gửi ảnh màn chờ {}/{}", l.aod_idx, q.len());
        }
    }

    // ------------------------------------------------------------ firmware update over BLE
    fn ota_reset(&self, l: &mut Loop) {
        let mut v = self.view.lock();
        if v.ota_busy {
            v.ota_busy = false;
            l.ota_bin = None;
            v.ota_status = "Mất kết nối khi đang gửi firmware. ESP32 vẫn chạy bản cũ.".into();
        }
    }

    fn start_ota(&self, l: &mut Loop, bin: Vec<u8>) {
        let mut v = self.view.lock();
        if v.ota_busy {
            return;
        }
        if !self.link.is_connected() {
            v.ota_status = "ESP32 chưa kết nối".into();
            return;
        }
        if !self.link.has(proto::OTA) {
            v.ota_status = "Firmware trên ESP32 chưa hỗ trợ cập nhật qua Bluetooth".into();
            return;
        }
        v.ota_busy = true;
        v.ota_pct = 0;
        v.ota_status = "Đang chờ ESP32 sẵn sàng…".into();
        drop(v);
        let md5 = crate::nav::updater::md5_hex(&bin);
        log::add("CẬP NHẬT", &format!("Gửi firmware {} KB sang ESP32", bin.len() / 1024));
        self.link.clear(Q::Ota);
        self.link.send(proto::OTA, proto::ota_begin(bin.len(), &md5), Q::Ota);
        l.ota_bin = Some(bin);
        l.ota_sent = 0;
        l.ota_acked = 0;
        l.ota_ack_at = Instant::now();
    }

    fn ota_fill(&self, l: &mut Loop) {
        let Some(b) = l.ota_bin.as_ref() else { return };
        let mut list = vec![];
        while l.ota_sent < b.len() && l.ota_sent - l.ota_acked.min(l.ota_sent) < 16 * 1024 {
            let p = proto::ota_data(b, l.ota_sent, self.link.mtu());
            l.ota_sent += p.len() - 5;
            list.push(p);
        }
        if !list.is_empty() {
            self.link.send_all(proto::OTA, list, Q::Ota);
        }
    }

    fn ota_stop(&self, l: &mut Loop, msg: &str) {
        l.ota_bin = None;
        self.link.clear(Q::Ota);
        let mut v = self.view.lock();
        v.ota_busy = false;
        v.ota_status = msg.to_string();
        log::add("CẬP NHẬT", msg);
    }

    fn ota_msg(&self, l: &mut Loop, m: &str) {
        if !self.view.lock().ota_busy {
            return;
        }
        let len = l.ota_bin.as_ref().map_or(1, |b| b.len().max(1));
        if m == "R" {
            l.ota_ack_at = Instant::now();
            self.view.lock().ota_status = "Đang gửi firmware: 0%".into();
            self.ota_fill(l);
        } else if let Some(a) = m.strip_prefix("A:") {
            if let Ok(a) = a.parse() {
                l.ota_acked = a;
            }
            l.ota_ack_at = Instant::now();
            let pct = (l.ota_acked * 100 / len) as u32;
            {
                let mut v = self.view.lock();
                v.ota_pct = pct;
                v.ota_status = format!("Đang gửi firmware: {pct}%");
            }
            self.ota_fill(l);
        } else if m == "OK" {
            self.ota_stop(l, "Đã cập nhật ESP32, đang khởi động lại…");
        } else if let Some(e) = m.strip_prefix("E:") {
            self.ota_stop(l, &format!("ESP32 báo lỗi: {e}. ESP32 vẫn chạy bản cũ."));
        }
    }

    fn ota_watch(&self, l: &mut Loop) {
        if !self.view.lock().ota_busy {
            return;
        }
        if l.ota_ack_at.elapsed() > Duration::from_secs(40) {
            self.link.clear(Q::Ota);
            self.link.send(proto::OTA, proto::ota_abort(), Q::Ota);
            self.ota_stop(l, "ESP32 không phản hồi, đã hủy cập nhật. ESP32 vẫn chạy bản cũ.");
        } else if l.ota_ack_at.elapsed() > Duration::from_secs(3) && l.ota_sent > l.ota_acked {
            self.link.clear(Q::Ota);
            l.ota_sent = l.ota_acked;
            l.ota_ack_at = Instant::now();
            self.ota_fill(l);
        }
    }
}
