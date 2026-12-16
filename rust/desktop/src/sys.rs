//! Windows that cho bo nao (Env): bai dang phat (GSMTC), am luong, CPU/RAM/pin, anh nen, dong ho.

use crate::net;
use navimusic_core::desk::{Env, MediaCmd, NowPlaying};
use navimusic_core::lyrics::Http;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

thread_local!(static COM_DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn com_init_mode(mode: windows::Win32::System::Com::COINIT) {
    COM_DONE.with(|d| {
        if !d.get() {
            unsafe {
                let _ = CoInitializeEx(None, mode);
            }
            d.set(true);
        }
    });
}

/// Moi luong nen dung COM/WinRT goi mot lan (MTA; khong sao neu da khoi tao).
pub fn com_init() {
    com_init_mode(COINIT_MULTITHREADED);
}

/// Luong chinh (cua so) phai la STA: winit goi OleInitialize, se loi neu luong da la MTA.
pub fn com_init_ui() {
    com_init_mode(windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
}

pub fn mono_ms() -> i64 {
    START.elapsed().as_millis() as i64
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 100 ns tu 1601 (DateTime cua WinRT) -> ms Unix.
fn winrt_to_unix_ms(t: i64) -> i64 {
    (t - 116_444_736_000_000_000) / 10_000
}

pub struct Sys {
    mgr: Mutex<Option<Manager>>,
    thumb: Mutex<(String, Option<Vec<u8>>)>,
    cpu_prev: Mutex<(u64, u64)>,
}

impl Sys {
    pub fn new() -> Sys {
        Sys {
            mgr: Mutex::new(None),
            thumb: Mutex::new((String::new(), None)),
            cpu_prev: Mutex::new((0, 0)),
        }
    }

    fn session(&self) -> Option<Session> {
        com_init();
        let mut m = self.mgr.lock().unwrap();
        if m.is_none() {
            match Manager::RequestAsync().and_then(|op| op.join()) {
                Ok(x) => *m = Some(x),
                Err(e) => {
                    navimusic_core::log::add(
                        "NHẠC",
                        &format!(
                            "Không mở được bộ điều khiển media của Windows: {}",
                            e.message()
                        ),
                    );
                    return None;
                }
            }
        }
        m.as_ref()?.GetCurrentSession().ok()
    }

    fn read_thumb(
        s: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    ) -> Option<Vec<u8>> {
        let r = s.Thumbnail().ok()?;
        let st = r.OpenReadAsync().ok()?.join().ok()?;
        let size = st.Size().ok()? as u32;
        if size == 0 || size > 20 << 20 {
            return None;
        }
        let rd = DataReader::CreateDataReader(&st).ok()?;
        let n = rd.LoadAsync(size).ok()?.join().ok()?;
        let mut b = vec![0u8; n as usize];
        rd.ReadBytes(&mut b).ok()?;
        Some(b)
    }
}

impl Default for Sys {
    fn default() -> Self {
        Sys::new()
    }
}

fn tap(vk: u8) {
    unsafe {
        keybd_event(vk, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
    }
}

fn endpoint() -> Option<IAudioEndpointVolume> {
    com_init();
    unsafe {
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let d = en.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

pub fn vol_get() -> i32 {
    endpoint()
        .and_then(|e| unsafe { e.GetMasterVolumeLevelScalar().ok() })
        .map(|v| (v * 100.0).round() as i32)
        .unwrap_or(-1)
}

pub fn vol_set(pct: i32) -> i32 {
    let Some(e) = endpoint() else { return -1 };
    let p = pct.clamp(0, 100);
    unsafe {
        let _ = e.SetMasterVolumeLevelScalar(p as f32 / 100.0, std::ptr::null());
        if p > 0 {
            let _ = e.SetMute(false, std::ptr::null());
        }
        e.GetMasterVolumeLevelScalar()
            .map(|v| (v * 100.0).round() as i32)
            .unwrap_or(-1)
    }
}

pub fn battery() -> (i32, bool) {
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) }.is_err() {
        return (-1, false);
    }
    // 128 = khong co pin, 255 = khong ro %
    if p.BatteryFlag & 128 != 0 || p.BatteryLifePercent > 100 {
        return (-1, false);
    }
    (p.BatteryLifePercent as i32, p.ACLineStatus == 1)
}

pub fn ram() -> i32 {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        m.dwMemoryLoad as i32
    } else {
        -1
    }
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

pub fn wallpaper() -> Option<String> {
    let mut buf = [0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        if !s.is_empty() && Path::new(&s).is_file() {
            return Some(s);
        }
    }
    let t = Path::new(&std::env::var("APPDATA").ok()?)
        .join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    t.is_file().then(|| t.to_string_lossy().into_owned())
}

/// (giay Unix, lech mui gio phut) theo gio Windows.
pub fn local_clock() -> (i64, i32) {
    let now = chrono::Local::now();
    (now.timestamp(), now.offset().local_minus_utc() / 60)
}

impl Env for Sys {
    fn now_ms(&self) -> i64 {
        mono_ms()
    }

    fn local_clock(&self) -> (i64, i32) {
        local_clock()
    }

    fn media_poll(&self) -> NowPlaying {
        let mut n = NowPlaying {
            pos_at: mono_ms(),
            ..Default::default()
        };
        let Some(s) = self.session() else { return n };
        let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()) else {
            return n;
        };
        n.title = p.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
        n.artist = p.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
        n.album = p
            .AlbumTitle()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        if n.artist.is_empty() {
            n.artist = p
                .AlbumArtist()
                .map(|h| h.to_string_lossy())
                .unwrap_or_default();
        }
        n.app = s
            .SourceAppUserModelId()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        n.playing = s
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .map(|st| st == Status::Playing)
            .unwrap_or(false);
        if let Ok(t) = s.GetTimelineProperties() {
            n.pos_ms = t.Position().map(|d| d.duration / 10_000).unwrap_or(0);
            let st = t.StartTime().map(|d| d.duration).unwrap_or(0);
            let en = t.EndTime().map(|d| d.duration).unwrap_or(0);
            n.dur_ms = ((en - st) / 10_000).max(0);
            if let Ok(lu) = t.LastUpdatedTime() {
                let lu = winrt_to_unix_ms(lu.universal_time);
                // nam < 2000 = khong co thoi diem; tuong lai thi lay bay gio (giong ban C#)
                if lu >= 946_684_800_000 {
                    let ago = (unix_ms() - lu).max(0);
                    n.pos_at = mono_ms() - ago;
                }
            }
        }
        let key = n.key();
        let mut th = self.thumb.lock().unwrap();
        if th.0 != key {
            let b = Sys::read_thumb(&p);
            *th = (key, b);
        }
        n
    }

    fn media_thumb(&self, key: &str) -> Option<Vec<u8>> {
        let th = self.thumb.lock().unwrap();
        if th.0 == key { th.1.clone() } else { None }
    }

    fn media_cmd(&self, c: MediaCmd) {
        let ok = match self.session() {
            Some(s) => match c {
                MediaCmd::PlayPause => s.TryTogglePlayPauseAsync().and_then(|o| o.join()).is_ok(),
                MediaCmd::Next => s.TrySkipNextAsync().and_then(|o| o.join()).is_ok(),
                MediaCmd::Prev => s.TrySkipPreviousAsync().and_then(|o| o.join()).is_ok(),
            },
            None => false,
        };
        if !ok {
            tap(match c {
                MediaCmd::PlayPause => 0xB3,
                MediaCmd::Next => 0xB0,
                MediaCmd::Prev => 0xB1,
            });
        }
    }

    fn vol_get(&self) -> i32 {
        vol_get()
    }

    fn vol_step(&self, steps: i32) -> i32 {
        let v = vol_get();
        if v < 0 { -1 } else { vol_set(v + steps * 4) }
    }

    fn cpu(&self) -> i32 {
        let (mut i, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        if unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.is_err() {
            return -1;
        }
        // thoi gian kernel da gom ca idle
        let (idle, total) = (ft(i), ft(k) + ft(u));
        let mut p = self.cpu_prev.lock().unwrap();
        let (di, dt) = (idle.wrapping_sub(p.0), total.wrapping_sub(p.1));
        *p = (idle, total);
        if dt == 0 || di > dt {
            return 0;
        }
        (100.0 * (dt - di) as f64 / dt as f64).round() as i32
    }

    fn ram(&self) -> i32 {
        ram()
    }

    fn battery(&self) -> (i32, bool) {
        battery()
    }

    fn wallpaper(&self) -> Option<String> {
        wallpaper()
    }

    fn http(&self) -> Arc<dyn Http> {
        Arc::new(net::LyricsHttp)
    }

    fn fetch_bytes(&self, url: &str) -> Option<Vec<u8>> {
        net::image(url)
    }

    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(move || {
            com_init();
            job()
        });
    }
}

/// Duong dan exe cua tien trinh dang chay co ten `exe_name` (vd "ytm-rs.exe").
pub fn running_exe(exe_name: &str) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(exe_name)
                && let Ok(h) =
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID)
            {
                let mut buf = [0u16; 1024];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_WIN32,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                {
                    found = Some(String::from_utf16_lossy(&buf[..len as usize]));
                }
                let _ = CloseHandle(h);
                if found.is_some() {
                    break;
                }
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found.filter(|p| Path::new(p).is_file())
    }
}
