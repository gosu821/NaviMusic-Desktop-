//! Windows bits: other players (system media controls), master volume, CPU / RAM / battery, wallpaper.
//! Other systems get stubs so the rest of the app builds and tests anywhere.

/// A song playing in another app (Spotify, a browser...), read from Windows media controls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtherPlayer {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub pos_ms: i64,
    pub dur_ms: i64,
    /// When `pos_ms` was measured.
    pub pos_at: Option<std::time::Instant>,
}

impl OtherPlayer {
    pub fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
    pub fn pos_now(&self) -> i64 {
        match (self.playing, self.pos_at) {
            (true, Some(t)) => self.pos_ms + t.elapsed().as_millis() as i64,
            _ => self.pos_ms,
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::OtherPlayer;
    use std::time::Instant;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

    /// Reads the current session of Windows media controls (call from one worker thread).
    pub struct Watcher {
        mgr: Option<Manager>,
        thumb_key: String,
        thumb: Option<Vec<u8>>,
    }

    impl Default for Watcher {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Watcher {
        pub fn new() -> Self {
            let mgr = Manager::RequestAsync().and_then(|op| op.join()).ok();
            Watcher { mgr, thumb_key: String::new(), thumb: None }
        }

        fn session(&self) -> Option<Session> {
            self.mgr.as_ref()?.GetCurrentSession().ok()
        }

        pub fn poll(&mut self) -> OtherPlayer {
            let mut n = OtherPlayer::default();
            let Some(s) = self.session() else { return n };
            let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()) else { return n };
            n.title = p.Title().map(|h| h.to_string()).unwrap_or_default();
            n.artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
            if n.artist.is_empty() {
                n.artist = p.AlbumArtist().map(|h| h.to_string()).unwrap_or_default();
            }
            n.album = p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
            n.app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            n.playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false);
            if let Ok(t) = s.GetTimelineProperties() {
                let pos = t.Position().map(|x| x.Duration / 10_000).unwrap_or(0);
                let st = t.StartTime().map(|x| x.Duration).unwrap_or(0);
                let en = t.EndTime().map(|x| x.Duration).unwrap_or(0);
                n.pos_ms = pos;
                n.dur_ms = (en - st) / 10_000;
                // LastUpdatedTime: 100 ns since 1601 (UTC)
                let upd = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
                let now = filetime_now();
                let age_ms = if upd > 0 && now > upd { ((now - upd) / 10_000).min(10 * 60_000) } else { 0 };
                n.pos_at = Instant::now().checked_sub(std::time::Duration::from_millis(age_ms as u64));
            }
            if n.key() != self.thumb_key {
                self.thumb = p.Thumbnail().ok().and_then(|r| read_stream(&r));
                if self.thumb.is_some() || n.title.is_empty() {
                    self.thumb_key = n.key();
                }
            }
            n
        }

        pub fn thumb(&self, key: &str) -> Option<Vec<u8>> {
            if key == self.thumb_key { self.thumb.clone() } else { None }
        }

        pub fn toggle(&self) {
            match self.session() {
                Some(s) => drop(s.TryTogglePlayPauseAsync().and_then(|o| o.join())),
                None => tap(0xB3),
            }
        }
        pub fn next(&self) {
            match self.session() {
                Some(s) => drop(s.TrySkipNextAsync().and_then(|o| o.join())),
                None => tap(0xB0),
            }
        }
        pub fn prev(&self) {
            match self.session() {
                Some(s) => drop(s.TrySkipPreviousAsync().and_then(|o| o.join())),
                None => tap(0xB1),
            }
        }
    }

    fn read_stream(r: &windows::Storage::Streams::IRandomAccessStreamReference) -> Option<Vec<u8>> {
        let st = r.OpenReadAsync().ok()?.join().ok()?;
        let size = st.Size().ok()? as u32;
        if size == 0 || size > 20 << 20 {
            return None;
        }
        let buf = Buffer::Create(size).ok()?;
        let ib = st.ReadAsync(&buf, size, InputStreamOptions::None).ok()?.join().ok()?;
        let n = ib.Length().ok()? as usize;
        let dr = DataReader::FromBuffer(&ib).ok()?;
        let mut v = vec![0u8; n];
        dr.ReadBytes(&mut v).ok()?;
        Some(v)
    }

    fn filetime_now() -> i64 {
        // 100 ns ticks between 1601-01-01 and 1970-01-01
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as i64 / 100).unwrap_or(0);
        unix + 116_444_736_000_000_000
    }

    fn tap(vk: u8) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, keybd_event};
        unsafe {
            keybd_event(vk, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn com_init() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn endpoint() -> Option<IAudioEndpointVolume> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let d = en.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
        }
    }

    /// Master volume 0..100 (-1 on error).
    pub fn volume_get() -> i32 {
        endpoint().and_then(|e| unsafe { e.GetMasterVolumeLevelScalar().ok() }).map(|v| (v * 100.0).round() as i32).unwrap_or(-1)
    }

    pub fn volume_set(pct: i32) -> i32 {
        let Some(e) = endpoint() else { return -1 };
        unsafe {
            let _ = e.SetMasterVolumeLevelScalar(pct.clamp(0, 100) as f32 / 100.0, std::ptr::null());
            if pct > 0 {
                let _ = e.SetMute(false, std::ptr::null());
            }
            e.GetMasterVolumeLevelScalar().map(|v| (v * 100.0).round() as i32).unwrap_or(-1)
        }
    }

    static PREV: parking_lot::Mutex<(u64, u64)> = parking_lot::Mutex::new((0, 0));

    fn ft(f: FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    pub fn cpu() -> i32 {
        use windows::Win32::System::Threading::GetSystemTimes;
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.is_err() {
            return -1;
        }
        let idle = ft(i);
        let total = ft(k) + ft(u); // kernel time includes idle
        let mut p = PREV.lock();
        let (di, dt) = (idle.wrapping_sub(p.0), total.wrapping_sub(p.1));
        *p = (idle, total);
        if dt == 0 || di > dt {
            return 0;
        }
        (100.0 * (dt - di) as f64 / dt as f64).round() as i32
    }

    pub fn ram() -> i32 {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.dwMemoryLoad as i32 } else { -1 }
    }

    /// (percent, -1 = no battery; charging)
    pub fn battery() -> (i32, bool) {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut s) }.is_err() || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
            return (-1, false);
        }
        (s.BatteryLifePercent as i32, s.ACLineStatus == 1)
    }

    /// Path of the current Windows wallpaper ("" if none).
    pub fn wallpaper() -> String {
        use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
        let mut buf = [0u16; 520];
        let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok();
        if ok {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let p = String::from_utf16_lossy(&buf[..n]);
            if !p.is_empty() && std::path::Path::new(&p).exists() {
                return p;
            }
        }
        let t = dirs::config_dir().map(|d| d.join("Microsoft\\Windows\\Themes\\TranscodedWallpaper"));
        match t {
            Some(t) if t.exists() => t.to_string_lossy().into_owned(),
            _ => String::new(),
        }
    }

    /// Apps use dark mode (AppsUseLightTheme = 0).
    pub fn system_dark() -> bool {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
        use windows::core::w;
        let mut v: u32 = 1;
        let mut n = 4u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut v as *mut u32 as *mut _),
                Some(&mut n),
            )
        };
        r.is_ok() && v == 0
    }
}

#[cfg(not(windows))]
mod imp {
    use super::OtherPlayer;
    pub struct Watcher;
    impl Default for Watcher {
        fn default() -> Self {
            Self::new()
        }
    }
    impl Watcher {
        pub fn new() -> Self {
            Watcher
        }
        pub fn poll(&mut self) -> OtherPlayer {
            OtherPlayer::default()
        }
        pub fn thumb(&self, _key: &str) -> Option<Vec<u8>> {
            None
        }
        pub fn toggle(&self) {}
        pub fn next(&self) {}
        pub fn prev(&self) {}
    }
    pub fn com_init() {}
    pub fn volume_get() -> i32 {
        -1
    }
    pub fn volume_set(_pct: i32) -> i32 {
        -1
    }
    pub fn cpu() -> i32 {
        -1
    }
    pub fn ram() -> i32 {
        -1
    }
    pub fn battery() -> (i32, bool) {
        (-1, false)
    }
    pub fn wallpaper() -> String {
        String::new()
    }
    pub fn system_dark() -> bool {
        true
    }
}

pub use imp::*;

/// Volume step like the C# app: 4 % per step.
pub fn volume_step(steps: i32) -> i32 {
    let v = volume_get();
    if v < 0 { -1 } else { volume_set(v + steps * 4) }
}
