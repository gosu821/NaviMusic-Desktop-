//! The music player the UI and the ESP32 talk to: queue + YouTube Music + yt-dlp + audio output.
//! Slow work (network, yt-dlp) runs on worker threads; the UI only reads snapshots.

use super::engine::{Cmd, Engine};
use super::queue::{Queue, Repeat};
use super::resolve::{StreamInfo, Tools};
use super::stream::{Buffered, HttpFetch};
use crate::core::lrc::LrcLine;
use crate::log;
use crate::ytm::api::Api;
use crate::ytm::model::{Endpoint, Song};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// What is playing, for the UI and the ESP32.
#[derive(Clone, Debug, Default)]
pub struct Now {
    pub song: Option<Song>,
    pub next: Option<Song>,
    pub playing: bool,
    pub loading: bool,
    pub pos_ms: u64,
    pub dur_ms: u64,
    pub status: String,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct LyricsView {
    pub key: String,
    pub synced: Option<Vec<LrcLine>>,
    pub plain: Option<String>,
    pub source: String,
    pub busy: bool,
}

#[derive(Default)]
struct Cur {
    load_id: u64,
    song_key: String,
    loading: bool,
    status: String,
    error: String,
    /// Song length from the stream (yt-dlp) when the list did not give one.
    stream_dur: u64,
    /// Position to restore after re-opening an expired stream.
    started_at: Option<Instant>,
    fails: u32,
    /// Songs skipped in a row because they could not be opened (stop after 3).
    skips: u32,
    want_play: bool,
    /// Restored session: start this song at this position on the first play.
    resume: Option<(String, u64)>,
}

/// Queue and position kept between runs.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Session {
    items: Vec<Song>,
    cur: usize,
    pos_ms: u64,
}

fn session_file() -> std::path::PathBuf {
    crate::settings::dir().join("session.json")
}

pub struct Music {
    pub api: Arc<Api>,
    pub tools: Arc<Tools>,
    engine: Engine,
    pub q: Mutex<Queue>,
    cur: Mutex<Cur>,
    pub lyrics: Mutex<LyricsView>,
    volume: Mutex<f32>,
    pub autoplay: AtomicBool,
    filling: AtomicBool,
    load_seq: AtomicU64,
    /// Changes whenever the queue changes (UI redraw, ESP32 next line).
    pub qver: AtomicU64,
    ticks: AtomicU64,
}

impl Music {
    pub fn new(api: Arc<Api>, tools: Arc<Tools>, volume: f32, autoplay: bool) -> Arc<Music> {
        let m = Arc::new(Music {
            api,
            tools,
            engine: Engine::start(),
            q: Mutex::new(Queue::default()),
            cur: Mutex::new(Cur::default()),
            lyrics: Mutex::new(LyricsView::default()),
            volume: Mutex::new(volume),
            autoplay: AtomicBool::new(autoplay),
            filling: AtomicBool::new(false),
            load_seq: AtomicU64::new(0),
            qver: AtomicU64::new(0),
            ticks: AtomicU64::new(0),
        });
        m.engine.send(Cmd::Volume(volume));
        let w = Arc::downgrade(&m);
        std::thread::Builder::new()
            .name("music-watch".into())
            .spawn(move || {
                while let Some(m) = w.upgrade() {
                    m.tick();
                    drop(m);
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
            .ok();
        m
    }

    fn bump(&self) {
        self.qver.fetch_add(1, Ordering::Relaxed);
    }

    pub fn now(&self) -> Now {
        let q = self.q.lock();
        let e = self.engine.state();
        let c = self.cur.lock();
        let song = q.current().cloned();
        let dur = song.as_ref().map(|s| s.duration_s as u64 * 1000).filter(|&d| d > 0).unwrap_or(if c.stream_dur > 0 { c.stream_dur } else { e.dur_ms });
        Now {
            next: q.upcoming().cloned(),
            playing: if c.loading || e.loading { c.want_play } else { e.playing },
            loading: c.loading || e.loading,
            pos_ms: if e.loaded { e.pos_ms } else { 0 },
            dur_ms: dur,
            status: c.status.clone(),
            error: c.error.clone(),
            song,
        }
    }

    /// Save the queue and position (on exit and every half minute).
    pub fn save_session(&self) {
        let (items, cur) = {
            let q = self.q.lock();
            (q.items.iter().map(|e| e.song.clone()).collect::<Vec<_>>(), q.cur.unwrap_or(0))
        };
        let pos_ms = self.engine.state().pos_ms;
        let s = Session { items, cur, pos_ms };
        if let Ok(t) = serde_json::to_string(&s) {
            let _ = std::fs::create_dir_all(crate::settings::dir());
            let _ = std::fs::write(session_file(), t);
        }
    }

    /// Put back the last queue, paused, ready to continue where it stopped.
    pub fn restore_session(&self) {
        let Ok(t) = std::fs::read_to_string(session_file()) else { return };
        let Ok(s) = serde_json::from_str::<Session>(&t) else { return };
        if s.items.is_empty() {
            return;
        }
        let id = s.items.get(s.cur).map(|x| x.id.clone()).unwrap_or_default();
        {
            let mut q = self.q.lock();
            let sh = q.shuffle;
            q.shuffle = false;
            q.set(s.items, s.cur);
            q.shuffle = sh;
        }
        self.cur.lock().resume = Some((id, s.pos_ms));
        self.bump();
    }

    pub fn volume(&self) -> f32 {
        *self.volume.lock()
    }

    pub fn set_volume(&self, v: f32) {
        *self.volume.lock() = v.clamp(0.0, 1.0);
        self.engine.send(Cmd::Volume(v));
    }

    // ------------------------------------------------------------ queue actions

    /// Play `songs` starting at `start` (album, playlist, search rows).
    pub fn play_list(self: &Arc<Self>, songs: Vec<Song>, start: usize) {
        if songs.is_empty() {
            return;
        }
        self.cur.lock().skips = 0;
        self.q.lock().set(songs, start);
        self.bump();
        self.load_current(true);
    }

    /// Play one song: the queue becomes that song plus its radio (like YouTube Music).
    pub fn play_song(self: &Arc<Self>, song: Song) {
        self.play_list(vec![song.clone()], 0);
        let me = self.clone();
        std::thread::spawn(move || me.fill_radio_for(&song, None, None));
    }

    /// Play a watch / watch-playlist endpoint (cards, header play buttons, shuffle, radio).
    pub fn play_endpoint(self: &Arc<Self>, e: Endpoint, fallback: Option<Song>) {
        let me = self.clone();
        {
            let mut c = self.cur.lock();
            c.status = "Đang mở danh sách…".into();
        }
        std::thread::spawn(move || {
            let r = match &e {
                Endpoint::Watch { video_id, playlist_id, params } => me.api.next(video_id, playlist_id.as_deref(), params.as_deref()).map(|w| (w, Some(video_id.clone()))),
                Endpoint::WatchPlaylist { playlist_id, params } => me.api.next_playlist(playlist_id, params.as_deref()).map(|w| (w, None)),
                _ => return,
            };
            match r {
                Ok((w, vid)) if !w.songs.is_empty() => {
                    let start = vid.as_ref().and_then(|v| w.songs.iter().position(|s| &s.id == v)).unwrap_or(0);
                    let mut songs = w.songs;
                    if let (Some(v), Some(f)) = (&vid, &fallback)
                        && !songs.iter().any(|s| &s.id == v)
                    {
                        songs.insert(0, f.clone());
                    }
                    {
                        let mut q = me.q.lock();
                        q.set(songs, start);
                        q.radio_pl = w.playlist_id;
                        q.radio_cont = w.continuation;
                    }
                    me.bump();
                    me.load_current(true);
                }
                Ok(_) | Err(_) => {
                    if let Some(f) = fallback {
                        me.play_song(f);
                    } else {
                        me.cur.lock().status = "Không mở được danh sách này".into();
                    }
                }
            }
        });
    }

    pub fn add_next(self: &Arc<Self>, songs: Vec<Song>) {
        let empty = self.q.lock().current().is_none();
        self.q.lock().add_next(songs);
        self.bump();
        if empty {
            self.load_current(true);
        }
    }

    pub fn add_end(self: &Arc<Self>, songs: Vec<Song>) {
        let empty = self.q.lock().current().is_none();
        self.q.lock().add_end(songs);
        self.bump();
        if empty {
            self.load_current(true);
        }
    }

    pub fn jump(self: &Arc<Self>, i: usize) {
        self.cur.lock().skips = 0;
        self.q.lock().jump(i);
        self.bump();
        self.load_current(true);
    }

    pub fn remove(self: &Arc<Self>, i: usize) {
        let (was_cur, now_cur) = {
            let mut q = self.q.lock();
            let w = q.cur == Some(i);
            q.remove(i);
            (w, q.current().is_some())
        };
        self.bump();
        if was_cur {
            if now_cur {
                self.load_current(true);
            } else {
                self.stop();
            }
        }
    }

    pub fn move_item(&self, from: usize, to: usize) {
        self.q.lock().move_item(from, to);
        self.bump();
    }

    pub fn clear_upcoming(&self) {
        self.q.lock().clear_upcoming();
        self.bump();
    }

    pub fn set_shuffle(&self, on: bool) {
        self.q.lock().set_shuffle(on);
        self.bump();
    }

    pub fn set_repeat(&self, r: Repeat) {
        self.q.lock().repeat = r;
        self.bump();
    }

    // ------------------------------------------------------------ transport

    pub fn toggle(self: &Arc<Self>) {
        let n = self.now();
        if n.song.is_none() {
            return;
        }
        let e = self.engine.state();
        if !e.loaded && !e.loading && !self.cur.lock().loading {
            self.load_current(true);
            return;
        }
        if n.playing { self.pause() } else { self.play() }
    }

    pub fn play(&self) {
        self.cur.lock().want_play = true;
        self.engine.send(Cmd::Play);
    }

    pub fn pause(&self) {
        self.cur.lock().want_play = false;
        self.engine.send(Cmd::Pause);
    }

    pub fn stop(&self) {
        self.cur.lock().want_play = false;
        self.engine.send(Cmd::Stop);
    }

    pub fn next(self: &Arc<Self>) {
        let moved = self.q.lock().go_next().is_some();
        if moved {
            self.bump();
            self.load_current(true);
        } else if self.autoplay.load(Ordering::Relaxed) {
            self.cur.lock().status = "Đang tìm bài tiếp theo…".into();
        }
    }

    /// Restart the song if past 3 s, else go to the previous one.
    pub fn prev(self: &Arc<Self>) {
        if self.engine.state().pos_ms > 3000 {
            self.seek(0);
            return;
        }
        self.q.lock().prev();
        self.bump();
        self.load_current(true);
    }

    pub fn seek(&self, ms: u64) {
        self.engine.send(Cmd::Seek(ms));
    }

    // ------------------------------------------------------------ loading

    fn load_current(self: &Arc<Self>, play: bool) {
        let cur = self.q.lock().current().map(|s| s.id.clone()).unwrap_or_default();
        let start = match self.cur.lock().resume.take() {
            Some((id, ms)) if id == cur => ms,
            _ => 0,
        };
        self.load_at(play, start);
    }

    fn load_at(self: &Arc<Self>, play: bool, start_ms: u64) {
        let Some(song) = self.q.lock().current().cloned() else { return };
        let id = self.load_seq.fetch_add(1, Ordering::Relaxed) + 1;
        {
            let mut c = self.cur.lock();
            c.load_id = id;
            c.loading = true;
            c.want_play = play;
            c.error.clear();
            c.status = if self.tools.ready() { "Đang mở bài…".into() } else { "Lần đầu: đang tải yt-dlp và deno…".into() };
            c.stream_dur = 0;
            if c.song_key != song.id {
                c.song_key = song.id.clone();
                c.fails = 0;
            }
        }
        self.engine.send(Cmd::Stop);
        let api = self.api.clone();
        let tools = self.tools.clone();
        // the thread only holds what it needs; the result is applied through `apply_loaded`
        let me = self.clone();
        std::thread::Builder::new()
            .name("song-open".into())
            .spawn(move || {
                let r = tools.resolve(api.http(), &song.id);
                me.apply_loaded(id, &song, r, play, start_ms);
            })
            .ok();
    }

    fn apply_loaded(&self, id: u64, song: &Song, r: Result<StreamInfo, String>, play: bool, start_ms: u64) {
        let mut c = self.cur.lock();
        if c.load_id != id {
            return;
        }
        match r {
            Ok(info) => {
                c.skips = 0;
                c.stream_dur = info.duration_ms;
                c.status.clear();
                c.loading = false;
                c.started_at = Some(Instant::now());
                let fetch = HttpFetch { client: self.api.http().clone(), url: info.url.clone(), headers: info.headers.clone() };
                let (reader, _prog) = Buffered::start(Arc::new(fetch), info.size);
                drop(c);
                self.engine.send(Cmd::Load { id, reader, start_ms, play });
                log::add("NHẠC", &format!("Phát: {} - {}", song.title, song.artist_text()));
            }
            Err(e) => {
                c.loading = false;
                c.error = e.clone();
                c.status.clear();
                c.fails += 1;
                log::add("NHẠC", &format!("Không phát được {}: {e}", song.title));
            }
        }
    }

    /// Runs 4 times a second: song ended -> next, stream errors, autoplay, lyrics.
    fn tick(self: &Arc<Self>) {
        let e = self.engine.state();
        let t = self.ticks.fetch_add(1, Ordering::Relaxed);
        if t % 120 == 119 && self.q.lock().current().is_some() {
            self.save_session();
        }
        let (load_id, loading) = {
            let c = self.cur.lock();
            (c.load_id, c.loading)
        };
        if e.ended_gen == load_id && load_id != 0 && !loading {
            let has = self.q.lock().ended().is_some();
            self.bump();
            if has {
                self.load_current(true);
            } else {
                self.cur.lock().load_id = 0;
            }
        }
        if let Some((eid, msg)) = &e.error
            && *eid == load_id
            && !loading
        {
            // expired or refused stream: ask yt-dlp again once, from where it stopped
            let song = self.q.lock().current().cloned();
            let retry = {
                let mut c = self.cur.lock();
                c.fails += 1;
                c.fails <= 2
            };
            if let Some(s) = song {
                self.tools.forget(&s.id);
                if retry && e.device_error.is_none() {
                    log::add("NHẠC", &format!("Luồng lỗi ({msg}), mở lại"));
                    self.load_at(true, e.pos_ms);
                } else {
                    let mut c = self.cur.lock();
                    c.error = msg.clone();
                    c.load_id = 0;
                }
            }
        }
        // a song that could not be opened: skip after a moment (not when nothing else works)
        {
            let c = self.cur.lock();
            let skip = !c.error.is_empty() && !c.loading && c.fails == 1 && c.skips < 3 && self.engine.state().device_error.is_none();
            drop(c);
            if skip && self.q.lock().remaining() > 0 {
                std::thread::sleep(Duration::from_millis(1500));
                {
                    let mut c = self.cur.lock();
                    c.fails = 2;
                    c.skips += 1;
                }
                self.next();
            }
        }
        // autoplay: keep a few songs ahead
        if self.autoplay.load(Ordering::Relaxed) && !self.filling.load(Ordering::Relaxed) {
            let (need, last) = {
                let q = self.q.lock();
                (q.current().is_some() && q.remaining() < 2 && q.repeat == Repeat::Off, q.items.last().map(|x| x.song.clone()))
            };
            if need && let Some(last) = last {
                let me = self.clone();
                self.filling.store(true, Ordering::Relaxed);
                std::thread::spawn(move || {
                    let (pl, cont) = {
                        let q = me.q.lock();
                        (q.radio_pl.clone(), q.radio_cont.clone())
                    };
                    me.fill_radio_for(&last, pl, cont);
                    me.filling.store(false, Ordering::Relaxed);
                });
            }
        }
        // prefetch the stream address of the next song for a quick skip
        let next = self.q.lock().upcoming().cloned();
        if let Some(n) = next
            && self.tools.ready()
            && self.tools.cached(&n.id).is_none()
            && !loading
            && e.loaded
            && e.pos_ms > 5000
            && self.tools.mark_pending(&n.id)
        {
            let me = self.clone();
            std::thread::spawn(move || {
                let _ = me.tools.resolve(me.api.http(), &n.id);
                me.tools.unmark_pending(&n.id);
            });
        }
        self.lyrics_tick();
    }

    /// Append radio songs after `last` (autoplay).
    fn fill_radio_for(&self, last: &Song, pl: Option<String>, cont: Option<String>) {
        let r = match &cont {
            Some(c) => self.api.next_more(c, pl.as_deref()),
            None => self.api.next(&last.id, None, None),
        };
        match r {
            Ok(w) => {
                let mut q = self.q.lock();
                let have: std::collections::HashSet<String> = q.items.iter().map(|e| e.song.id.clone()).collect();
                let add: Vec<Song> = w
                    .songs
                    .into_iter()
                    .filter(|s| !have.contains(&s.id))
                    .map(|mut s| {
                        s.auto = true;
                        s
                    })
                    .collect();
                let n = add.len();
                q.add_end(add);
                if w.playlist_id.is_some() {
                    q.radio_pl = w.playlist_id;
                }
                q.radio_cont = w.continuation;
                drop(q);
                self.bump();
                if n > 0 {
                    let mut c = self.cur.lock();
                    if c.status == "Đang tìm bài tiếp theo…" {
                        c.status.clear();
                    }
                }
            }
            Err(e) => log::add("NHẠC", &format!("Tự phát tiếp lỗi: {e}")),
        }
    }

    fn lyrics_tick(self: &Arc<Self>) {
        let Some(song) = self.q.lock().current().cloned() else { return };
        let key = song.id.clone();
        {
            let mut l = self.lyrics.lock();
            if l.key == key {
                return;
            }
            *l = LyricsView { key: key.clone(), busy: true, ..Default::default() };
        }
        let api = self.api.clone();
        let me = self.clone();
        std::thread::spawn(move || {
            let dur = song.duration_s as i64 * 1000;
            let album = song.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let (synced, src) = crate::lyrics::fetch(&song.title, &song.artist_text(), &album, dur);
            let mut plain = None;
            let mut psrc = String::new();
            if synced.is_none()
                && let Ok(w) = api.next(&song.id, None, None)
                && let Some(lid) = w.lyrics_id
                && let Ok(Some((t, s))) = api.lyrics(&lid)
            {
                plain = Some(t);
                psrc = s;
            }
            let mut l = me.lyrics.lock();
            if l.key == key {
                l.busy = false;
                l.source = if synced.is_some() { src } else { psrc };
                l.synced = synced;
                l.plain = plain;
            }
        });
    }
}
