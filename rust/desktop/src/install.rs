//! Tu cai vao %LOCALAPPDATA%\Programs\NaviMusic Desktop (khong can admin), loi tat, tu khoi dong,
//! chay 1 ban duy nhat, nhat ky loi, che do toi cua Windows. Giong ban C#.

use crate::sys::com_init;
use navimusic_core::log;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

pub fn settings_dir() -> PathBuf {
    let d = Path::new(&std::env::var("APPDATA").unwrap_or_else(|_| ".".into()))
        .join("NaviMusicDesktop");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn dir() -> PathBuf {
    Path::new(&std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
        .join("Programs")
        .join("NaviMusic Desktop")
}

pub fn exe() -> PathBuf {
    dir().join("NaviMusicDesktop.exe")
}

pub fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        std::fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
    };
    n(a) == n(b)
}

pub fn is_installed() -> bool {
    same(&current_exe(), &exe())
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn desktop_lnk() -> Option<PathBuf> {
    known(&FOLDERID_Desktop).map(|d| d.join("NaviMusic Desktop.lnk"))
}
fn start_lnk() -> Option<PathBuf> {
    known(&FOLDERID_Programs).map(|d| d.join("NaviMusic Desktop.lnk"))
}

/// true = da chep sang ban cai va mo no (ban nay can thoat).
pub fn run(args: &[String]) -> bool {
    com_init();
    if is_installed() {
        if !start_lnk().map(|p| p.is_file()).unwrap_or(true) {
            shortcuts();
        }
        return false;
    }
    let d = dir();
    if let Err(e) =
        std::fs::create_dir_all(&d).and_then(|_| std::fs::copy(current_exe(), exe()).map(|_| ()))
    {
        log::add(
            "CÀI ĐẶT",
            &format!("Không chép được vào {}: {e}", d.display()),
        );
        return false;
    }
    shortcuts();
    Command::new(exe())
        .current_dir(&d)
        .args(args)
        .spawn()
        .is_ok()
}

fn shortcuts() {
    for l in [desktop_lnk(), start_lnk()].into_iter().flatten() {
        if let Err(e) = make_lnk(&l) {
            log::add(
                "CÀI ĐẶT",
                &format!("Không tạo được lối tắt: {}", e.message()),
            );
        }
    }
}

fn make_lnk(lnk: &Path) -> windows::core::Result<()> {
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let exe = HSTRING::from(exe().as_os_str());
        sl.SetPath(&exe)?;
        sl.SetWorkingDirectory(&HSTRING::from(dir().as_os_str()))?;
        sl.SetIconLocation(&exe, 0)?;
        sl.SetDescription(&HSTRING::from("NaviMusic Desktop"))?;
        sl.cast::<IPersistFile>()?
            .Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn autostart(on: bool) {
    let r = (|| -> std::io::Result<()> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        if on {
            k.set_value(
                "NaviMusicDesktop",
                &format!("\"{}\" --tray", current_exe().display()),
            )
        } else {
            match k.delete_value("NaviMusicDesktop") {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                x => x,
            }
        }
    })();
    if let Err(e) = r {
        log::add("APP", &format!("Không đặt được tự khởi động: {e}"));
    }
}

/// Windows dang o che do toi (cho ung dung).
pub fn system_dark() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_READ,
        )
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(true)
}

/// Giu ban duy nhat. None = da co ban khac dang chay (da bao no hien cua so).
pub struct Single(#[allow(dead_code)] HANDLE);
unsafe impl Send for Single {}

pub fn single() -> Option<Single> {
    unsafe {
        let h = CreateMutexW(None, true, &HSTRING::from("NaviMusicDesktop.single")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(e) = OpenEventW(
                EVENT_MODIFY_STATE,
                false,
                &HSTRING::from("NaviMusicDesktop.show"),
            ) {
                let _ = SetEvent(e);
                let _ = CloseHandle(e);
            }
            let _ = CloseHandle(h);
            return None;
        }
        Some(Single(h))
    }
}

/// Goi `show` moi khi ban thu hai duoc mo.
pub fn listen_show(show: impl Fn() + Send + 'static) {
    let Ok(ev) =
        (unsafe { CreateEventW(None, false, false, &HSTRING::from("NaviMusicDesktop.show")) })
    else {
        return;
    };
    let ev = ev.0 as usize;
    std::thread::spawn(move || {
        loop {
            unsafe { WaitForSingleObject(HANDLE(ev as *mut _), INFINITE) };
            show();
        }
    });
}

/// Ghi loi vao crash.log trong thu muc cai dat.
pub fn crash(msg: &str) {
    use std::io::Write;
    let t = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(settings_dir().join("crash.log"))
    {
        let _ = write!(f, "{t}  {msg}\r\n\r\n");
    }
    log::add("LỖI", msg);
}
