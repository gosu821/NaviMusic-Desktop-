//! Kiem thu bo nao (Desk) voi ESP32 gia, Windows gia va trinh phat gia: khong can laptop hay ESP32 that.

use navimusic_core::desk::{Desk, Env, MediaCmd, NowPlaying, Player};
use navimusic_core::link::Link;
use navimusic_core::lyrics::Http;
use navimusic_core::proto::{self, Uuid};
use navimusic_core::settings::Settings;
use navimusic_core::{image, ytm};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ------------------------------------------------------------ Windows gia
#[derive(Default)]
struct FakeEnv {
    t: AtomicI64,
    media: Mutex<NowPlaying>,
    thumb: Mutex<Option<Vec<u8>>>,
    cmds: Mutex<Vec<MediaCmd>>,
    vol: AtomicI32,
    wallpaper: Mutex<Option<String>>,
    http: Arc<FakeHttp>,
}
impl Env for FakeEnv {
    fn now_ms(&self) -> i64 {
        self.t.load(Ordering::SeqCst)
    }
    fn local_clock(&self) -> (i64, i32) {
        (1797433200, 420)
    }
    fn media_poll(&self) -> NowPlaying {
        let mut n = self.media.lock().unwrap().clone();
        n.pos_at = self.now_ms();
        n
    }
    fn media_thumb(&self, key: &str) -> Option<Vec<u8>> {
        if key == self.media.lock().unwrap().key() {
            self.thumb.lock().unwrap().clone()
        } else {
            None
        }
    }
    fn media_cmd(&self, c: MediaCmd) {
        self.cmds.lock().unwrap().push(c)
    }
    fn vol_get(&self) -> i32 {
        self.vol.load(Ordering::SeqCst)
    }
    fn vol_step(&self, steps: i32) -> i32 {
        let v = (self.vol.load(Ordering::SeqCst) + steps * 4).clamp(0, 100);
        self.vol.store(v, Ordering::SeqCst);
        v
    }
    fn cpu(&self) -> i32 {
        37
    }
    fn ram(&self) -> i32 {
        88
    }
    fn battery(&self) -> (i32, bool) {
        (64, true)
    }
    fn wallpaper(&self) -> Option<String> {
        self.wallpaper.lock().unwrap().clone()
    }
    fn http(&self) -> Arc<dyn Http> {
        self.http.clone()
    }
    fn fetch_bytes(&self, url: &str) -> Option<Vec<u8>> {
        (url == "https://img/cover.png").then(|| png(600, 400))
    }
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        job() // chay ngay: ket qua toi vao vong tick sau
    }
}

#[derive(Default)]
struct FakeHttp {
    pages: Mutex<HashMap<String, String>>,
    asked: Mutex<Vec<String>>,
}
impl Http for FakeHttp {
    fn get(&self, url: &str, _h: &[(&str, &str)]) -> Result<Option<String>, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let p = self.pages.lock().unwrap();
        Ok(p.iter()
            .find(|(k, _)| url.starts_with(k.as_str()))
            .map(|(_, v)| v.clone()))
    }
}

// ------------------------------------------------------------ trinh phat gia (vd ytm-rs co hang cho)
#[derive(Default)]
struct FakePlayer {
    now: Mutex<Option<NowPlaying>>,
    cmds: Mutex<Vec<MediaCmd>>,
}
impl Player for FakePlayer {
    fn name(&self) -> String {
        "ytm-rs".into()
    }
    fn now(&self, now_ms: i64) -> Option<NowPlaying> {
        self.now.lock().unwrap().clone().map(|mut n| {
            n.pos_at = now_ms;
            n
        })
    }
    fn cmd(&self, c: MediaCmd) {
        self.cmds.lock().unwrap().push(c)
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = ::image::RgbImage::from_fn(w, h, |x, y| {
        ::image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, ::image::ImageFormat::Png).unwrap();
    out.into_inner()
}

// ------------------------------------------------------------ ESP32 gia: doc goi, ghep anh / loi
#[derive(Default)]
struct Esp {
    cfg: Vec<String>,
    media: Vec<String>,
    cover: HashMap<u8, (u32, Vec<u8>)>,
    cover_done: Vec<(u8, Vec<u8>)>,
    cover_clears: usize,
    aod: HashMap<u8, (u8, u8, u32, Vec<u8>)>,
    aod_done: Vec<(u8, u8, u8, Vec<u8>)>,
    aod_clears: usize,
    lyr_lines: HashMap<u16, Vec<u8>>,
    lyr_count: u16,
    lyr_syncs: Vec<(u32, bool)>,
    ota: Vec<u8>,
    ota_begin: Option<(u32, String)>,
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Esp {
    fn drain(&mut self, link: &Link) {
        while let Some((u, d)) = link.pop(Duration::ZERO) {
            self.packet(u, &d);
        }
    }
    fn packet(&mut self, u: Uuid, d: &[u8]) {
        let s = || String::from_utf8(d.to_vec()).unwrap();
        if u == proto::CFG {
            self.cfg.push(s());
        } else if u == proto::MEDIA {
            self.media.push(s());
        } else if u == proto::COVER {
            match d[0] {
                1 => {
                    let total = u32le(d, 2);
                    if total == 0 {
                        self.cover_clears += 1;
                    } else {
                        self.cover.insert(d[1], (total, Vec::new()));
                    }
                }
                2 => {
                    let e = self.cover.get_mut(&d[1]).expect("chunk without header");
                    assert_eq!(u32le(d, 2) as usize, e.1.len());
                    e.1.extend_from_slice(&d[6..]);
                    if e.1.len() == e.0 as usize {
                        let (_, b) = self.cover.remove(&d[1]).unwrap();
                        self.cover_done.push((d[1], b));
                    }
                }
                _ => panic!("cover?"),
            }
        } else if u == proto::AOD {
            match d[0] {
                0x22 => self.aod_clears += 1,
                0x20 => {
                    self.aod.insert(d[1], (d[2], d[3], u32le(d, 6), Vec::new()));
                }
                0x21 => {
                    let e = self.aod.get_mut(&d[1]).unwrap();
                    e.3.extend_from_slice(&d[6..]);
                    if e.3.len() == e.2 as usize {
                        let (it, or, _, b) = self.aod.remove(&d[1]).unwrap();
                        self.aod_done.push((d[1], it, or, b));
                    }
                }
                _ => panic!("aod?"),
            }
        } else if u == proto::LYR {
            match d[0] {
                0x40 => {
                    self.lyr_lines.clear();
                    self.lyr_count = 0;
                }
                0x41 => self.lyr_count = u16::from_le_bytes([d[2], d[3]]),
                0x42 => self
                    .lyr_lines
                    .entry(u16::from_le_bytes([d[2], d[3]]))
                    .or_default()
                    .extend_from_slice(&d[6..]),
                0x43 => self.lyr_syncs.push((u32le(d, 2), d[6] == 1)),
                _ => panic!("lyr?"),
            }
        } else if u == proto::OTA {
            match d[0] {
                1 => {
                    self.ota_begin =
                        Some((u32le(d, 1), String::from_utf8(d[5..37].to_vec()).unwrap()))
                }
                2 => {
                    let off = u32le(d, 1) as usize;
                    self.ota.truncate(off); // gui lai tu cho da xac nhan
                    self.ota.extend_from_slice(&d[5..]);
                }
                4 => self.ota_begin = None,
                _ => panic!("ota?"),
            }
        }
    }
    fn line(&self, i: u16) -> (u32, String) {
        let b = &self.lyr_lines[&i];
        (u32le(b, 0), String::from_utf8(b[4..].to_vec()).unwrap())
    }
}

struct Rig {
    env: Arc<FakeEnv>,
    link: Arc<Link>,
    desk: Desk,
    esp: Esp,
    player: Arc<FakePlayer>,
    settings: Arc<Mutex<Settings>>,
}

const ALL: [Uuid; 8] = [
    proto::SVC,
    proto::MEDIA,
    proto::CTRL,
    proto::COVER,
    proto::CFG,
    proto::AOD,
    proto::LYR,
    proto::OTA,
];

fn rig(saver_mode: i32) -> Rig {
    let env = Arc::new(FakeEnv::default());
    env.vol.store(50, Ordering::SeqCst);
    let link = Arc::new(Link::default());
    let settings = Arc::new(Mutex::new(Settings {
        saver_mode,
        ..Default::default()
    }));
    let player = Arc::new(FakePlayer::default());
    let desk = Desk::new(
        env.clone(),
        link.clone(),
        settings.clone(),
        vec![player.clone()],
    );
    Rig {
        env,
        link,
        desk,
        esp: Esp::default(),
        player,
        settings,
    }
}

impl Rig {
    /// Chay `ms` mili giay (vong 200 ms), ESP32 gia doc goi sau moi vong.
    fn run(&mut self, ms: i64) {
        let end = self.env.now_ms() + ms;
        while self.env.now_ms() < end {
            self.env.t.fetch_add(200, Ordering::SeqCst);
            self.desk.tick();
            self.esp.drain(&self.link);
        }
    }
    fn connect(&mut self, mtu: usize) {
        self.link.on_connected(ALL, mtu, "NaviMusic");
    }
    fn esp_says(&self, c: &str) {
        self.link.push_cmd(c);
    }
    fn song(&self, t: &str, a: &str, playing: bool) {
        *self.env.media.lock().unwrap() = NowPlaying {
            title: t.into(),
            artist: a.into(),
            playing,
            dur_ms: 200_000,
            app: "Spotify".into(),
            ..Default::default()
        };
    }
}

#[test]
fn connect_sends_desktop_mode_clock_stats_and_media() {
    let mut r = rig(0);
    r.song("Sơn Tùng", "M-TP", true);
    r.connect(247);
    r.run(4000);
    let c = &r.esp.cfg;
    assert_eq!(&c[0..3], &["PC1", "FV", "AC1797433200|420"], "{c:?}");
    assert!(
        c.contains(&"DS35|88|64|1".to_string()),
        "cpu 37 lam tron 35: {c:?}"
    );
    assert_eq!(r.esp.media.last().unwrap(), "Son Tung|M-TP|-|-|1");
    assert!(
        c.contains(&"DK0".into()) && c.contains(&"AS60".into()),
        "man cho dong ho: {c:?}"
    );
    r.esp_says("FWV:8.39");
    r.run(400);
    assert_eq!(r.desk.esp_ver(), "8.39");
    r.desk.quit();
    r.esp.drain(&r.link);
    assert_eq!(r.esp.cfg.last().unwrap(), "PC0");
}

#[test]
fn esp_ver_falls_back_to_836_when_ota_exists_without_fwv() {
    let mut r = rig(0);
    r.connect(247);
    r.run(400);
    assert_eq!(r.desk.esp_ver(), "8.36");
}

#[test]
fn cover_is_cropped_baseline_jpeg_and_acked() {
    let mut r = rig(0);
    r.song("Paris in the Rain", "Lauv", true);
    *r.env.thumb.lock().unwrap() = Some(png(640, 480));
    r.connect(247);
    r.run(2000);
    assert!(r.esp.cover_clears >= 1, "xoa anh cu truoc");
    let (frame, jpg) = r.esp.cover_done.last().cloned().expect("anh bia");
    assert!(image::is_baseline_jpeg(&jpg), "JPEGDEC can JPEG baseline");
    let d = image::decode(&jpg).unwrap();
    assert_eq!((d.width(), d.height()), (320, 320));
    assert!(jpg.len() <= 60_000);
    r.esp_says(&format!("ACK:C:{frame}:1"));
    r.run(400);
    assert_eq!(r.desk.cover_status, "Đã gửi ảnh bìa");
    // xoay ngang: gui lai anh 288
    r.esp_says("ROT1");
    r.run(2000);
    let (_, j2) = r.esp.cover_done.last().cloned().unwrap();
    assert_eq!(image::decode(&j2).unwrap().width(), 288);
}

#[test]
fn cover_retries_3_times_then_gives_up() {
    let mut r = rig(0);
    r.song("A", "B", true);
    *r.env.thumb.lock().unwrap() = Some(png(100, 100));
    r.connect(247);
    r.run(30_000);
    assert_eq!(r.esp.cover_done.len(), 3);
    assert_eq!(r.desk.cover_status, "ESP32 không xác nhận ảnh bìa");
}

#[test]
fn no_thumbnail_gives_up_after_8s() {
    let mut r = rig(0);
    r.song("A", "B", true);
    r.connect(247);
    r.run(9000);
    assert_eq!(r.desk.cover_status, "Trình phát không có ảnh bìa");
}

#[test]
fn esp_buttons_and_volume() {
    let mut r = rig(0);
    r.song("A", "B", true);
    r.connect(247);
    r.run(600);
    for c in ["PLAY_PAUSE", "NEXT", "PREV", "VOL_UP", "VOLS:-2", "VOLS:+9"] {
        r.esp_says(c);
    }
    r.run(400);
    assert_eq!(
        *r.env.cmds.lock().unwrap(),
        vec![MediaCmd::PlayPause, MediaCmd::Next, MediaCmd::Prev]
    );
    let v: Vec<&String> = r.esp.cfg.iter().filter(|c| c.starts_with('V')).collect();
    assert_eq!(v, ["V54", "V46", "V66"], "buoc 4%, VOLS kep -5..5");
}

#[test]
fn player_with_queue_wins_and_sends_next_track() {
    let mut r = rig(0);
    r.song("Windows song", "X", false);
    *r.player.now.lock().unwrap() = Some(NowPlaying {
        title: "Paris in the Rain".into(),
        artist: "Lauv".into(),
        next_title: "I Like Me Better".into(),
        next_artist: "Lauv".into(),
        playing: true,
        dur_ms: 216_000,
        cover_url: "https://img/cover.png".into(),
        ..Default::default()
    });
    r.connect(247);
    r.run(2400);
    assert_eq!(
        r.esp.media.last().unwrap(),
        "Paris in the Rain|Lauv|I Like Me Better|Lauv|1"
    );
    assert_eq!(r.desk.view().source, "ytm-rs");
    assert!(
        !r.esp.cover_done.is_empty(),
        "anh bia tai tu link cua trinh phat"
    );
    r.esp_says("NEXT");
    r.run(400);
    assert_eq!(*r.player.cmds.lock().unwrap(), vec![MediaCmd::Next]);
    assert!(r.env.cmds.lock().unwrap().is_empty());
    // trinh phat dung + Windows dang phat => quay ve Windows (giong ban C#)
    r.player.now.lock().unwrap().as_mut().unwrap().playing = false;
    r.song("Windows song", "X", true);
    r.run(1000);
    assert_eq!(r.esp.media.last().unwrap(), "Windows song|X|-|-|1");
}

#[test]
fn ytm_snapshot_maps_to_now_playing_next() {
    let s = ytm::parse_snapshot("{\"title\":\"A\",\"artist\":\"B\",\"playing\":true,\"position\":3,\"duration\":10,\"up_next\":[{\"index\":1,\"id\":\"x\",\"title\":\"N\",\"artist\":\"M\",\"duration\":5}]}").unwrap();
    assert_eq!(s.next().unwrap().title, "N");
}

#[test]
fn lyrics_from_lrclib_are_sent_and_synced() {
    let mut r = rig(0);
    let lrc: String = (0..20)
        .map(|i| {
            format!(
                "[{:02}:{:02}.00]Dòng {}\n",
                (10 + i * 9) / 60,
                (10 + i * 9) % 60,
                i
            )
        })
        .collect();
    let body = serde_json::json!({"syncedLyrics": lrc, "duration": 200.0, "instrumental": false})
        .to_string();
    r.env
        .http
        .pages
        .lock()
        .unwrap()
        .insert("https://lrclib.net/api/get?".into(), body);
    r.song("Bài Test", "Ca Sĩ", true);
    r.connect(185);
    r.run(3000);
    assert_eq!(r.esp.lyr_count, 20);
    assert_eq!(r.esp.line(3), (37_000, "Dòng 3".to_string()));
    assert!(
        r.desk.lyr_status.starts_with("LRCLIB · khớp"),
        "{}",
        r.desk.lyr_status
    );
    assert!(!r.esp.lyr_syncs.is_empty());
    let asked = r.env.http.asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .any(|u| u.starts_with("https://apic-desktop.musixmatch.com/ws/1.1/token.get")),
        "Musixmatch truoc"
    );
    assert!(
        asked
            .iter()
            .any(|u| u.contains("track_name=B%C3%A0i%20Test"))
    );
    // tat loi bai hat trong cai dat => xoa tren ESP32
    r.settings.lock().unwrap().lyrics = false;
    r.run(400);
    assert_eq!(r.esp.lyr_count, 0);
    assert_eq!(r.desk.lyr_status, "Đã tắt lời bài hát");
}

#[test]
fn no_lyrics_found() {
    let mut r = rig(0);
    r.song("Khong Co", "Ai", true);
    r.connect(247);
    r.run(2000);
    assert_eq!(r.desk.lyr_status, "Không có lời có thời gian cho bài này");
}

#[test]
fn saver_images_sent_both_orientations_with_acks() {
    let dir = std::env::temp_dir().join(format!("navi-aod-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.png");
    std::fs::write(&f, png(1920, 1080)).unwrap();
    let mut r = rig(2);
    r.settings.lock().unwrap().saver_images =
        vec![f.to_string_lossy().into(), "/khong/co.png".into()];
    r.connect(247);
    r.run(1000);
    assert!(r.esp.cfg.contains(&"DK1".into()), "{:?}", r.esp.cfg);
    assert_eq!(r.esp.aod_clears, 1);
    for i in 0..2 {
        let (seq, item, orient, jpg) = r.esp.aod_done.last().cloned().expect("anh man cho");
        assert_eq!((item, orient), (0, i));
        assert!(image::is_baseline_jpeg(&jpg) && jpg.len() <= 70_000);
        let d = image::decode(&jpg).unwrap();
        assert_eq!(
            (d.width(), d.height()),
            if i == 0 { (480, 320) } else { (320, 480) }
        );
        r.esp_says(&format!("AODACK:{seq}:1"));
        r.run(600);
    }
    r.run(400);
    assert_eq!(r.desk.saver_status, "Đã gửi 1 ảnh màn chờ lên ESP32");
    // khong doi gi => khong gui lai
    let n = r.esp.aod_done.len();
    r.run(20_000);
    assert_eq!(r.esp.aod_done.len(), n);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn saver_wallpaper_missing_falls_back_to_clock() {
    let mut r = rig(1);
    r.connect(247);
    r.run(600);
    assert!(r.esp.cfg.contains(&"DK0".into()));
    assert_eq!(
        r.desk.saver_status,
        "Không đọc được ảnh nền Windows, dùng đồng hồ"
    );
}

#[test]
fn firmware_ota_window_acks_and_finish() {
    let mut r = rig(0);
    r.connect(247);
    r.run(400);
    let bin: Vec<u8> = (0..50_000u32).map(|i| (i * 31 % 251) as u8).collect();
    r.desk.start_fw_ota(bin.clone());
    r.run(200);
    let (size, md5) = r.esp.ota_begin.clone().unwrap();
    assert_eq!(size, 50_000);
    assert_eq!(md5, proto::md5_hex(&bin));
    r.esp_says("OTA:R");
    r.run(200);
    assert!(
        r.esp.ota.len() >= 16 * 1024 && r.esp.ota.len() < 17 * 1024,
        "cua so 16 KB: {}",
        r.esp.ota.len()
    );
    // khong xac nhan 3 giay => gui lai tu cho da xac nhan (0)
    r.run(3400);
    assert!(r.esp.ota.len() <= 17 * 1024);
    while r.esp.ota.len() < bin.len() {
        let got = r.esp.ota.len();
        r.esp_says(&format!("OTA:A:{got}"));
        r.run(200);
        assert!(r.esp.ota.len() > got, "phai gui tiep");
    }
    assert_eq!(r.esp.ota, bin);
    r.esp_says("OTA:OK");
    r.run(200);
    assert_eq!(r.desk.ota_status, "Đã cập nhật ESP32, đang khởi động lại…");
    assert!(!r.desk.ota_busy);
}

#[test]
fn firmware_ota_aborts_after_40s_silence() {
    let mut r = rig(0);
    r.connect(247);
    r.run(400);
    r.desk.start_fw_ota(vec![1; 1000]);
    r.run(41_000);
    assert!(r.esp.ota_begin.is_none(), "goi huy [4]");
    assert_eq!(
        r.desk.ota_status,
        "ESP32 không phản hồi, đã hủy cập nhật. ESP32 vẫn chạy bản cũ."
    );
}

#[test]
fn reconnect_resends_everything() {
    let mut r = rig(0);
    r.song("A", "B", true);
    r.connect(247);
    r.run(1000);
    let n = r.esp.media.len();
    r.link.on_disconnected();
    r.run(1000);
    r.connect(247);
    r.run(1000);
    assert_eq!(
        r.esp.media.len(),
        n + 1,
        "gui lai dong nhac sau khi noi lai"
    );
    r.esp_says("SYNC");
    r.run(1000);
    assert_eq!(r.esp.media.len(), n + 2);
}

#[test]
fn settings_keep_csharp_keys() {
    let old = r#"{"Theme":"dark","AutoStart":false,"GhToken":"tok","UpdCheck":true,"UpdNotify":false,"UpdAuto":true,"SaverMode":2,"SaverSec":30,"SaverImages":["C:\\a.jpg"],"Lyrics":false,"LastAddr":123456789}"#;
    let s: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(s.gh_token, "tok");
    assert_eq!(s.saver_images, vec!["C:\\a.jpg"]);
    assert_eq!(s.last_addr, 123456789);
    assert!(!s.lyrics && s.upd_auto && !s.auto_start);
    assert_eq!(s.player, "auto");
    let j = serde_json::to_string(&s).unwrap();
    assert!(j.contains("\"GhToken\":\"tok\"") && j.contains("\"SaverMode\":2"));
}

#[test]
fn playing_player_beats_paused_player_listed_first() {
    let mut r = rig(0);
    let first = Arc::new(FakePlayer::default());
    *first.now.lock().unwrap() = Some(NowPlaying {
        title: "Tam dung".into(),
        artist: "A".into(),
        playing: false,
        ..Default::default()
    });
    *r.player.now.lock().unwrap() = Some(NowPlaying {
        title: "Dang phat".into(),
        artist: "B".into(),
        playing: true,
        ..Default::default()
    });
    r.desk.players.insert(0, first.clone());
    r.connect(247);
    r.run(1200);
    assert_eq!(r.esp.media.last().unwrap(), "Dang phat|B|-|-|1");
    // het bai dang phat => trinh phat tam dung (dung dau danh sach) duoc chon lai
    *r.player.now.lock().unwrap() = None;
    r.run(1000);
    assert_eq!(r.esp.media.last().unwrap(), "Tam dung|A|-|-|0");
}
