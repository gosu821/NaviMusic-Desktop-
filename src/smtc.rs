//! Windows media controls for this app's player: media keys on the keyboard, the volume flyout and the
//! lock screen show the song and control play / pause / next / previous.

use crate::player::music::Music;
use std::sync::Arc;

#[cfg(windows)]
pub fn start(hwnd: isize, music: Arc<Music>) -> Result<(), String> {
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls as Smtc, SystemMediaTransportControlsButton as Btn,
        SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
    };
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::core::HSTRING;

    let e = |x: windows::core::Error| x.to_string();
    let interop = windows::core::factory::<Smtc, ISystemMediaTransportControlsInterop>().map_err(e)?;
    let c: Smtc = unsafe { interop.GetForWindow(HWND(hwnd as *mut _)) }.map_err(e)?;
    c.SetIsEnabled(true).map_err(e)?;
    c.SetIsPlayEnabled(true).map_err(e)?;
    c.SetIsPauseEnabled(true).map_err(e)?;
    c.SetIsNextEnabled(true).map_err(e)?;
    c.SetIsPreviousEnabled(true).map_err(e)?;
    let m = music.clone();
    c.ButtonPressed(&TypedEventHandler::<Smtc, Pressed>::new(move |_, a| {
        if let Some(a) = a.as_ref() {
            match a.Button()? {
                Btn::Play => m.play(),
                Btn::Pause => m.pause(),
                Btn::Next => m.next(),
                Btn::Previous => m.prev(),
                _ => {}
            }
        }
        Ok(())
    }))
    .map_err(e)?;
    // keep the shown song and state in step with the player
    std::thread::Builder::new()
        .name("smtc".into())
        .spawn(move || {
            let mut last_key = String::new();
            let mut last_state = -1;
            loop {
                let n = music.now();
                let key = n.song.as_ref().map(|s| s.id.clone()).unwrap_or_default();
                if key != last_key {
                    last_key = key;
                    if let Ok(d) = c.DisplayUpdater() {
                        let _ = d.ClearAll();
                        if let Some(s) = &n.song {
                            let _ = d.SetType(MediaPlaybackType::Music);
                            if let Ok(p) = d.MusicProperties() {
                                let _ = p.SetTitle(&HSTRING::from(s.title.as_str()));
                                let _ = p.SetArtist(&HSTRING::from(s.artist_text()));
                                let _ = p.SetAlbumTitle(&HSTRING::from(s.album.as_ref().map(|a| a.name.as_str()).unwrap_or("")));
                            }
                            let url = crate::img::big_thumb(&s.thumb, 300);
                            if !url.is_empty()
                                && let Ok(u) = Uri::CreateUri(&HSTRING::from(url))
                                && let Ok(r) = RandomAccessStreamReference::CreateFromUri(&u)
                            {
                                let _ = d.SetThumbnail(&r);
                            }
                        }
                        let _ = d.Update();
                    }
                }
                let state = if n.song.is_none() { 0 } else if n.playing { 1 } else { 2 };
                if state != last_state {
                    last_state = state;
                    let _ = c.SetPlaybackStatus(match state {
                        1 => MediaPlaybackStatus::Playing,
                        2 => MediaPlaybackStatus::Paused,
                        _ => MediaPlaybackStatus::Stopped,
                    });
                }
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
pub fn start(_hwnd: isize, _music: Arc<Music>) -> Result<(), String> {
    Ok(())
}
