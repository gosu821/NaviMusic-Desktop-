//! Bieu tuong khay he thong (Shell_NotifyIcon): bam trai mo cua so, bam phai co menu Mo / Thoat,
//! cham do khi co ban moi, bong bong thong bao. Giong ban C#.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DispatchMessageW, GetCursorPos, GetMessageW, HICON, HWND_MESSAGE, MF_STRING, MSG, PostMessageW,
    RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::{HSTRING, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    Show,
    Quit,
}

const WM_TRAY: u32 = WM_APP + 1;
const WM_UPDATE: u32 = WM_APP + 2;
const WM_REMOVE: u32 = WM_APP + 3;

struct Shared {
    hwnd: AtomicIsize,
    badge: AtomicBool,
    balloon: Mutex<Option<(String, String)>>,
    icons: [isize; 2],
    cb: Box<dyn Fn(Ev) + Send + Sync>,
    taskbar_created: u32,
}

static SH: OnceLock<Shared> = OnceLock::new();

/// Anh 32x32 RGBA cua bieu tuong app (lay tu app.ico), them cham do neu `badge`.
pub fn icon_rgba(badge: bool) -> Vec<u8> {
    const ICO: &[u8] = include_bytes!("../../../src/NaviMusicDesktop/Assets/app.ico");
    let mut px = image::load_from_memory_with_format(ICO, image::ImageFormat::Ico)
        .map(|i| {
            i.resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
                .to_rgba8()
                .into_raw()
        })
        .unwrap_or_else(|_| circle(16.0, 16.0, 15.0, [0, 0, 0, 255], vec![0; 32 * 32 * 4]));
    if badge {
        px = circle(25.0, 7.0, 7.0, [255, 255, 255, 255], px);
        px = circle(25.0, 7.0, 5.0, [215, 25, 33, 255], px);
    }
    px
}

fn circle(cx: f32, cy: f32, r: f32, c: [u8; 4], mut px: Vec<u8>) -> Vec<u8> {
    for y in 0..32 {
        for x in 0..32 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (y * 32 + x) * 4;
                for k in 0..3 {
                    px[i + k] = (px[i + k] as f32 * (1.0 - a) + c[k] as f32 * a) as u8;
                }
                px[i + 3] = px[i + 3].max((a * 255.0) as u8);
            }
        }
    }
    px
}

fn make_icon(rgba: &[u8]) -> isize {
    let mut bgra = rgba.to_vec();
    for p in bgra.chunks_mut(4) {
        p.swap(0, 2);
    }
    let and = [0u8; 32 * 32 / 8];
    unsafe {
        CreateIcon(None, 32, 32, 1, 32, and.as_ptr(), bgra.as_ptr())
            .map(|h| h.0 as isize)
            .unwrap_or(0)
    }
}

fn wide<const N: usize>(s: &str) -> [u16; N] {
    let mut a = [0u16; N];
    for (i, c) in s.encode_utf16().take(N - 1).enumerate() {
        a[i] = c;
    }
    a
}

fn nid(sh: &Shared, hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: HICON(sh.icons[sh.badge.load(Ordering::SeqCst) as usize] as *mut _),
        szTip: wide("NaviMusic Desktop"),
        ..Default::default()
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(sh) = SH.get() else {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    };
    match msg {
        WM_TRAY => {
            let ev = (lp.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                (sh.cb)(Ev::Show);
            } else if ev == WM_RBUTTONUP {
                unsafe {
                    if let Ok(m) = CreatePopupMenu() {
                        let _ =
                            AppendMenuW(m, MF_STRING, 1, &HSTRING::from("Mở NaviMusic Desktop"));
                        let _ = AppendMenuW(m, MF_STRING, 2, &HSTRING::from("Thoát"));
                        let mut p = POINT::default();
                        let _ = GetCursorPos(&mut p);
                        let _ = SetForegroundWindow(hwnd);
                        let r = TrackPopupMenu(
                            m,
                            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                            p.x,
                            p.y,
                            None,
                            hwnd,
                            None,
                        );
                        let _ = DestroyMenu(m);
                        match r.0 {
                            1 => (sh.cb)(Ev::Show),
                            2 => (sh.cb)(Ev::Quit),
                            _ => {}
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_UPDATE => {
            let mut n = nid(sh, hwnd);
            if let Some((t, x)) = sh.balloon.lock().unwrap().take() {
                n.uFlags |= NIF_INFO;
                n.szInfoTitle = wide(&t);
                n.szInfo = wide(&x);
                n.dwInfoFlags = NIIF_INFO;
                n.Anonymous.uTimeout = 6000;
            }
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
            }
            LRESULT(0)
        }
        WM_REMOVE => {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid(sh, hwnd));
            }
            LRESULT(0)
        }
        m if m == sh.taskbar_created && m != 0 => {
            // Explorer khoi dong lai: them lai bieu tuong
            unsafe {
                let _ = Shell_NotifyIconW(NIM_ADD, &nid(sh, hwnd));
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Tao bieu tuong khay tren luong rieng. `cb` duoc goi tu luong khay.
pub fn start(cb: impl Fn(Ev) + Send + Sync + 'static) {
    let tc = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let icons = [make_icon(&icon_rgba(false)), make_icon(&icon_rgba(true))];
    if SH
        .set(Shared {
            hwnd: AtomicIsize::new(0),
            badge: AtomicBool::new(false),
            balloon: Mutex::new(None),
            icons,
            cb: Box::new(cb),
            taskbar_created: tc,
        })
        .is_err()
    {
        return;
    }
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(|| unsafe {
            let inst = GetModuleHandleW(None).ok();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: inst.map(|h| h.into()).unwrap_or_default(),
                lpszClassName: w!("NaviMusicTray"),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("NaviMusicTray"),
                w!("NaviMusicTray"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                wc.hInstance.into(),
                None,
            ) else {
                return;
            };
            let sh = SH.get().unwrap();
            sh.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
            let _ = Shell_NotifyIconW(NIM_ADD, &nid(sh, hwnd));
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        })
        .ok();
}

fn post(msg: u32) {
    if let Some(sh) = SH.get() {
        let h = sh.hwnd.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn set_badge(on: bool) {
    if let Some(sh) = SH.get()
        && sh.badge.swap(on, Ordering::SeqCst) != on
    {
        post(WM_UPDATE);
    }
}

pub fn balloon(title: &str, text: &str) {
    if let Some(sh) = SH.get() {
        *sh.balloon.lock().unwrap() = Some((title.into(), text.into()));
        post(WM_UPDATE);
    }
}

pub fn remove() {
    post(WM_REMOVE);
    std::thread::sleep(std::time::Duration::from_millis(100));
}
