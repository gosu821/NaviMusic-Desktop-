//! Trinh phat NaviMusic tich hop (ma rieng, khong dung ma ytm-rs):
//! tim bai tren YouTube Music (InnerTube), lay luong am thanh bang yt-dlp (chuong trinh rieng, giay phep
//! Unlicense, tai ve khi can), phat bang rodio. Hang cho, tu phat tiep theo radio cua bai dau.

use crate::{install, net, sys};
use navimusic_core::desk::{MediaCmd, NowPlaying, Player};
use navimusic_core::log;
use navimusic_core::ytm::{self, Song};
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static UPDATED: AtomicBool = AtomicBool::new(false);
static DL: LazyLock<ureq::Agent> = LazyLock::new(|| net::agent(300, 5));

#[derive(Default)]
struct St {
    queue: Vec<Song>,
    idx: Option<usize>,
    playing: bool,
    loading: bool,
    pos_ms: i64,
    pos_at: i64,
    dur_ms: i64,
    status: String,
    radio_for: String,
    generation: u64,
}

enum Cmd {
    Load(u64, Song),
    Loaded(u64, Result<Vec<u8>, String>),
    Toggle,
    Seek0,
    Vol(f32),
}

pub struct Builtin {
    st: Mutex<St>,
    tx: Mutex<Sender<Cmd>>,
}

impl Builtin {
    pub fn start(vol: i32) -> Arc<Builtin> {
        let (tx, rx) = channel();
        let b = Arc::new(Builtin {
            st: Mutex::new(St {
                status: "Trình phát NaviMusic: chưa phát".into(),
                ..Default::default()
            }),
            tx: Mutex::new(tx),
        });
        let me = b.clone();
        std::thread::Builder::new()
            .name("player".into())
            .spawn(move || me.audio(rx, vol))
            .ok();
        b
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.lock().unwrap().send(c);
    }

    pub fn status(&self) -> String {
        self.st.lock().unwrap().status.clone()
    }
    /// Cac bai sau bai dang phat: (vi tri trong hang cho, bai).
    pub fn up_next(&self, n: usize) -> Vec<(usize, Song)> {
        let s = self.st.lock().unwrap();
        let from = s.idx.map(|i| i + 1).unwrap_or(0);
        s.queue
            .iter()
            .enumerate()
            .skip(from)
            .take(n)
            .map(|(i, x)| (i, x.clone()))
            .collect()
    }

    /// Phat ngay: hang cho moi bat dau bang bai nay, radio cua no noi theo sau.
    pub fn play_now(self: &Arc<Self>, song: Song) {
        {
            let mut s = self.st.lock().unwrap();
            s.queue = vec![song.clone()];
            s.radio_for.clear();
        }
        self.load(0);
        self.fill_radio(song.id);
    }

    /// Them bai vao ngay sau bai dang phat (chua phat gi thi phat luon).
    pub fn add_next(self: &Arc<Self>, song: Song) {
        let idle = {
            let mut s = self.st.lock().unwrap();
            match s.idx {
                Some(i) => {
                    s.queue.insert(i + 1, song.clone());
                    false
                }
                None => true,
            }
        };
        if idle {
            self.play_now(song);
        }
    }

    pub fn jump(self: &Arc<Self>, i: usize) {
        self.load(i);
    }

    pub fn set_volume(&self, pct: i32) {
        self.send(Cmd::Vol(pct.clamp(0, 100) as f32 / 100.0));
    }

    fn next(self: &Arc<Self>) {
        let n = {
            let s = self.st.lock().unwrap();
            s.idx.map(|i| i + 1).filter(|&i| i < s.queue.len())
        };
        match n {
            Some(i) => self.load(i),
            None => {
                let mut s = self.st.lock().unwrap();
                s.playing = false;
                s.status = "Hết hàng chờ".into();
            }
        }
    }

    fn prev(self: &Arc<Self>) {
        let (i, pos) = {
            let s = self.st.lock().unwrap();
            (
                s.idx,
                s.pos_ms
                    + if s.playing {
                        sys::mono_ms() - s.pos_at
                    } else {
                        0
                    },
            )
        };
        match i {
            Some(i) if pos < 3000 && i > 0 => self.load(i - 1),
            Some(_) => self.send(Cmd::Seek0),
            None => {}
        }
    }

    fn load(self: &Arc<Self>, i: usize) {
        let mut s = self.st.lock().unwrap();
        let Some(song) = s.queue.get(i).cloned() else {
            return;
        };
        s.generation += 1;
        s.idx = Some(i);
        s.loading = true;
        s.playing = false;
        s.pos_ms = 0;
        s.pos_at = sys::mono_ms();
        s.dur_ms = song.duration_sec * 1000;
        s.status = format!("Đang tải: {}", song.title);
        let g = s.generation;
        drop(s);
        self.send(Cmd::Load(g, song));
    }

    /// Lay radio cua bai dau, noi vao cuoi hang cho (bo bai trung).
    fn fill_radio(self: &Arc<Self>, id: String) {
        let me = self.clone();
        std::thread::spawn(move || {
            let Ok(list) = net::radio(&id) else { return };
            let mut s = me.st.lock().unwrap();
            if s.queue.first().map(|x| x.id.as_str()) != Some(id.as_str()) || s.radio_for == id {
                return;
            }
            s.radio_for = id;
            for song in list {
                if !song.id.is_empty() && !s.queue.iter().any(|x| x.id == song.id) {
                    s.queue.push(song);
                }
            }
        });
    }

    fn audio(self: Arc<Self>, rx: Receiver<Cmd>, vol: i32) {
        sys::com_init();
        let mut sink: Option<rodio::MixerDeviceSink> = None;
        let mut player: Option<rodio::Player> = None;
        let mut vol = vol.clamp(0, 100) as f32 / 100.0;
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(Cmd::Load(g, song)) => {
                    if let Some(p) = &player {
                        p.clear();
                    }
                    let (me, tx) = (self.clone(), self.tx.lock().unwrap().clone());
                    std::thread::spawn(move || {
                        let r = fetch_audio(&song.id);
                        if let Err(e) = &r {
                            log::add("TRÌNH PHÁT", &format!("{}: {e}", song.title));
                        }
                        let _ = tx.send(Cmd::Loaded(g, r));
                        drop(me);
                    });
                }
                Ok(Cmd::Loaded(g, r)) => {
                    if self.st.lock().unwrap().generation != g {
                        continue;
                    }
                    let res = r.and_then(|bytes| {
                        if sink.is_none() {
                            let mut s = rodio::DeviceSinkBuilder::open_default_sink()
                                .map_err(|e| format!("không mở được loa: {e}"))?;
                            s.log_on_drop(false);
                            sink = Some(s);
                        }
                        let p = player.get_or_insert_with(|| {
                            rodio::Player::connect_new(sink.as_ref().unwrap().mixer())
                        });
                        let dec = rodio::Decoder::try_from(Cursor::new(bytes))
                            .map_err(|e| format!("không giải mã được: {e}"))?;
                        let total = rodio::Source::total_duration(&dec);
                        p.clear();
                        p.set_volume(vol);
                        p.append(dec);
                        p.play();
                        Ok(total)
                    });
                    let mut s = self.st.lock().unwrap();
                    s.loading = false;
                    match res {
                        Ok(total) => {
                            if let Some(t) = total {
                                s.dur_ms = t.as_millis() as i64;
                            }
                            s.playing = true;
                            s.pos_ms = 0;
                            s.pos_at = sys::mono_ms();
                            s.status = format!(
                                "Đang phát: {}",
                                s.idx
                                    .and_then(|i| s.queue.get(i))
                                    .map(|x| x.title.as_str())
                                    .unwrap_or("")
                            );
                        }
                        Err(e) => {
                            s.playing = false;
                            s.status = format!("Lỗi phát: {e}");
                        }
                    }
                }
                Ok(Cmd::Toggle) => {
                    if let Some(p) = &player {
                        let mut s = self.st.lock().unwrap();
                        if s.loading {
                            continue;
                        }
                        if p.is_paused() {
                            p.play();
                            s.playing = true;
                        } else {
                            p.pause();
                            s.playing = false;
                        }
                    }
                }
                Ok(Cmd::Seek0) => {
                    if let Some(p) = &player {
                        let _ = p.try_seek(Duration::ZERO);
                    }
                }
                Ok(Cmd::Vol(v)) => {
                    vol = v;
                    if let Some(p) = &player {
                        p.set_volume(v);
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            // vi tri + tu chuyen bai khi het
            if let Some(p) = &player {
                let ended = {
                    let mut s = self.st.lock().unwrap();
                    if !s.loading && s.idx.is_some() {
                        s.pos_ms = p.get_pos().as_millis() as i64;
                        s.pos_at = sys::mono_ms();
                    }
                    s.playing && !s.loading && p.empty()
                };
                if ended {
                    self.next();
                }
            }
        }
    }
}

impl Player for Builtin {
    fn name(&self) -> String {
        "NaviMusic".into()
    }

    fn now(&self, now_ms: i64) -> Option<NowPlaying> {
        let s = self.st.lock().unwrap();
        let i = s.idx?;
        let song = s.queue.get(i)?;
        let next = s.queue.get(i + 1);
        let mut p = s.pos_ms + if s.playing { now_ms - s.pos_at } else { 0 };
        if s.dur_ms > 0 {
            p = p.min(s.dur_ms);
        }
        Some(NowPlaying {
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: song.album.clone(),
            app: "NaviMusic".into(),
            next_title: next.map(|n| n.title.clone()).unwrap_or_default(),
            next_artist: next.map(|n| n.artist.clone()).unwrap_or_default(),
            playing: s.playing || s.loading,
            pos_ms: p.max(0),
            dur_ms: s.dur_ms,
            pos_at: now_ms,
            cover_url: if song.thumb.is_empty() {
                String::new()
            } else {
                ytm::big_thumb(&song.thumb)
            },
        })
    }

    fn cmd(&self, c: MediaCmd) {
        // Player::cmd co &self; can Arc cho next/prev nen di qua ban sao toan cuc
        let Some(me) = ME.lock().unwrap().clone() else {
            return;
        };
        match c {
            MediaCmd::PlayPause => {
                if me.st.lock().unwrap().idx.is_some() {
                    me.send(Cmd::Toggle);
                }
            }
            MediaCmd::Next => me.next(),
            MediaCmd::Prev => me.prev(),
        }
    }
}

static ME: Mutex<Option<Arc<Builtin>>> = Mutex::new(None);

/// Dang ky ban dung chung (de MediaCmd tu ESP32 goi duoc next/prev).
pub fn register(b: &Arc<Builtin>) {
    *ME.lock().unwrap() = Some(b.clone());
}

// ------------------------------------------------------------------ yt-dlp

fn ytdlp_path() -> PathBuf {
    install::settings_dir().join("yt-dlp").join("yt-dlp.exe")
}

/// Tai yt-dlp.exe (ban moi nhat tu GitHub cua yt-dlp) neu chua co.
pub fn ensure_ytdlp() -> Result<PathBuf, String> {
    let p = ytdlp_path();
    if p.is_file() {
        return Ok(p);
    }
    log::add("TRÌNH PHÁT", "Đang tải yt-dlp…");
    let mut r = DL
        .get(YTDLP_URL)
        .header("User-Agent", "NaviMusicDesktop")
        .call()
        .map_err(|e| format!("tải yt-dlp lỗi: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("tải yt-dlp lỗi HTTP {}", r.status().as_u16()));
    }
    let b = net::read_progress(&mut r, |_| {})?;
    if b.len() < 1_000_000 || &b[..2] != b"MZ" {
        return Err("file yt-dlp tải về không hợp lệ".into());
    }
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("part");
    std::fs::write(&tmp, &b).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    log::add(
        "TRÌNH PHÁT",
        &format!("Đã tải yt-dlp ({} MB)", b.len() >> 20),
    );
    Ok(p)
}

fn ytdlp(args: &[&str]) -> Result<String, String> {
    let exe = ensure_ytdlp()?;
    let o = Command::new(exe)
        .args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("không chạy được yt-dlp: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&o.stderr);
        let line = err
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .unwrap_or(err.trim());
        if line.contains("confirm you") && line.contains("not a bot") {
            log::add("TRÌNH PHÁT", line);
            return Err(
                "YouTube đang chặn mạng này (đòi đăng nhập để xác nhận không phải bot); thử lại sau hoặc dùng ytm-rs"
                    .into(),
            );
        }
        Err(line.chars().take(200).collect())
    }
}

/// Link luong am thanh m4a (AAC) cua bai.
pub fn stream_url(id: &str) -> Result<String, String> {
    let url = format!("https://music.youtube.com/watch?v={id}");
    let args = [
        "-f",
        "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]",
        "-g",
        "--no-playlist",
        "--no-warnings",
        url.as_str(),
    ];
    let out = match ytdlp(&args) {
        Ok(o) => o,
        Err(e) if !UPDATED.swap(true, Ordering::SeqCst) => {
            // YouTube hay doi; moi lan mo app thu cap nhat yt-dlp 1 lan roi lay lai
            log::add("TRÌNH PHÁT", &format!("yt-dlp lỗi, thử cập nhật: {e}"));
            let _ = ytdlp(&["-U"]);
            ytdlp(&args)?
        }
        Err(e) => return Err(e),
    };
    out.lines()
        .map(str::trim)
        .find(|l| l.starts_with("http"))
        .map(str::to_string)
        .ok_or_else(|| "yt-dlp không trả link".into())
}

/// Tai ca bai vao bo nho (vai MB) de phat va tua on dinh.
pub fn fetch_audio(id: &str) -> Result<Vec<u8>, String> {
    let url = stream_url(id)?;
    let mut r = DL
        .get(&url)
        .header("User-Agent", ytm::UA)
        .call()
        .map_err(|e| format!("tải nhạc lỗi: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("tải nhạc lỗi HTTP {}", r.status().as_u16()));
    }
    net::read_progress(&mut r, |_| {})
}
