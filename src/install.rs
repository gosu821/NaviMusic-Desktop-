//! Self install (copy to %LOCALAPPDATA%\Programs\NaviMusic Desktop, Desktop and Start Menu shortcuts),
//! start with Windows, one instance only (a second start shows the window of the first).

use std::path::PathBuf;

pub fn dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Programs").join("NaviMusic Desktop")
}

pub fn exe() -> PathBuf {
    dir().join("NaviMusicDesktop.exe")
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    let n = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    n(a) == n(b)
}

pub fn is_installed() -> bool {
    std::env::current_exe().map(|c| same(&c, &exe())).unwrap_or(false)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface, w};

    fn desktop_lnk() -> Option<PathBuf> {
        dirs::desktop_dir().map(|d| d.join("NaviMusic Desktop.lnk"))
    }
    fn start_lnk() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("Microsoft\\Windows\\Start Menu\\Programs\\NaviMusic Desktop.lnk"))
    }

    fn make(lnk: &std::path::Path) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
            let exe = HSTRING::from(super::exe().as_os_str());
            sl.SetPath(&exe).map_err(|e| e.to_string())?;
            sl.SetWorkingDirectory(&HSTRING::from(super::dir().as_os_str())).map_err(|e| e.to_string())?;
            sl.SetIconLocation(&exe, 0).map_err(|e| e.to_string())?;
            sl.SetDescription(w!("NaviMusic Desktop")).map_err(|e| e.to_string())?;
            let pf: IPersistFile = sl.cast().map_err(|e| e.to_string())?;
            pf.Save(&HSTRING::from(lnk.as_os_str()), true).map_err(|e| e.to_string())
        }
    }

    pub fn shortcuts() {
        for l in [desktop_lnk(), start_lnk()].into_iter().flatten() {
            if let Err(e) = make(&l) {
                crate::log::add("CÀI ĐẶT", &format!("Không tạo được lối tắt: {e}"));
            }
        }
    }

    /// First run from Downloads: copy into Programs, make shortcuts, start the installed copy.
    /// Returns true when this copy should exit.
    pub fn run(args: &[String]) -> bool {
        if is_installed() {
            if start_lnk().is_some_and(|l| !l.exists()) {
                shortcuts();
            }
            return false;
        }
        let Ok(cur) = std::env::current_exe() else { return false };
        if let Err(e) = std::fs::create_dir_all(dir()).and_then(|_| std::fs::copy(&cur, exe())) {
            crate::log::add("CÀI ĐẶT", &format!("Không chép được vào {}: {e}", dir().display()));
            return false;
        }
        shortcuts();
        std::process::Command::new(exe()).args(args).current_dir(dir()).spawn().is_ok()
    }

    pub fn auto_start(on: bool) {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        unsafe {
            if on {
                let v = format!("\"{}\" --tray", std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
                let wide: Vec<u16> = v.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, w!("NaviMusicDesktop"), REG_SZ.0, Some(wide.as_ptr() as *const _), (wide.len() * 2) as u32);
            } else {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, w!("NaviMusicDesktop"));
            }
        }
    }

    /// true when this is the only running copy. Otherwise signals the first copy to show its window.
    pub fn single(show: impl Fn() + Send + 'static) -> bool {
        unsafe {
            let m = CreateMutexW(None, true, w!("NaviMusicDesktop.rs.single"));
            if m.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, w!("NaviMusicDesktop.rs.show")) {
                    let _ = SetEvent(e);
                }
                return false;
            }
            std::mem::forget(m);
            if let Ok(ev) = CreateEventW(None, false, false, w!("NaviMusicDesktop.rs.show")) {
                let raw = ev.0 as usize;
                std::thread::spawn(move || {
                    let h = HANDLE(raw as *mut _);
                    loop {
                        WaitForSingleObject(h, INFINITE);
                        show();
                    }
                });
            }
            true
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn shortcuts() {}
    pub fn run(_args: &[String]) -> bool {
        false
    }
    pub fn auto_start(_on: bool) {}
    pub fn single(_show: impl Fn() + Send + 'static) -> bool {
        true
    }
}

pub use imp::*;
