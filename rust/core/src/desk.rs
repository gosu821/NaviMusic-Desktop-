//! Bo nao cua app: dua nhac (Windows hoac trinh phat nhu ytm-rs / trinh phat rieng), anh bia, loi bai hat,
//! thong so may, gio va anh man cho sang ESP32; nhan lenh tu ESP32 (phat/dung, bai truoc/sau, am luong);
//! cap nhat firmware ESP32 qua BLE. Viet lai tu Desk.cs (ban C#), chay duoc voi moi truong gia de kiem thu.

use crate::link::{CONNECTED, Link, Q};
use crate::lrc::LrcLine;
use crate::lyrics::{Http, Lyrics};
use crate::proto;
use crate::settings::Settings;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

const NEVER: i64 = i64::MIN / 4;

/// Bai dang phat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    /// Bai tiep theo (chi trinh phat co hang cho moi biet).
    pub next_title: String,
    pub next_artist: String,
    pub playing: bool,
    pub pos_ms: i64,
    pub dur_ms: i64,
    /// Thoi diem (dong ho don dieu cua Env, ms) ung voi pos_ms.
    pub pos_at: i64,
    /// Link anh bia (trinh phat); trong voi nhac Windows.
    pub cover_url: String,
}

impl NowPlaying {
    pub fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
    pub fn pos_now(&self, now_ms: i64) -> i64 {
        if self.playing {
            self.pos_ms + (now_ms - self.pos_at).max(0)
        } else {
            self.pos_ms
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCmd {
    PlayPause,
    Next,
    Prev,
}

/// Nhung gi bo nao can tu he dieu hanh (Windows that, hoac gia khi kiem thu).
pub trait Env: Send + Sync + 'static {
    /// Dong ho don dieu (ms).
    fn now_ms(&self) -> i64;
    /// (giay Unix, lech mui gio theo phut) cua gio dia phuong.
    fn local_clock(&self) -> (i64, i32);
    /// Bai dang phat theo bo dieu khien media cua Windows.
    fn media_poll(&self) -> NowPlaying;
    /// Anh bia goc cua bai `key` tu Windows (None neu trinh phat khong co).
    fn media_thumb(&self, key: &str) -> Option<Vec<u8>>;
    fn media_cmd(&self, c: MediaCmd);
    /// Am luong 0..100 (-1 neu loi).
    fn vol_get(&self) -> i32;
    /// Tang/giam `steps` nac (moi nac 4%), tra am luong moi.
    fn vol_step(&self, steps: i32) -> i32;
    fn cpu(&self) -> i32;
    fn ram(&self) -> i32;
    /// (% pin hoac -1 neu khong co pin, dang sac)
    fn battery(&self) -> (i32, bool);
    /// Duong dan anh nen Windows dang dung.
    fn wallpaper(&self) -> Option<String>;
    fn http(&self) -> Arc<dyn Http>;
    /// Tai anh (bia bai).
    fn fetch_bytes(&self, url: &str) -> Option<Vec<u8>>;
    /// Chay viec nang (tra loi, chuan bi anh). Kiem thu co the chay ngay tai cho.
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }
}

/// Trinh phat co the dieu khien tu ESP32 (ytm-rs qua WebSocket, hoac trinh phat rieng cua app).
pub trait Player: Send + Sync {
    fn name(&self) -> String;
    /// Bai dang phat (None neu chua noi / khong co bai).
    fn now(&self, now_ms: i64) -> Option<NowPlaying>;
    fn cmd(&self, c: MediaCmd);
}

enum Done {
    Thumb(String, Option<Vec<u8>>),
    Lyrics {
        key: String,
        lines: Option<Vec<LrcLine>>,
        status: String,
    },
    Aod(AodBuilt),
}

struct AodBuilt {
    sig: String,
    mode: i32,
    sec: i32,
    q: Vec<(u8, u8, Vec<u8>)>,
    used: usize,
    skipped: usize,
    err: Option<String>,
}

/// Trang thai cho giao dien (doc qua Desk::view).
#[derive(Clone, Debug, Default)]
pub struct View {
    pub now: NowPlaying,
    pub source: String,
    pub esp_ver: String,
    /// Phien ban firmware ESP32 bao qua FWV (trong neu firmware cu).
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
    pub lyr_lines: Option<Vec<LrcLine>>,
    pub lyr_index: i32,
}

pub struct Desk {
    pub env: Arc<dyn Env>,
    pub link: Arc<Link>,
    pub settings: Arc<Mutex<Settings>>,
    pub players: Vec<Arc<dyn Player>>,
    lyrics: Arc<Lyrics>,
    done_tx: Sender<Done>,
    done_rx: Receiver<Done>,
    local_cmds: Vec<String>,

    pub now: NowPlaying,
    /// Chi so trinh phat dang dung trong `players` (None = nhac Windows).
    pub source: Option<usize>,
    pl_thumb_key: String,
    pl_thumb: Option<Vec<u8>>,
    pl_thumb_busy: bool,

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
    pub aod_pool_kb: i32,
    pub lyr_lines: Option<Vec<LrcLine>>,

    media_at: i64,
    stats_at: i64,
    clock_at: i64,
    stats_sent: String,
    stats_sent_at: i64,
    last_media: String,
    track_key: String,
    track_at: i64,

    cover_key: String,
    cover_done: bool,
    cover_frame: u8,
    cover_jpg: Option<Vec<u8>>,
    cover_tries: u32,
    cover_sent_at: i64,
    cover_wait: bool,

    lyr_key: String,
    lyr_sent_key: String,
    lyr_id: u8,
    lyr_busy: bool,
    lyr_sync_pos: i64,
    lyr_sync_playing: bool,
    lyr_sync_at: i64,

    aod_sig: String,
    aod_building: bool,
    sig_at: i64,
    aod_queue: Option<Vec<(u8, u8, Vec<u8>)>>,
    aod_idx: usize,
    aod_tries: u32,
    aod_seq: u8,
    aod_sent_at: i64,
    aod_wait: bool,
    aod_want: String,

    ota_bin: Option<Arc<Vec<u8>>>,
    ota_sent: usize,
    ota_acked: usize,
    ota_ack_at: i64,
}

fn log(tag: &str, msg: &str) {
    crate::log::add(tag, msg);
}

impl Desk {
    pub fn new(
        env: Arc<dyn Env>,
        link: Arc<Link>,
        settings: Arc<Mutex<Settings>>,
        players: Vec<Arc<dyn Player>>,
    ) -> Desk {
        let (done_tx, done_rx) = channel();
        Desk {
            env,
            link,
            settings,
            players,
            lyrics: Arc::new(Lyrics::default()),
            done_tx,
            done_rx,
            local_cmds: Vec::new(),
            now: NowPlaying::default(),
            source: None,
            pl_thumb_key: String::new(),
            pl_thumb: None,
            pl_thumb_busy: false,
            esp_fw: String::new(),
            land: false,
            vol: -1,
            cpu: -1,
            ram: -1,
            bat: -1,
            chg: false,
            cover_status: String::new(),
            lyr_status: String::new(),
            saver_status: String::new(),
            ota_status: String::new(),
            ota_busy: false,
            aod_pool_kb: 0,
            lyr_lines: None,
            media_at: NEVER,
            stats_at: NEVER,
            clock_at: NEVER,
            stats_sent: String::new(),
            stats_sent_at: NEVER,
            last_media: String::new(),
            track_key: String::new(),
            track_at: 0,
            cover_key: String::new(),
            cover_done: false,
            cover_frame: 0,
            cover_jpg: None,
            cover_tries: 0,
            cover_sent_at: NEVER,
            cover_wait: false,
            lyr_key: String::new(),
            lyr_sent_key: String::new(),
            lyr_id: 0,
            lyr_busy: false,
            lyr_sync_pos: 0,
            lyr_sync_playing: false,
            lyr_sync_at: NEVER,
            aod_sig: String::new(),
            aod_building: false,
            sig_at: NEVER,
            aod_queue: None,
            aod_idx: 0,
            aod_tries: 0,
            aod_seq: 0,
            aod_sent_at: NEVER,
            aod_wait: false,
            aod_want: String::new(),
            ota_bin: None,
            ota_sent: 0,
            ota_acked: 0,
            ota_ack_at: NEVER,
        }
    }

    fn t(&self) -> i64 {
        self.env.now_ms()
    }

    /// Phien ban de hien / so: so ESP32 bao; chua bao ma co kenh OTA => 8.36 (ban OTA dau tien, hay mat tin FWV).
    pub fn esp_ver(&self) -> String {
        if !self.esp_fw.is_empty() {
            self.esp_fw.clone()
        } else if self.link.connected() && self.link.has(proto::OTA) {
            "8.36".into()
        } else {
            String::new()
        }
    }

    pub fn view(&self) -> View {
        let pos = self.now.pos_now(self.t());
        View {
            now: self.now.clone(),
            source: match self.source {
                Some(i) => self.players[i].name(),
                None => self.now.app.clone(),
            },
            esp_ver: self.esp_ver(),
            esp_fw: self.esp_fw.clone(),
            land: self.land,
            vol: self.vol,
            cpu: self.cpu,
            ram: self.ram,
            bat: self.bat,
            chg: self.chg,
            cover_status: self.cover_status.clone(),
            lyr_status: self.lyr_status.clone(),
            saver_status: self.saver_status.clone(),
            ota_status: self.ota_status.clone(),
            ota_busy: self.ota_busy,
            lyr_index: self
                .lyr_lines
                .as_ref()
                .map_or(-1, |l| crate::lrc::index_at(l, pos)),
            lyr_lines: self.lyr_lines.clone(),
        }
    }

    pub fn play_pause(&mut self) {
        self.local_cmds.push("PLAY_PAUSE".into());
    }
    pub fn next(&mut self) {
        self.local_cmds.push("NEXT".into());
    }
    pub fn prev(&mut self) {
        self.local_cmds.push("PREV".into());
    }

    /// Thoat app: bao ESP32 roi khoi desktop mode.
    pub fn quit(&self) {
        if self.link.connected() {
            self.link.cfg("PC0");
        }
    }

    /// Mot vong 200 ms.
    pub fn tick(&mut self) {
        while let Ok(d) = self.done_rx.try_recv() {
            self.on_done(d);
        }
        let mut cmds = std::mem::take(&mut self.local_cmds);
        cmds.extend(self.link.take_cmds());
        for c in cmds {
            self.handle(&c);
        }
        let now = self.t();
        if now - self.stats_at > 3000 {
            self.stats_at = now;
            self.stats_tick();
        }
        if now - self.media_at > 500 {
            self.media_at = now;
            self.media_tick();
        }
        if self.link.connected() {
            self.cover_tick();
            self.lyr_tick();
            self.saver_tick();
            self.ota_watch();
            if now - self.clock_at > 10 * 60 * 1000 {
                self.clock_at = now;
                let (e, o) = self.env.local_clock();
                self.link.cfg(&proto::clock(e, o));
            }
        }
    }

    fn on_done(&mut self, d: Done) {
        match d {
            Done::Thumb(key, b) => {
                self.pl_thumb = b;
                self.pl_thumb_key = key;
                self.pl_thumb_busy = false;
            }
            Done::Lyrics { key, lines, status } => {
                self.lyr_busy = false;
                if key != self.lyr_key {
                    return;
                }
                self.lyr_lines = lines;
                self.lyr_status = status;
            }
            Done::Aod(b) => self.aod_built(b),
        }
    }

    fn on_connected(&mut self) {
        self.link.cfg("PC1"); // ESP32: ket noi nay la laptop => desktop mode
        self.link.cfg("FV"); // hoi phien ban firmware
        self.esp_fw.clear();
        let (e, o) = self.env.local_clock();
        self.link.cfg(&proto::clock(e, o));
        self.clock_at = self.t();
        self.last_media.clear();
        self.cover_key.clear();
        self.cover_done = false;
        self.lyr_sent_key.clear();
        self.aod_sig.clear();
        self.sig_at = NEVER;
        self.stats_sent.clear();
        self.stats_sent_at = NEVER;
        self.aod_queue = None;
        self.ota_reset();
    }

    // ------------------------------------------------------------ lenh tu ESP32
    fn media(&self, c: MediaCmd) {
        match self.source {
            Some(i) => self.players[i].cmd(c),
            None => self.env.media_cmd(c),
        }
    }

    fn handle(&mut self, c: &str) {
        if c == CONNECTED {
            self.on_connected();
            return;
        }
        let (name, arg) = proto::parse_cmd(c);
        match name.as_str() {
            "PLAY_PAUSE" => self.media(MediaCmd::PlayPause),
            "NEXT" => self.media(MediaCmd::Next),
            "PREV" => self.media(MediaCmd::Prev),
            "VOL_UP" => self.send_vol(self.env.vol_step(1)),
            "VOL_DOWN" => self.send_vol(self.env.vol_step(-1)),
            "VOLS" => {
                if let Ok(n) = arg.trim_start_matches('+').parse::<i32>() {
                    self.send_vol(self.env.vol_step(n.clamp(-5, 5)));
                }
            }
            "SYNC" => {
                self.last_media.clear();
                self.cover_key.clear();
                self.lyr_sent_key.clear();
                log("ESP32", "Yêu cầu nạp lại nhạc");
            }
            "ACK" => self.cover_ack(&arg),
            "AODACK" => self.aod_ack(&arg),
            "OTA" => self.ota_msg(&arg),
            "FWV" => {
                self.esp_fw = arg.trim().to_string();
                log("ESP32", &format!("Firmware {}", self.esp_fw));
            }
            "AODS" => {
                let p: Vec<&str> = arg.split(':').collect();
                if p.len() >= 5 {
                    if let Ok(kb) = p[4].parse() {
                        self.aod_pool_kb = kb;
                    }
                }
            }
            _ => {
                let b = name.as_bytes();
                if name.starts_with("ROT") && b.len() == 4 && b[3].is_ascii_digit() {
                    let l = (b[3] - b'0') & 1 == 1;
                    if l != self.land {
                        self.land = l;
                        self.cover_key.clear(); // xoay man: gui lai anh bia dung kich thuoc
                    }
                }
            }
        }
    }

    fn send_vol(&mut self, v: i32) {
        self.vol = v;
        if v >= 0 {
            self.link.cfg(&format!("V{v}"));
        }
    }

    // ------------------------------------------------------------ thong so
    fn stats_tick(&mut self) {
        self.cpu = self.env.cpu();
        self.ram = self.env.ram();
        let (b, ch) = self.env.battery();
        self.bat = b;
        self.chg = ch;
        if self.vol < 0 {
            self.vol = self.env.vol_get();
        }
        if !self.link.connected() {
            return;
        }
        let cpu5 = ((self.cpu as f64 / 5.0).round() as i32) * 5; // lam tron 5% => ESP32 it phai ve lai
        let s = proto::stats(cpu5, self.ram, self.bat, self.chg);
        let now = self.t();
        if s != self.stats_sent || now - self.stats_sent_at > 30_000 {
            self.stats_sent_at = now;
            self.link.cfg(&s);
            self.stats_sent = s;
        }
    }

    // ------------------------------------------------------------ nhac
    /// Anh bia cua bai `key` (cho giao dien).
    pub fn cover(&self, key: &str) -> Option<Vec<u8>> {
        self.thumb(key)
    }

    fn thumb(&self, key: &str) -> Option<Vec<u8>> {
        match self.source {
            Some(_) => {
                if key == self.pl_thumb_key {
                    self.pl_thumb.clone()
                } else {
                    None
                }
            }
            None => self.env.media_thumb(key),
        }
    }

    fn media_tick(&mut self) {
        let now = self.t();
        let g = self.env.media_poll();
        // trinh phat dang phat duoc uu tien; trinh phat dang tam dung chi dung khi
        // khong co gi khac dang phat (ke ca nhac Windows)
        let mut pick = None;
        let mut paused = None;
        for (i, p) in self.players.iter().enumerate() {
            if let Some(n) = p.now(now) {
                if n.title.is_empty() {
                    continue;
                }
                if n.playing {
                    pick = Some((i, n));
                    break;
                }
                if paused.is_none() && !g.playing {
                    paused = Some((i, n));
                }
            }
        }
        let pick = pick.or(paused);
        let n = match pick {
            Some((i, n)) => {
                self.source = Some(i);
                if n.key() != self.pl_thumb_key && !self.pl_thumb_busy {
                    self.pl_thumb_busy = true;
                    let (key, url, env, tx) = (
                        n.key(),
                        n.cover_url.clone(),
                        self.env.clone(),
                        self.done_tx.clone(),
                    );
                    self.env.spawn(Box::new(move || {
                        let b = if url.is_empty() {
                            None
                        } else {
                            env.fetch_bytes(&url)
                        };
                        let _ = tx.send(Done::Thumb(key, b));
                    }));
                }
                n
            }
            None => {
                self.source = None;
                g
            }
        };
        if n.key() != self.track_key {
            self.track_key = n.key();
            self.track_at = now;
        }
        self.now = n;
        if !self.link.connected() {
            return;
        }
        let n = &self.now;
        let line = proto::media_line(
            &n.title,
            &n.artist,
            &n.next_title,
            &n.next_artist,
            n.playing,
        );
        if line != self.last_media {
            self.link
                .send1(proto::MEDIA, line.as_bytes().to_vec(), Q::Hi);
            self.last_media = line;
        }
    }

    // ------------------------------------------------------------ anh bia
    fn cover_tick(&mut self) {
        let n = self.now.clone();
        let now = self.t();
        let mtu = self.link.mtu();
        if n.key() != self.cover_key {
            self.cover_key = n.key();
            self.cover_done = false;
            self.cover_jpg = None;
            self.cover_tries = 0;
            self.cover_wait = false;
            self.cover_frame = self.cover_frame.wrapping_add(1);
            self.link.clear(Q::Bulk);
            self.link.send(
                proto::COVER,
                proto::image_frames(self.cover_frame, None, mtu),
                Q::Bulk,
            ); // xoa anh bai cu
            self.cover_status = if n.title.is_empty() {
                "Chưa có bài đang phát".into()
            } else {
                "Đang lấy ảnh bìa…".into()
            };
            return;
        }
        if self.cover_done || n.title.is_empty() {
            return;
        }
        if self.cover_wait {
            if now - self.cover_sent_at < 6000 {
                return;
            }
            self.cover_wait = false;
            if self.cover_tries >= 3 {
                self.cover_done = true;
                self.cover_status = "ESP32 không xác nhận ảnh bìa".into();
                return;
            }
        }
        if self.cover_jpg.is_none() {
            if now - self.track_at < 800 {
                return; // cho trinh phat nap anh
            }
            let Some(th) = self.thumb(&n.key()) else {
                if now - self.track_at > 8000 {
                    self.cover_done = true;
                    self.cover_status = "Trình phát không có ảnh bìa".into();
                }
                return;
            };
            let size = if self.land { 288 } else { 320 };
            match crate::image::fill(&th, size, size, 60_000) {
                Ok(j) => self.cover_jpg = Some(j),
                Err(e) => {
                    self.cover_done = true;
                    self.cover_status = format!("Ảnh bìa lỗi: {e}");
                    return;
                }
            }
        }
        let jpg = self.cover_jpg.as_ref().unwrap();
        self.cover_tries += 1;
        self.cover_frame = self.cover_frame.wrapping_add(1);
        self.link.send(
            proto::COVER,
            proto::image_frames(self.cover_frame, Some(jpg), mtu),
            Q::Bulk,
        );
        self.cover_wait = true;
        self.cover_sent_at = now;
        self.cover_status = format!("Đang gửi ảnh bìa ({} KB)", jpg.len() / 1024);
    }

    fn cover_ack(&mut self, arg: &str) {
        let p: Vec<&str> = arg.split(':').collect(); // C:<frame>:<1|0>
        if p.len() < 3 || p[0] != "C" || !self.cover_wait {
            return;
        }
        let Ok(f) = p[1].parse::<i64>() else { return };
        if f as u8 != self.cover_frame {
            return;
        }
        self.cover_wait = false;
        if p[2] == "1" {
            self.cover_done = true;
            self.cover_status = "Đã gửi ảnh bìa".into();
        }
    }

    // ------------------------------------------------------------ loi bai hat
    fn lyr_tick(&mut self) {
        let n = self.now.clone();
        let now = self.t();
        let lyrics_on = self.settings.lock().unwrap().lyrics;
        if !lyrics_on || n.title.is_empty() {
            if self.lyr_sent_key != "off" {
                self.lyr_sent_key = "off".into();
                self.lyr_key.clear();
                self.lyr_lines = None;
                self.link
                    .send1(proto::LYR, proto::lyr_clear(self.lyr_id), Q::Lyr);
                self.lyr_status = if lyrics_on {
                    String::new()
                } else {
                    "Đã tắt lời bài hát".into()
                };
            }
            return;
        }
        if n.key() != self.lyr_key && !self.lyr_busy && now - self.track_at > 600 {
            self.lyr_key = n.key();
            self.lyr_busy = true;
            self.lyr_lines = None;
            self.lyr_id = self.lyr_id.wrapping_add(1);
            self.link.clear(Q::Lyr);
            self.link
                .send1(proto::LYR, proto::lyr_clear(self.lyr_id), Q::Lyr);
            self.lyr_sent_key.clear();
            self.lyr_status = "Đang tra lời…".into();
            let (key, ly, http, tx) = (
                n.key(),
                self.lyrics.clone(),
                self.env.http(),
                self.done_tx.clone(),
            );
            self.env.spawn(Box::new(move || {
                let (lines, src) = ly.fetch(http.as_ref(), &n.title, &n.artist, &n.album, n.dur_ms);
                let status = match &lines {
                    None => "Không có lời có thời gian cho bài này".to_string(),
                    Some(l) => format!("{src} · {} dòng", l.len()),
                };
                let _ = tx.send(Done::Lyrics { key, lines, status });
            }));
            return;
        }
        if self.lyr_busy || self.lyr_lines.is_none() || n.key() != self.lyr_key {
            return;
        }
        if self.lyr_sent_key != self.lyr_key {
            let mtu = self.link.mtu();
            self.link.send(
                proto::LYR,
                proto::lyr_all(self.lyr_id, self.lyr_lines.as_ref().unwrap(), mtu),
                Q::Lyr,
            );
            self.lyr_sent_key = self.lyr_key.clone();
            self.lyr_sync_at = NEVER;
            return;
        }
        if self.link.pending(Q::Lyr) > 0 {
            return;
        }
        let pos = n.pos_now(now);
        let est = self.lyr_sync_pos
            + if self.lyr_sync_playing {
                now - self.lyr_sync_at
            } else {
                0
            };
        if self.lyr_sync_at == NEVER
            || n.playing != self.lyr_sync_playing
            || (est - pos).abs() > 350
            || now - self.lyr_sync_at > 4000
        {
            self.lyr_sync_at = now;
            self.lyr_sync_pos = pos;
            self.lyr_sync_playing = n.playing;
            self.link.send1(
                proto::LYR,
                proto::lyr_sync(self.lyr_id, pos, n.playing),
                Q::Lyr,
            );
        }
    }

    // ------------------------------------------------------------ man cho
    /// Goi khi nguoi dung doi cai dat man cho: gui lai ngay.
    pub fn saver_changed(&mut self) {
        self.aod_sig.clear();
        self.sig_at = NEVER;
    }

    pub fn saver_files(&self) -> Vec<String> {
        let s = self.settings.lock().unwrap();
        match s.saver_mode {
            1 => self.env.wallpaper().into_iter().collect(),
            2 => s
                .saver_images
                .iter()
                .filter(|p| std::path::Path::new(p).is_file())
                .take(20)
                .cloned()
                .collect(),
            _ => Vec::new(),
        }
    }

    fn sig(&self) -> String {
        let (mode, sec) = {
            let s = self.settings.lock().unwrap();
            (s.saver_mode, s.saver_sec)
        };
        let mut sb = format!("{mode}|{sec}");
        for p in self.saver_files() {
            sb.push('|');
            sb.push_str(&p);
            if let Ok(m) = std::fs::metadata(&p).and_then(|m| m.modified()) {
                if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                    sb.push_str(&format!("@{}", d.as_nanos()));
                }
            }
        }
        sb
    }

    fn saver_tick(&mut self) {
        if self.aod_queue.is_some() {
            self.aod_pump();
            return;
        }
        let now = self.t();
        let wait = if self.aod_sig.is_empty() { 0 } else { 15_000 };
        if self.aod_building || now - self.sig_at < wait {
            return;
        }
        self.sig_at = now;
        let sig = self.sig();
        if sig == self.aod_sig {
            return;
        }
        self.aod_building = true;
        let (mode, sec) = {
            let s = self.settings.lock().unwrap();
            (s.saver_mode, s.saver_sec)
        };
        let files = self.saver_files();
        let pool_kb = self.aod_pool_kb;
        let tx = self.done_tx.clone();
        self.env.spawn(Box::new(move || {
            let mut q = Vec::new();
            let budget = (if pool_kb > 0 { pool_kb as i64 } else { 2048 }) * 1024 - 64 * 1024;
            let (mut used, mut item, mut skipped) = (0usize, 0u8, 0usize);
            for f in &files {
                let both = crate::image::fill_file(f, 480, 320, 70_000)
                    .and_then(|l| crate::image::fill_file(f, 320, 480, 70_000).map(|p| (l, p)));
                let Ok((l, p)) = both else {
                    skipped += 1;
                    continue;
                };
                if (used + l.len() + p.len()) as i64 > budget || q.len() + 2 > 64 {
                    skipped += 1;
                    continue;
                }
                used += l.len() + p.len();
                q.push((item, 0u8, l));
                q.push((item, 1u8, p));
                item += 1;
            }
            let _ = tx.send(Done::Aod(AodBuilt {
                sig,
                mode,
                sec,
                q,
                used,
                skipped,
                err: None,
            }));
        }));
    }

    fn aod_built(&mut self, b: AodBuilt) {
        self.aod_building = false;
        if let Some(e) = b.err {
            self.saver_status = format!("Lỗi chuẩn bị ảnh: {e}");
            self.aod_sig = b.sig;
            return;
        }
        let empty = b.q.is_empty();
        self.link
            .cfg(if b.mode == 0 || empty { "DK0" } else { "DK1" });
        self.link.cfg(&format!("AS{}", b.sec.clamp(5, 3600)));
        self.link.send1(proto::AOD, proto::aod_clear(), Q::Bulk);
        self.aod_want = b.sig.clone();
        if b.mode == 0 {
            self.aod_sig = b.sig;
            self.saver_status = "Màn chờ: đồng hồ".into();
        } else if empty {
            self.aod_sig = b.sig;
            self.saver_status = if b.mode == 1 {
                "Không đọc được ảnh nền Windows, dùng đồng hồ".into()
            } else {
                "Chưa chọn ảnh, dùng đồng hồ".into()
            };
        } else {
            self.aod_idx = 0;
            self.aod_tries = 0;
            self.aod_wait = false;
            self.saver_status = format!(
                "Đang gửi ảnh màn chờ 0/{} ({} KB){}",
                b.q.len(),
                b.used / 1024,
                if b.skipped > 0 {
                    format!(", bỏ qua {} ảnh", b.skipped)
                } else {
                    String::new()
                }
            );
            self.aod_queue = Some(b.q);
        }
    }

    fn aod_pump(&mut self) {
        let now = self.t();
        let Some(len) = self.aod_queue.as_ref().map(|q| q.len()) else {
            return;
        };
        if self.aod_wait {
            if now - self.aod_sent_at < 8000 {
                return;
            }
            self.aod_wait = false;
            if self.aod_tries >= 3 {
                self.aod_idx += 1;
                self.aod_tries = 0;
            }
        }
        if self.aod_idx >= len {
            self.aod_queue = None;
            self.aod_sig = self.aod_want.clone();
            self.saver_status = format!("Đã gửi {} ảnh màn chờ lên ESP32", len / 2);
            return;
        }
        if self.link.pending(Q::Bulk) > 0 {
            return;
        }
        if self.aod_tries == 0 {
            self.aod_seq = self.aod_seq.wrapping_add(1); // gui lai giu nguyen seq: ESP32 nhan ra ban trung
        }
        self.aod_tries += 1;
        let mtu = self.link.mtu();
        let (item, orient, ref jpg) = self.aod_queue.as_ref().unwrap()[self.aod_idx];
        let fr = proto::aod_frames(self.aod_seq, item, orient, 1000, jpg, mtu);
        self.link.send(proto::AOD, fr, Q::Bulk);
        self.aod_wait = true;
        self.aod_sent_at = now;
    }

    fn aod_ack(&mut self, arg: &str) {
        let p: Vec<&str> = arg.split(':').collect(); // <seq>:<1|0>
        let Some(len) = self.aod_queue.as_ref().map(|q| q.len()) else {
            return;
        };
        if p.len() < 2 {
            return;
        }
        let Ok(s) = p[0].parse::<i64>() else { return };
        if s as u8 != self.aod_seq {
            return;
        }
        self.aod_wait = false;
        if p[1] == "1" {
            self.aod_idx += 1;
            self.aod_tries = 0;
            self.saver_status = format!("Đang gửi ảnh màn chờ {}/{}", self.aod_idx, len);
        }
    }

    // ------------------------------------------------------------ cap nhat firmware ESP32 qua BLE
    fn ota_reset(&mut self) {
        if self.ota_busy {
            self.ota_busy = false;
            self.ota_bin = None;
            self.ota_status = "Mất kết nối khi đang gửi firmware. ESP32 vẫn chạy bản cũ.".into();
        }
    }

    pub fn start_fw_ota(&mut self, bin: Vec<u8>) {
        if self.ota_busy {
            return;
        }
        if !self.link.connected() {
            self.ota_status = "ESP32 chưa kết nối".into();
            return;
        }
        if !self.link.has(proto::OTA) {
            self.ota_status = "Firmware trên ESP32 chưa hỗ trợ cập nhật qua Bluetooth".into();
            return;
        }
        self.ota_sent = 0;
        self.ota_acked = 0;
        self.ota_ack_at = self.t();
        self.ota_busy = true;
        self.ota_status = "Đang chờ ESP32 sẵn sàng…".into();
        self.link.clear(Q::Ota);
        self.link.send1(
            proto::OTA,
            proto::ota_begin(bin.len(), &proto::md5_hex(&bin)),
            Q::Ota,
        );
        log(
            "CẬP NHẬT",
            &format!("Gửi firmware {} KB sang ESP32", bin.len() / 1024),
        );
        self.ota_bin = Some(Arc::new(bin));
    }

    fn ota_fill(&mut self) {
        let Some(b) = self.ota_bin.clone() else {
            return;
        };
        let mtu = self.link.mtu();
        let mut list = Vec::new();
        while self.ota_sent < b.len()
            && self.ota_sent - self.ota_acked.min(self.ota_sent) < 16 * 1024
        {
            let p = proto::ota_data(&b, self.ota_sent, mtu);
            self.ota_sent += p.len() - 5;
            list.push(p);
        }
        if !list.is_empty() {
            self.link.send(proto::OTA, list, Q::Ota);
        }
    }

    fn ota_stop(&mut self, msg: &str) {
        self.ota_busy = false;
        self.ota_bin = None;
        self.link.clear(Q::Ota);
        self.ota_status = msg.to_string();
        log("CẬP NHẬT", msg);
    }

    fn ota_msg(&mut self, m: &str) {
        if !self.ota_busy {
            return;
        }
        let len = self.ota_bin.as_ref().map_or(0, |b| b.len());
        if m == "R" {
            self.ota_ack_at = self.t();
            self.ota_status = "Đang gửi firmware: 0%".into();
            self.ota_fill();
        } else if let Some(a) = m.strip_prefix("A:") {
            if let Ok(a) = a.parse::<usize>() {
                self.ota_acked = a;
            }
            self.ota_ack_at = self.t();
            if len > 0 {
                self.ota_status = format!(
                    "Đang gửi firmware: {}%",
                    self.ota_acked as u64 * 100 / len as u64
                );
            }
            self.ota_fill();
        } else if m == "OK" {
            self.ota_stop("Đã cập nhật ESP32, đang khởi động lại…");
        } else if let Some(e) = m.strip_prefix("E:") {
            self.ota_stop(&format!("ESP32 báo lỗi: {e}. ESP32 vẫn chạy bản cũ."));
        }
    }

    fn ota_watch(&mut self) {
        if !self.ota_busy {
            return;
        }
        let now = self.t();
        if now - self.ota_ack_at > 40_000 {
            // Ban C# xep goi huy roi OtaStop xoa hang doi ngay sau => goi huy co the khong di. O day huy sau khi xoa.
            self.ota_stop("ESP32 không phản hồi, đã hủy cập nhật. ESP32 vẫn chạy bản cũ.");
            self.link.send1(proto::OTA, proto::ota_abort(), Q::Ota);
        } else if now - self.ota_ack_at > 3000 && self.ota_sent > self.ota_acked {
            self.link.clear(Q::Ota);
            self.ota_sent = self.ota_acked;
            self.ota_ack_at = now;
            self.ota_fill();
        }
    }
}
