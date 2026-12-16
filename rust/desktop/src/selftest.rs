//! `NaviMusicDesktop.exe --selftest <file>`: tu kiem tra tren may Windows (CI), khong can ESP32 hay laptop.
//! Ghi ket qua tung muc vao file, tra ma thoat 0 khi moi muc bat buoc deu qua.

use crate::{net, sys, tray, updater, ytmrs};
use navimusic_core::desk::{Desk, Env, Player};
use navimusic_core::link::Link;
use navimusic_core::lyrics::Lyrics;
use navimusic_core::settings::Settings;
use navimusic_core::{proto, ytm};
use std::io::Write;
use std::net::TcpListener;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Report {
    lines: Vec<String>,
    failed: usize,
    dir: PathBuf,
}

impl Report {
    /// `must` = muc bat buoc (that bai thi ma thoat khac 0); con lai chi ghi thong tin.
    fn check(&mut self, name: &str, must: bool, f: impl FnOnce(&Path) -> Result<String, String>) {
        let t = Instant::now();
        let dir = self.dir.clone();
        let r = catch_unwind(AssertUnwindSafe(|| f(&dir))).unwrap_or_else(|p| {
            Err(format!(
                "panic: {}",
                p.downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_default()
            ))
        });
        let ms = t.elapsed().as_millis();
        let line = match r {
            Ok(d) => format!("PASS  {name}  ({ms} ms)  {d}"),
            Err(e) if must => {
                self.failed += 1;
                format!("FAIL  {name}  ({ms} ms)  {e}")
            }
            Err(e) => format!("WARN  {name}  ({ms} ms)  {e}"),
        };
        println!("{line}");
        self.lines.push(line);
    }
}

fn wait(secs: u64, mut ok: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    ok()
}

/// ytm-rs gia: may chu WebSocket o cong 26540 gui 1 snapshot co hang cho, ghi lai lenh nhan duoc.
fn mock_ytm(got: Arc<Mutex<Vec<String>>>) -> Result<(), String> {
    let l = TcpListener::bind("127.0.0.1:26540")
        .map_err(|e| format!("không mở được cổng 26540: {e}"))?;
    std::thread::spawn(move || {
        let Ok((tcp, _)) = l.accept() else { return };
        let Ok(mut ws) = tungstenite::accept(tcp) else {
            return;
        };
        let _ = ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(200)));
        let snap = r#"{"id":"abc123","title":"Bài thử","artist":"Ca sĩ thử","album":"Album","cover_url":"","playing":true,"position":12,"duration":200,"volume":0.8,
            "up_next":[{"id":"n1","title":"Bài kế","artist":"A","cover_url":"","duration":180,"index":1},{"id":"n2","title":"Bài sau nữa","artist":"B","cover_url":"","duration":190,"index":2}]}"#;
        let t = Instant::now();
        let mut last = Instant::now() - Duration::from_secs(5);
        while t.elapsed() < Duration::from_secs(40) {
            if last.elapsed() > Duration::from_millis(500) {
                if ws.send(tungstenite::Message::Text(snap.into())).is_err() {
                    break;
                }
                last = Instant::now();
            }
            match ws.read() {
                Ok(tungstenite::Message::Text(m)) => got.lock().unwrap().push(m.to_string()),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
    });
    Ok(())
}

pub fn run(out: &str) -> i32 {
    let out = PathBuf::from(out);
    let dir = out
        .parent()
        .map(Path::to_path_buf)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    let mut r = Report {
        lines: vec![format!("NaviMusic Desktop {} selftest", updater::CURRENT)],
        failed: 0,
        dir,
    };

    r.check("settings: lưu và đọc lại", true, |d| {
        let sd = d.join("settings-test");
        let _ = std::fs::remove_dir_all(&sd);
        std::fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
        let mut s = Settings::default();
        s.theme = "light".into();
        s.saver_mode = 2;
        s.saver_images = vec![r"C:\ảnh\một.jpg".into()];
        s.last_addr = 0xAABBCCDDEEFF;
        s.save(&sd);
        let back = Settings::load(&sd);
        if back == s {
            Ok("khớp".into())
        } else {
            Err(format!("khác: {back:?}"))
        }
    });

    r.check("Windows: CPU, RAM, pin, âm lượng, ảnh nền, giờ", true, |_| {
        let env = sys::Sys::new();
        let _ = env.cpu();
        std::thread::sleep(Duration::from_millis(300));
        let cpu = env.cpu();
        let ram = sys::ram();
        let (bat, chg) = sys::battery();
        let vol = sys::vol_get();
        let wall = sys::wallpaper().unwrap_or_default();
        let (ms, off) = sys::local_clock();
        if !(0..=100).contains(&ram) {
            return Err(format!("RAM {ram}"));
        }
        if ms <= 0 {
            return Err("giờ hỏng".into());
        }
        Ok(format!("cpu={cpu} ram={ram} pin={bat} sạc={chg} vol={vol} (-1 = máy không có loa) ảnh nền='{wall}' lệch giờ={off} phút"))
    });

    r.check(
        "Windows: đọc nhạc đang phát (GSMTC) không lỗi",
        true,
        |_| {
            let env = sys::Sys::new();
            let m = env.media_poll();
            Ok(format!(
                "title='{}' app='{}' playing={}",
                m.title, m.app, m.playing
            ))
        },
    );

    r.check("khay: biểu tượng 32x32", true, |_| {
        let a = tray::icon_rgba(false);
        let b = tray::icon_rgba(true);
        if a.len() == 32 * 32 * 4 && b.len() == a.len() && a != b {
            Ok("có chấm đỏ khi có bản mới".into())
        } else {
            Err(format!("{} byte", a.len()))
        }
    });

    r.check("cập nhật: kiểm tra file firmware", true, |_| {
        let mut ok = vec![0u8; 120_000];
        ok[0] = 0xE9;
        if updater::fw_valid(&ok)
            && !updater::fw_valid(&[0xE9; 10])
            && !updater::fw_valid(&vec![0u8; 120_000])
        {
            Ok(String::new())
        } else {
            Err("sai".into())
        }
    });

    r.check("YouTube Music: tìm bài (InnerTube)", true, |d| {
        let raw = net::innertube("search", &ytm::search_body("Sơn Tùng M-TP"))?;
        let _ = std::fs::write(d.join("innertube-search.json"), &raw);
        let l = ytm::parse_search(&raw);
        let f = l.first().ok_or("0 kết quả")?;
        if f.id.is_empty() || f.title.is_empty() {
            return Err(format!("bài đầu thiếu id/tên: {f:?}"));
        }
        Ok(format!(
            "{} bài, đầu: {} - {} ({}s) ảnh={}",
            l.len(),
            f.title,
            f.artist,
            f.duration_sec,
            !f.thumb.is_empty()
        ))
    });

    r.check("YouTube Music: danh sách tiếp theo (radio)", true, |d| {
        let id = net::search("Lạc Trôi")?
            .into_iter()
            .next()
            .ok_or("không tìm được bài")?
            .id;
        let raw = net::innertube("next", &ytm::next_body(&id))?;
        let _ = std::fs::write(d.join("innertube-next.json"), &raw);
        let l = ytm::parse_next(&raw);
        if l.len() < 2 {
            return Err(format!("chỉ {} bài", l.len()));
        }
        Ok(format!("{} bài, kế: {}", l.len(), l[1].title))
    });

    r.check("YouTube Music: tải ảnh bìa", false, |_| {
        let s = net::search("Hãy Trao Cho Anh")?
            .into_iter()
            .find(|s| !s.thumb.is_empty())
            .ok_or("không có ảnh")?;
        let b = net::image(&ytm::big_thumb(&s.thumb)).ok_or("tải lỗi")?;
        let img = navimusic_core::image::decode(&b)?;
        Ok(format!("{}x{}", img.width(), img.height()))
    });

    r.check("lời bài hát: tìm qua mạng", false, |_| {
        let (lines, src) =
            Lyrics::default().fetch(&net::LyricsHttp, "Lạc Trôi", "Sơn Tùng M-TP", "", 233_000);
        let n = lines.map(|l| l.len()).unwrap_or(0);
        if n > 5 {
            return Ok(format!("{n} dòng từ {src}"));
        }
        // chan doan: loi tung nguon (log) va tra loi tho cua LRCLIB
        let errs: Vec<String> = navimusic_core::log::snapshot().into_iter().filter(|l| l.contains("LỜI")).collect();
        let probe = match navimusic_core::lyrics::Http::get(&net::LyricsHttp, "https://lrclib.net/api/search?track_name=L%E1%BA%A1c%20Tr%C3%B4i&artist_name=S%C6%A1n%20T%C3%B9ng", &[]) {
            Ok(Some(b)) => format!("LRCLIB trả {} byte: {}", b.len(), b.chars().take(300).collect::<String>()),
            Ok(None) => "LRCLIB trả mã lỗi HTTP".into(),
            Err(e) => format!("LRCLIB lỗi mạng: {e}"),
        };
        Err(format!("chỉ {n} dòng ({src}); {probe}; log: {errs:?}"))
    });

    let got = Arc::new(Mutex::new(Vec::new()));
    let mock_ok = mock_ytm(got.clone());
    let ytm = ytmrs::YtmRs::start();
    r.check(
        "ytm-rs giả: kết nối WebSocket và đọc hàng chờ",
        true,
        |_| {
            mock_ok.clone()?;
            if !wait(15, || ytm.snap().is_some()) {
                return Err(format!("không nhận snapshot, trạng thái: {}", ytm.status()));
            }
            let s = ytm.snap().unwrap();
            if s.title != "Bài thử" || s.up_next.len() != 2 || !ytm.has_queue() {
                return Err(format!("snapshot sai: {s:?}"));
            }
            Ok(format!("trạng thái: {}", ytm.status()))
        },
    );

    r.check(
        "ytm-rs giả: gửi lệnh thêm bài và nhảy bài",
        true,
        |_| {
            ytm.send(ytm::enqueue("vid42", true));
            ytm.send(ytm::jump(2, "n2"));
            ytm.cmd(navimusic_core::desk::MediaCmd::Next);
            if !wait(5, || got.lock().unwrap().len() >= 3) {
                return Err(format!("mock chỉ nhận: {:?}", got.lock().unwrap()));
            }
            let g = got.lock().unwrap().join(" | ");
            if g.contains("vid42") && g.contains("jump") && g.contains("next") {
                Ok(g)
            } else {
                Err(g)
            }
        },
    );

    r.check(
        "bộ não Desk + ytm-rs giả + ESP32 giả: gửi bài đang phát",
        true,
        |d| {
            let link = Arc::new(Link::default());
            let settings = Arc::new(Mutex::new(Settings {
                lyrics: false,
                ..Settings::default()
            }));
            let players: Vec<Arc<dyn Player>> = vec![ytm.clone()];
            let mut desk = Desk::new(Arc::new(sys::Sys::new()), link.clone(), settings, players);
            link.on_connected(
                [
                    proto::CTRL,
                    proto::CFG,
                    proto::MEDIA,
                    proto::COVER,
                    proto::AOD,
                    proto::LYR,
                    proto::OTA,
                ],
                247,
                "NaviMusic giả",
            );
            link.push_cmd("FWV:8.39");
            let mut sent = Vec::new();
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(4) {
                desk.tick();
                while let Some((u, b)) = link.pop(Duration::from_millis(5)) {
                    sent.push((u, b));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            let v = desk.view();
            let media = sent.iter().filter(|(u, _)| *u == proto::MEDIA).count();
            let cfg: Vec<String> = sent
                .iter()
                .filter(|(u, _)| *u == proto::CFG)
                .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
                .collect();
            let _ = std::fs::write(
                d.join("desk-sent.txt"),
                format!(
                    "{} gói\nCFG: {cfg:?}\nMEDIA: {media}\nview: {v:?}",
                    sent.len()
                ),
            );
            if v.now.title != "Bài thử" {
                return Err(format!(
                    "Desk không chọn ytm-rs: '{}' ({})",
                    v.now.title, v.source
                ));
            }
            if media == 0 || !cfg.iter().any(|c| c == "PC1") {
                return Err(format!("chưa gửi đủ: media={media} cfg={cfg:?}"));
            }
            Ok(format!(
                "{} gói, nguồn {}, tiếp: {}, fw ESP32 báo {}",
                sent.len(),
                v.source,
                v.now.next_title,
                v.esp_fw
            ))
        },
    );

    r.check("phông chữ Windows có sẵn", false, |_| {
        let f = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()))
            .join("Fonts");
        let have: Vec<&str> = [
            "segoeui.ttf",
            "seguisb.ttf",
            "consola.ttf",
            "SegoeIcons.ttf",
            "segmdl2.ttf",
        ]
        .into_iter()
        .filter(|n| f.join(n).is_file())
        .collect();
        if have.contains(&"segoeui.ttf")
            && (have.contains(&"SegoeIcons.ttf") || have.contains(&"segmdl2.ttf"))
        {
            Ok(have.join(", "))
        } else {
            Err(have.join(", "))
        }
    });

    let sum = format!("{} lỗi bắt buộc", r.failed);
    r.lines.push(sum);
    let _ =
        std::fs::File::create(&out).and_then(|mut f| f.write_all(r.lines.join("\r\n").as_bytes()));
    let _ = std::io::stdout().flush();
    if r.failed == 0 { 0 } else { 1 }
}
