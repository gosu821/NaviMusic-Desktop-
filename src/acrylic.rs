//! See-through window: Windows blurs the desktop behind the window (acrylic) and the app paints glass
//! panels on top. Needs a transparent window, a DX12 swapchain on a DirectComposition visual (set in
//! main.rs) and a backdrop on the window (this file).

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

/// True when the window is transparent and the app must not paint an opaque background.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_on(v: bool) {
    ON.store(v, Ordering::Relaxed);
}

/// Turn on the blur behind the window. Windows 11 (22H2 and later): system backdrop "acrylic".
/// Windows 10 and older builds: the acrylic accent of the window composition. Returns what was used.
#[cfg(windows)]
pub fn apply(hwnd: isize, dark: bool) -> &'static str {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
    use windows::Win32::UI::Controls::MARGINS;

    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let d: i32 = dark as i32;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const i32 as *const core::ffi::c_void, 4);
        let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = DwmExtendFrameIntoClientArea(h, &m);
        let t = DWMSBT_TRANSIENTWINDOW.0;
        if DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &t as *const i32 as *const core::ffi::c_void, 4).is_ok() {
            return "Windows 11 acrylic";
        }
    }
    if accent(h, dark) { "Windows 10 acrylic" } else { "không bật được" }
}

#[cfg(not(windows))]
pub fn apply(_hwnd: isize, _dark: bool) -> &'static str {
    "không hỗ trợ"
}

/// SetWindowCompositionAttribute (user32, not documented): ACCENT_ENABLE_ACRYLICBLURBEHIND.
#[cfg(windows)]
fn accent(h: windows::Win32::Foundation::HWND, dark: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{s, w};

    #[repr(C)]
    struct AccentPolicy {
        state: i32,
        flags: i32,
        gradient: u32,
        animation: i32,
    }
    #[repr(C)]
    struct Data {
        attrib: i32,
        data: *mut core::ffi::c_void,
        size: usize,
    }
    type SetWca = unsafe extern "system" fn(HWND, *mut Data) -> i32;
    unsafe {
        let Ok(m) = GetModuleHandleW(w!("user32.dll")) else { return false };
        let Some(f) = GetProcAddress(m, s!("SetWindowCompositionAttribute")) else { return false };
        let f: SetWca = core::mem::transmute(f);
        // gradient colour is AABBGGRR
        let mut p = AccentPolicy { state: 4, flags: 2, gradient: if dark { 0xB8101010 } else { 0x99F2F2F2 }, animation: 0 };
        let mut d = Data { attrib: 19, data: &mut p as *mut AccentPolicy as *mut core::ffi::c_void, size: core::mem::size_of::<AccentPolicy>() };
        f(h, &mut d) != 0
    }
}
