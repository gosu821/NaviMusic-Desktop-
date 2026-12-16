#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod ble;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod player;
#[cfg(windows)]
mod selftest;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod updater;
#[cfg(windows)]
mod ytmrs;

#[cfg(windows)]
mod app {
    use crate::{ble, install, player, sys, tray, ui, updater, ytmrs};
    use navimusic_core::desk::{Desk, Player};
    use navimusic_core::link::Link;
    use navimusic_core::log;
    use navimusic_core::settings::Settings;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    static SHARED: OnceLock<Arc<ui::Shared>> = OnceLock::new();
    static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

    fn show() {
        if let Some(sh) = SHARED.get() {
            sh.show.store(true, Ordering::SeqCst);
        }
        if let Some(c) = CTX.get() {
            c.request_repaint();
        }
    }

    /// Thoat that: gui PC0 cho ESP32, go icon khay, ket thuc tien trinh (giong App.Quit ban C#).
    pub fn quit() -> ! {
        if let Some(sh) = SHARED.get()
            && let Ok(d) = sh.desk.try_lock()
        {
            d.quit();
        }
        std::thread::sleep(Duration::from_millis(150));
        tray::remove();
        std::process::exit(0);
    }

    fn crash_hook() {
        std::panic::set_hook(Box::new(|info| {
            let msg = match info.payload().downcast_ref::<&str>() {
                Some(s) => s.to_string(),
                None => info
                    .payload()
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| "?".into()),
            };
            let at = info
                .location()
                .map(|l| format!(" ({}:{})", l.file(), l.line()))
                .unwrap_or_default();
            install::crash(&format!(
                "{msg}{at}\r\n{}",
                std::backtrace::Backtrace::force_capture()
            ));
            let path = install::settings_dir().join("crash.log");
            rfd::MessageDialog::new()
                .set_title("NaviMusic Desktop")
                .set_description(format!(
                    "NaviMusic Desktop gặp lỗi:\n{msg}\n\nChi tiết: {}",
                    path.display()
                ))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }));
    }

    /// Kiem tra ban moi sau 8 giay va moi 6 gio (giong App.UpdateLoop).
    fn update_loop(sh: Arc<ui::Shared>) {
        std::thread::spawn(move || {
            sys::com_init();
            std::thread::sleep(Duration::from_secs(8));
            loop {
                let s = sh.settings.lock().unwrap().clone();
                if s.upd_check && !s.gh_token.trim().is_empty() {
                    if updater::check(&s.gh_token) {
                        let ev = sh.desk.lock().unwrap().esp_ver();
                        if let Some(a) = updater::app_new() {
                            if s.upd_auto {
                                if updater::install_update(&s.gh_token, &a, |_, _| {}) {
                                    quit();
                                }
                            } else if s.upd_notify {
                                tray::balloon(
                                    "Có bản NaviMusic Desktop mới",
                                    &format!("{}: mở app, tab Cài đặt để cập nhật.", a.tag),
                                );
                            }
                        } else if let Some(f) = updater::fw_new(&ev)
                            && s.upd_notify
                        {
                            tray::balloon(
                                "Có firmware ESP32 mới",
                                &format!("{}: mở app, tab Cài đặt để cập nhật ESP32.", f.tag),
                            );
                        }
                    }
                    let ev = sh.desk.lock().unwrap().esp_ver();
                    tray::set_badge(updater::app_new().is_some() || updater::fw_new(&ev).is_some());
                }
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        });
    }

    fn fail(msg: &str) {
        install::crash(msg);
        rfd::MessageDialog::new()
            .set_title("NaviMusic Desktop")
            .set_description(format!(
                "NaviMusic Desktop gặp lỗi:\n{msg}\n\nChi tiết: {}",
                install::settings_dir().join("crash.log").display()
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }

    pub fn run() {
        sys::com_init_ui();
        log::set_clock(|| chrono::Local::now().format("%H:%M:%S").to_string());
        let args: Vec<String> = std::env::args().skip(1).collect();
        // Tu kiem tra tren may CI: khong cai dat, khong mo cua so, khong hien hop thoai.
        if let Some(i) = args.iter().position(|a| a == "--selftest") {
            let out = args
                .get(i + 1)
                .cloned()
                .unwrap_or_else(|| "selftest.txt".into());
            std::process::exit(crate::selftest::run(&out));
        }
        crash_hook();
        if install::run(&args) {
            return;
        }
        let Some(_single) = install::single() else {
            return;
        };
        let dir = install::settings_dir();
        let settings = Arc::new(Mutex::new(Settings::load(&dir)));
        let auto = settings.lock().unwrap().auto_start;
        install::autostart(auto);
        log::add(
            "APP",
            &format!("NaviMusic Desktop {} khởi động", updater::CURRENT),
        );

        let link = Arc::new(Link::default());
        let ytm = ytmrs::YtmRs::start();
        let builtin = player::Builtin::start(settings.lock().unwrap().player_vol);
        player::register(&builtin);
        // trinh phat rieng truoc, ytm-rs sau, cuoi cung nhac cua Windows (Desk tu chon bai dang phat)
        let players: Vec<Arc<dyn Player>> = vec![builtin.clone(), ytm.clone()];
        let desk = Arc::new(Mutex::new(Desk::new(
            Arc::new(sys::Sys::new()),
            link.clone(),
            settings.clone(),
            players,
        )));
        let _ble = ble::Ble::start(link.clone(), settings.clone(), dir.clone());
        {
            let desk = desk.clone();
            std::thread::Builder::new()
                .name("desk".into())
                .spawn(move || {
                    sys::com_init();
                    loop {
                        let t = std::time::Instant::now();
                        if let Ok(mut d) = desk.lock() {
                            d.tick();
                        }
                        std::thread::sleep(Duration::from_millis(200).saturating_sub(t.elapsed()));
                    }
                })
                .expect("desk thread");
        }
        let sh = Arc::new(ui::Shared {
            desk,
            link,
            settings,
            ytm,
            builtin,
            dir,
            show: Default::default(),
        });
        let _ = SHARED.set(sh.clone());
        tray::start(|e| match e {
            tray::Ev::Show => show(),
            tray::Ev::Quit => quit(),
        });
        install::listen_show(show);
        update_loop(sh.clone());

        let hidden = args.iter().any(|a| a == "--tray");
        let opts = |renderer| eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_title("NaviMusic Desktop")
                .with_inner_size([980.0, 660.0])
                .with_min_inner_size([820.0, 560.0])
                .with_decorations(false)
                .with_visible(!hidden)
                .with_icon(eframe::egui::IconData {
                    rgba: tray::icon_rgba(false),
                    width: 32,
                    height: 32,
                }),
            centered: true,
            renderer,
            ..Default::default()
        };
        let start = |sh: Arc<ui::Shared>| -> eframe::AppCreator<'static> {
            Box::new(move |cc| {
                let _ = CTX.set(cc.egui_ctx.clone());
                Ok(Box::new(ui::NaviApp::new(cc, sh)))
            })
        };
        // wgpu (DirectX 12/Vulkan) truoc; may khong ho tro thi chuyen sang OpenGL.
        if let Err(e) = eframe::run_native(
            "NaviMusic Desktop",
            opts(eframe::Renderer::Wgpu),
            start(sh.clone()),
        ) {
            log::add("APP", &format!("wgpu lỗi ({e}), thử OpenGL"));
            if let Err(e) =
                eframe::run_native("NaviMusic Desktop", opts(eframe::Renderer::Glow), start(sh))
            {
                fail(&format!("Không mở được cửa sổ: {e}"));
            }
        }
        quit();
    }
}

#[cfg(windows)]
pub use app::quit;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("NaviMusic Desktop chỉ chạy trên Windows.");
}
