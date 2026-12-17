// NaviMusic Desktop: YouTube Music player for Windows + bridge to the ESP32 NaviMusic display.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use navimusic::desk::Desk;
use navimusic::player::music::Music;
use navimusic::player::queue::Repeat;
use navimusic::player::resolve::{Tools, tools_dir};
use navimusic::settings::{self, Settings};
use navimusic::ui::App;
use navimusic::ytm::api::Api;
use navimusic::{install, log, updater};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::Ordering;

fn crash_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("{} {info}\n{}\n\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::create_dir_all(settings::dir());
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(settings::dir().join("crash.log")) {
            let _ = f.write_all(msg.as_bytes());
        }
        log::add("LỖI", &info.to_string());
        prev(info);
    }));
}

#[cfg(windows)]
fn message_box(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("NaviMusic Desktop"), MB_OK | MB_ICONERROR);
    }
}
#[cfg(not(windows))]
fn message_box(text: &str) {
    eprintln!("{text}");
}

fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/app.png")).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width: w, height: h })
}

fn update_loop(s: Arc<Mutex<Settings>>, desk: Arc<Desk>, quit: Arc<std::sync::atomic::AtomicBool>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(8));
        loop {
            let st = s.lock().clone();
            if st.upd_check && !st.gh_token.trim().is_empty() && updater::check(&st.gh_token) {
                if updater::app_new() {
                    let tag = updater::STATE.lock().app.as_ref().map(|a| a.tag.clone()).unwrap_or_default();
                    log::add("CẬP NHẬT", &format!("Có bản app mới {tag}"));
                    if st.upd_auto
                        && let Some(a) = updater::STATE.lock().app.clone()
                    {
                        match updater::download(&st.gh_token, &a.url, |_| {}).and_then(|exe| updater::install_app(&exe)) {
                            Ok(()) => {
                                quit.store(true, Ordering::Relaxed);
                                return;
                            }
                            Err(e) => log::add("CẬP NHẬT", &format!("Lỗi tự cập nhật: {e}")),
                        }
                    }
                }
                let fw = desk.view.lock().esp_ver(&desk.link);
                if updater::fw_new(&fw) {
                    log::add("CẬP NHẬT", "Có firmware ESP32 mới: vào ESP32 và màn chờ để cập nhật");
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
        }
    });
}

#[cfg(windows)]
mod tray {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub fn make(ctx: egui::Context, visible: Arc<AtomicBool>, quit: Arc<AtomicBool>) -> Option<TrayIcon> {
        let img = image::load_from_memory(include_bytes!("../assets/app.png")).ok()?.resize(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
        let icon = Icon::from_rgba(img.into_raw(), 32, 32).ok()?;
        let menu = Menu::new();
        let open = MenuItem::new("Mở NaviMusic Desktop", true, None);
        let exit = MenuItem::new("Thoát", true, None);
        menu.append(&open).ok()?;
        menu.append(&exit).ok()?;
        let (open_id, exit_id) = (open.id().clone(), exit.id().clone());
        let show = {
            let (ctx, visible) = (ctx.clone(), visible.clone());
            move || {
                visible.store(true, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        };
        let s2 = show.clone();
        let (q2, ctx2) = (quit.clone(), ctx.clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if e.id == open_id {
                s2();
            } else if e.id == exit_id {
                q2.store(true, Ordering::Relaxed);
                ctx2.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx2.request_repaint();
            }
        })));
        let s3 = show.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                s3();
            }
        }));
        TrayIconBuilder::new().with_icon(icon).with_tooltip("NaviMusic Desktop").with_menu(Box::new(menu)).with_menu_on_left_click(false).build().ok()
    }
}

fn main() {
    crash_hook();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Google sign-in window, started by the app as a separate process
    if let Some(i) = args.iter().position(|a| a == "--login") {
        std::process::exit(navimusic::login::run(args.get(i + 1).map(|s| s.as_str()).unwrap_or("")));
    }
    let selftest = args.iter().any(|a| a == "--selftest");
    let hidden = args.iter().any(|a| a == "--tray");
    if !selftest && install::run(&args) {
        return; // first run: the installed copy was started
    }
    static CTX: std::sync::OnceLock<(egui::Context, Arc<std::sync::atomic::AtomicBool>)> = std::sync::OnceLock::new();
    if !selftest
        && !install::single(|| {
            if let Some((ctx, vis)) = CTX.get() {
                vis.store(true, Ordering::Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        })
    {
        return; // already running: its window was shown
    }
    let s = Settings::load();
    log::add("APP", &format!("NaviMusic Desktop {} khởi động", updater::CURRENT));
    if !selftest {
        install::auto_start(s.auto_start);
    }
    let api = Arc::new(Api::new(&s.hl, &s.gl));
    let tools = Arc::new(Tools::new(tools_dir()));
    *tools.cookies_browser.lock() = s.cookies_browser.clone();
    if !selftest && let Some(a) = navimusic::account::Account::load() {
        api.set_cookie(Some(&a.cookie));
        if !navimusic::account::cookie_file().exists() {
            a.save();
        }
        *tools.cookie_file.lock() = Some(navimusic::account::cookie_file());
    }
    let music = Music::new(api, tools, s.volume, s.autoplay);
    {
        let mut q = music.q.lock();
        q.repeat = match s.repeat.as_str() {
            "all" => Repeat::All,
            "one" => Repeat::One,
            _ => Repeat::Off,
        };
        q.shuffle = s.shuffle;
    }
    if !selftest {
        music.restore_session();
    }
    let settings = Arc::new(Mutex::new(s));
    let desk = Desk::new(music.clone(), settings.clone());
    if !selftest {
        desk.start();
    }
    // see-through window (acrylic): Windows only; skipped for the self test and when a previous start failed with it
    let glass = cfg!(windows) && !selftest && std::env::var_os("NAVIMUSIC_NO_GLASS").is_none();
    navimusic::acrylic::set_on(glass);
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if glass && let eframe::egui_wgpu::WgpuSetup::CreateNew(c) = &mut wgpu_options.wgpu_setup {
        c.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
        c.instance_descriptor.backend_options.dx12.presentation_system = eframe::wgpu::Dx12SwapchainKind::DxgiFromVisual;
    }
    let opts = eframe::NativeOptions {
        wgpu_options,
        viewport: {
            let mut vb = egui::ViewportBuilder::default()
                .with_transparent(glass)
                .with_title("NaviMusic Desktop")
                .with_inner_size([1280.0, 820.0])
                .with_min_inner_size([960.0, 620.0])
                .with_visible(!hidden || selftest);
            if let Some(i) = window_icon() {
                vb = vb.with_icon(Arc::new(i));
            }
            vb
        },
        ..Default::default()
    };
    let (m2, d2, s2) = (music.clone(), desk.clone(), settings.clone());
    let r = eframe::run_native(
        "NaviMusic Desktop",
        opts,
        Box::new(move |cc| {
            let app = App::new(cc, m2, d2.clone(), s2.clone(), selftest);
            if !selftest {
                let _ = CTX.set((cc.egui_ctx.clone(), app.visible.clone()));
                // media keys and Windows media flyout
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(h) = cc.window_handle()
                    && let RawWindowHandle::Win32(w) = h.as_raw()
                    && let Err(e) = navimusic::smtc::start(w.hwnd.get(), app.music.clone())
                {
                    log::add("APP", &format!("Phím media của Windows chưa dùng được: {e}"));
                }
                #[cfg(windows)]
                if let Some(t) = tray::make(cc.egui_ctx.clone(), app.visible.clone(), app.quit.clone()) {
                    std::mem::forget(t); // lives as long as the app
                }
                update_loop(s2, d2, app.quit.clone());
                if navimusic::acrylic::on()
                    && let Ok(h) = cc.window_handle()
                    && let RawWindowHandle::Win32(w) = h.as_raw()
                {
                    let how = navimusic::acrylic::apply(w.hwnd.get(), app.dark_mode());
                    log::add("APP", &format!("Nền kính mờ: {how}"));
                }
            }
            Ok(Box::new(app))
        }),
    );
    if glass && r.is_err() {
        // the see-through window could not start (old graphics driver?): start again without it
        log::add("APP", "Không mở được cửa sổ kính mờ, mở lại ở chế độ thường");
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).env("NAVIMUSIC_NO_GLASS", "1").spawn();
        }
        std::process::exit(0);
    }
    if !selftest {
        music.save_session();
    }
    desk.stop();
    if selftest {
        let ok = navimusic::ui::SELFTEST_OK.load(Ordering::Relaxed);
        if let Err(e) = &r {
            eprintln!("SELFTEST window error: {e}");
        }
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Err(e) = r {
        let msg = format!("NaviMusic Desktop không mở được cửa sổ:\n{e}\n\nChi tiết: {}", settings::dir().join("crash.log").display());
        let _ = std::fs::write(settings::dir().join("crash.log"), &msg);
        message_box(&msg);
    }
}
