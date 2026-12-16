//! Noi voi ytm-rs nhu mot chuong trinh rieng, chi qua cong dieu khien WebSocket ws://127.0.0.1:26540
//! (trong ytm-rs: Settings › Connections › Stream Deck). Khong dung ma nguon cua ytm-rs.

use crate::sys::{self, mono_ms};
use navimusic_core::desk::{MediaCmd, NowPlaying, Player};
use navimusic_core::log;
use navimusic_core::ytm::{self, Snap};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tungstenite::Message;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

#[derive(Default)]
struct St {
    connected: bool,
    snap: Option<Snap>,
    snap_at: i64,
    status: String,
}

pub struct YtmRs {
    st: Mutex<St>,
    tx: Mutex<Sender<String>>,
}

impl YtmRs {
    pub fn start() -> Arc<YtmRs> {
        let (tx, rx) = channel();
        let y = Arc::new(YtmRs {
            st: Mutex::new(St {
                status: "Chưa nối ytm-rs".into(),
                ..Default::default()
            }),
            tx: Mutex::new(tx),
        });
        let me = y.clone();
        thread::Builder::new()
            .name("ytm-rs".into())
            .spawn(move || me.run(rx))
            .ok();
        y
    }

    pub fn connected(&self) -> bool {
        self.st.lock().unwrap().connected
    }
    pub fn status(&self) -> String {
        self.st.lock().unwrap().status.clone()
    }
    pub fn snap(&self) -> Option<Snap> {
        self.st.lock().unwrap().snap.clone()
    }
    pub fn has_queue(&self) -> bool {
        let s = self.st.lock().unwrap();
        s.connected && s.snap.as_ref().map(|x| x.has_queue).unwrap_or(false)
    }

    pub fn send(&self, json: String) {
        if self.connected() {
            let _ = self.tx.lock().unwrap().send(json);
        }
    }

    fn run(self: Arc<Self>, rx: Receiver<String>) {
        let addr: SocketAddr = ([127, 0, 0, 1], ytm::PORT).into();
        loop {
            if let Ok(tcp) = TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
                let _ = tcp.set_read_timeout(Some(Duration::from_secs(3)));
                if let Ok((mut ws, _)) =
                    tungstenite::client::client(format!("ws://127.0.0.1:{}", ytm::PORT), tcp)
                {
                    let _ = ws
                        .get_mut()
                        .set_read_timeout(Some(Duration::from_millis(150)));
                    while rx.try_recv().is_ok() {}
                    {
                        let mut s = self.st.lock().unwrap();
                        s.connected = true;
                        s.status = "Đã nối ytm-rs".into();
                    }
                    log::add("YTM-RS", "Đã nối ytm-rs");
                    let mut warned = false;
                    loop {
                        let mut dead = false;
                        while let Ok(j) = rx.try_recv() {
                            if let Err(e) = ws.send(Message::Text(j.into())) {
                                log::add("YTM-RS", &format!("Gửi lỗi: {e}"));
                                dead = true;
                                break;
                            }
                        }
                        if dead {
                            break;
                        }
                        match ws.read() {
                            Ok(Message::Text(t)) => match ytm::parse_snapshot(t.as_str()) {
                                Some(snap) => {
                                    let mut s = self.st.lock().unwrap();
                                    s.status = if snap.has_queue {
                                        "Đã nối ytm-rs".into()
                                    } else {
                                        "Đã nối ytm-rs bản cũ: chưa có Tiếp theo và Thêm vào hàng chờ. Lên bản nightly: ytm-rs › Settings › About › Updates.".into()
                                    };
                                    if !snap.has_queue && !warned {
                                        warned = true;
                                        log::add(
                                            "YTM-RS",
                                            "Bản ytm-rs chưa gửi hàng chờ (cần 0.4.3 nightly trở lên)",
                                        );
                                    }
                                    s.snap = Some(snap);
                                    s.snap_at = mono_ms();
                                }
                                None => {}
                            },
                            Ok(Message::Close(_)) => break,
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(e))
                                if matches!(
                                    e.kind(),
                                    ErrorKind::WouldBlock | ErrorKind::TimedOut
                                ) => {}
                            Err(_) => break,
                        }
                    }
                }
            }
            let was = {
                let mut s = self.st.lock().unwrap();
                let was = s.connected;
                s.connected = false;
                s.snap = None;
                s.status = if exe().is_none() {
                    "Chưa cài ytm-rs".into()
                } else {
                    "Chưa nối ytm-rs: mở ytm-rs, bật Settings › Connections › Stream Deck".into()
                };
                was
            };
            if was {
                log::add("YTM-RS", "Mất kết nối ytm-rs");
            }
            thread::sleep(Duration::from_secs(3));
        }
    }

    /// Phat ngay 1 bai: mo link bai bang ytm-rs (ban dang chay nhan link). Khong co exe thi them sau bai dang phat roi chuyen bai.
    pub fn play_now(self: &Arc<Self>, id: &str) {
        if open(Some(&format!("https://music.youtube.com/watch?v={id}"))) {
            return;
        }
        let (me, id) = (self.clone(), id.to_string());
        thread::spawn(move || {
            me.send(ytm::enqueue(&id, true));
            thread::sleep(Duration::from_millis(600));
            me.send(ytm::cmd("next"));
        });
    }
}

impl Player for YtmRs {
    fn name(&self) -> String {
        "ytm-rs".into()
    }

    fn now(&self, now_ms: i64) -> Option<NowPlaying> {
        let s = self.st.lock().unwrap();
        if !s.connected {
            return None;
        }
        let y = s.snap.as_ref()?;
        let mut p = y.position_sec * 1000
            + if y.playing {
                (now_ms - s.snap_at).max(0)
            } else {
                0
            };
        if y.duration_sec > 0 {
            p = p.min(y.duration_sec * 1000);
        }
        let (nt, na) = y
            .next()
            .map(|n| (n.title.clone(), n.artist.clone()))
            .unwrap_or_default();
        Some(NowPlaying {
            title: y.title.clone(),
            artist: y.artist.clone(),
            album: y.album.clone(),
            app: "ytm-rs".into(),
            next_title: nt,
            next_artist: na,
            playing: y.playing,
            pos_ms: p,
            dur_ms: y.duration_sec * 1000,
            pos_at: now_ms,
            cover_url: y.cover_url.clone(),
        })
    }

    fn cmd(&self, c: MediaCmd) {
        self.send(ytm::cmd(match c {
            MediaCmd::PlayPause => "toggle",
            MediaCmd::Next => "next",
            MediaCmd::Prev => "prev",
        }));
    }
}

/// Duong dan ytm-rs.exe: link ytm-rs:// da dang ky, roi tien trinh dang chay (ban portable), roi thu muc cai mac dinh.
pub fn exe() -> Option<String> {
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Ok(k) =
            RegKey::predef(root).open_subkey(r"Software\Classes\ytm-rs\shell\open\command")
            && let Ok(v) = k.get_value::<String, _>("")
            && let Some(rest) = v.strip_prefix('"')
            && let Some(end) = rest.find('"')
            && Path::new(&rest[..end]).is_file()
        {
            return Some(rest[..end].to_string());
        }
    }
    if let Some(p) = sys::running_exe("ytm-rs.exe") {
        return Some(p);
    }
    let p = Path::new(&std::env::var("LOCALAPPDATA").ok()?).join(r"Programs\ytm-rs\ytm-rs.exe");
    p.is_file().then(|| p.to_string_lossy().into_owned())
}

pub fn open(arg: Option<&str>) -> bool {
    let Some(e) = exe() else { return false };
    let mut c = Command::new(&e);
    if let Some(d) = Path::new(&e).parent() {
        c.current_dir(d);
    }
    if let Some(a) = arg {
        c.arg(a);
    }
    c.spawn().is_ok()
}
