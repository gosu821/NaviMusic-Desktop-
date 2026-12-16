//! `NaviMusicDesktop.exe --selftest <file>`: tu kiem tra tren may Windows (CI), khong can ESP32 hay laptop.
//! Ghi ket qua tung muc vao file, tra ma thoat 0 khi moi muc bat buoc deu qua.

use crate::{net, player, sys, tray, updater, ytmrs};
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

    r.check("lời bài hát: tìm qua mạng", false, |d| {
        let (lines, src) =
            Lyrics::default().fetch(&net::LyricsHttp, "Lạc Trôi", "Sơn Tùng M-TP", "", 233_000);
        let n = lines.map(|l| l.len()).unwrap_or(0);
        if n > 5 {
            return Ok(format!("{n} dòng từ {src}"));
        }
        // chan doan: goi LRCLIB dung nhu loi tim va noi ro vi sao khong co ung vien
        let errs: Vec<String> = navimusic_core::log::snapshot()
            .into_iter()
            .filter(|l| l.contains("LỜI"))
            .collect();
        let enc = navimusic_core::util::url_enc;
        let mut why = Vec::new();
        for (name, url) in [
            (
                "get",
                format!(
                    "https://lrclib.net/api/get?track_name={}&artist_name={}&duration=233",
                    enc("Lạc Trôi"),
                    enc("Sơn Tùng M-TP")
                ),
            ),
            (
                "search",
                format!(
                    "https://lrclib.net/api/search?track_name={}&artist_name={}",
                    enc("Lạc Trôi"),
                    enc("Sơn Tùng M-TP")
                ),
            ),
        ] {
            match navimusic_core::lyrics::Http::get(&net::LyricsHttp, &url, &[]) {
                Ok(Some(b)) => {
                    let _ = std::fs::write(d.join(format!("lrclib-{name}.json")), &b);
                    let v: serde_json::Value = serde_json::from_str(&b).unwrap_or_default();
                    let items: Vec<serde_json::Value> = match v {
                        serde_json::Value::Array(a) => a,
                        o => vec![o],
                    };
                    let first = items.iter().find(|o| {
                        o.get("syncedLyrics")
                            .and_then(|x| x.as_str())
                            .is_some_and(|x| !x.trim().is_empty())
                    });
                    match first {
                        Some(o) => {
                            let sl = o["syncedLyrics"].as_str().unwrap_or("");
                            let dur = o.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0);
                            let c = navimusic_core::lrc::cand(sl, "LRCLIB", (dur * 1000.0) as i64);
                            let sc = c.as_ref().map(|c| navimusic_core::lrc::score(c, 233_000));
                            why.push(format!(
                                "{name}: {} mục, dur={dur}, cand={:?} dòng, điểm={sc:?}, đầu={:?}",
                                items.len(),
                                c.as_ref().map(|c| c.lines.len()),
                                sl.chars().take(160).collect::<String>()
                            ));
                        }
                        None => why.push(format!(
                            "{name}: {} mục, không mục nào có syncedLyrics; đầu={:?}",
                            items.len(),
                            b.chars().take(160).collect::<String>()
                        )),
                    }
                }
                Ok(None) => why.push(format!("{name}: mã lỗi HTTP")),
                Err(e) => why.push(format!("{name}: lỗi mạng {e}")),
            }
        }
        let probe = why.join(" | ");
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

    r.check(
        "trình phát: tải yt-dlp (bản mới nhất)",
        true,
        |_| {
            let p = player::ensure_ytdlp()?;
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let ver = std::process::Command::new(&p)
                .arg("--version")
                .output()
                .map_err(|e| e.to_string())?;
            let v = String::from_utf8_lossy(&ver.stdout).trim().to_string();
            if v.is_empty() {
                return Err("yt-dlp --version không trả gì".into());
            }
            Ok(format!("{} MB, phiên bản {v}", size >> 20))
        },
    );

    r.check(
        "trình phát: lấy nhạc và giải mã (không cần loa)",
        false,
        |_| {
            let s = net::search("Lạc Trôi")?
                .into_iter()
                .next()
                .ok_or("không tìm được bài")?;
            let b = player::fetch_audio(&s.id)?;
            let dec = rodio::Decoder::try_from(std::io::Cursor::new(b.clone()))
                .map_err(|e| format!("không giải mã được: {e}"))?;
            let total = rodio::Source::total_duration(&dec);
            let n = dec.take(96_000).count();
            if n < 96_000 {
                return Err(format!("chỉ giải mã được {n} mẫu"));
            }
            Ok(format!(
                "{}: {} KB, dài {:?}, giải mã {n} mẫu đầu",
                s.title,
                b.len() >> 10,
                total
            ))
        },
    );

    r.check("trình phát: hàng chờ, radio, chuyển bài", false, |_| {
        let s = net::search("Hãy Trao Cho Anh")?
            .into_iter()
            .next()
            .ok_or("không tìm được bài")?;
        let b = player::Builtin::start(30);
        player::register(&b);
        b.play_now(s.clone());
        let first = b.now(sys::mono_ms()).ok_or("không có bài trong hàng chờ")?;
        if first.title != s.title {
            return Err(format!("bài đầu sai: {}", first.title));
        }
        if !wait(30, || !b.up_next(1).is_empty()) {
            return Err("radio không nối bài vào hàng chờ".into());
        }
        let done = |st: &str| st.starts_with("Đang phát") || st.starts_with("Lỗi phát");
        wait(120, || done(&b.status()));
        let st1 = b.status();
        let next = b.up_next(1)[0].1.title.clone();
        Player::cmd(&*b, navimusic_core::desk::MediaCmd::Next);
        let now2 = b.now(sys::mono_ms()).ok_or("mất bài sau khi chuyển")?;
        if now2.title != next {
            return Err(format!("chuyển bài sai: {} thay vì {next}", now2.title));
        }
        wait(120, || done(&b.status()));
        Ok(format!(
            "bài 1: {st1}; bài 2: {}; còn {} bài chờ (máy CI không có loa thì báo lỗi mở loa là đúng)",
            b.status(),
            b.up_next(50).len()
        ))
    });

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
