//! Audio output: one thread owns the sound device (rodio) and plays one decoded stream at a time.

use super::stream::Buffered;
use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::Mutex;
use rodio::{Decoder, Source};
use std::sync::Arc;
use std::time::Duration;

pub type Dec = Decoder<Buffered>;

/// Build a decoder for an AAC (m4a) stream; blocks until the header has arrived.
pub fn decoder(reader: Buffered) -> Result<Dec, String> {
    let len = reader.wait_total(Duration::from_secs(40))?;
    Decoder::builder()
        .with_data(reader)
        .with_byte_len(len)
        .with_seekable(true)
        .with_hint("m4a")
        .with_mime_type("audio/mp4")
        .with_gapless(true)
        .build()
        .map_err(|e| format!("không đọc được luồng nhạc: {e}"))
}

pub enum Cmd {
    Load { id: u64, reader: Buffered, start_ms: u64, play: bool },
    Ready { id: u64, dec: Box<Dec>, start_ms: u64, play: bool },
    Failed { id: u64, msg: String },
    Play,
    Pause,
    Seek(u64),
    Volume(f32),
    Stop,
}

#[derive(Clone, Debug, Default)]
pub struct EngineState {
    /// Generation of the stream being played (each Load gets a new one).
    pub id: u64,
    pub loaded: bool,
    pub loading: bool,
    pub playing: bool,
    pub pos_ms: u64,
    pub dur_ms: u64,
    /// Generation that reached its end (the controller moves to the next song).
    pub ended_gen: u64,
    pub error: Option<(u64, String)>,
    pub device_error: Option<String>,
}

pub struct Engine {
    tx: Sender<Cmd>,
    pub st: Arc<Mutex<EngineState>>,
}

impl Engine {
    pub fn start() -> Engine {
        let (tx, rx) = unbounded();
        let st = Arc::new(Mutex::new(EngineState::default()));
        let (st2, tx2) = (st.clone(), tx.clone());
        std::thread::Builder::new().name("audio".into()).spawn(move || run(rx, tx2, st2)).expect("audio thread");
        Engine { tx, st }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn state(&self) -> EngineState {
        self.st.lock().clone()
    }
}

struct Out {
    _sink: rodio::MixerDeviceSink,
    player: rodio::Player,
}

fn open() -> Result<Out, String> {
    let mut sink = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("không mở được loa / tai nghe: {e}"))?;
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    Ok(Out { _sink: sink, player })
}

fn run(rx: Receiver<Cmd>, tx: Sender<Cmd>, st: Arc<Mutex<EngineState>>) {
    let mut out: Option<Out> = None;
    let mut volume = 1.0f32;
    let mut cur_gen = 0u64;
    let mut started = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Load { id, reader, start_ms, play }) => {
                cur_gen = id;
                started = false;
                if let Some(o) = &out {
                    o.player.clear();
                }
                {
                    let mut s = st.lock();
                    s.id = id;
                    s.loaded = false;
                    s.loading = true;
                    s.playing = play;
                    s.pos_ms = start_ms;
                    s.dur_ms = 0;
                    s.error = None;
                }
                let tx = tx.clone();
                std::thread::Builder::new()
                    .name("audio-open".into())
                    .spawn(move || {
                        let _ = tx.send(match decoder(reader) {
                            Ok(d) => Cmd::Ready { id, dec: Box::new(d), start_ms, play },
                            Err(msg) => Cmd::Failed { id, msg },
                        });
                    })
                    .ok();
            }
            Ok(Cmd::Ready { id, dec, start_ms, play }) => {
                if id != cur_gen {
                    continue;
                }
                if out.is_none() {
                    match open() {
                        Ok(o) => {
                            st.lock().device_error = None;
                            out = Some(o)
                        }
                        Err(e) => {
                            let mut s = st.lock();
                            s.device_error = Some(e.clone());
                            s.error = Some((id, e));
                            s.loading = false;
                            continue;
                        }
                    }
                }
                let o = out.as_ref().unwrap();
                let dur = dec.total_duration().map(|d| d.as_millis() as u64).unwrap_or(0);
                o.player.clear();
                o.player.set_volume(volume * volume);
                o.player.append(*dec);
                if start_ms > 0 {
                    let _ = o.player.try_seek(Duration::from_millis(start_ms));
                }
                if play {
                    o.player.play();
                }
                started = true;
                let mut s = st.lock();
                s.loaded = true;
                s.loading = false;
                s.playing = play;
                s.dur_ms = dur;
            }
            Ok(Cmd::Failed { id, msg }) => {
                if id == cur_gen {
                    let mut s = st.lock();
                    s.loading = false;
                    s.error = Some((id, msg));
                }
            }
            Ok(Cmd::Play) => {
                if let Some(o) = &out {
                    o.player.play();
                }
                st.lock().playing = true;
            }
            Ok(Cmd::Pause) => {
                if let Some(o) = &out {
                    o.player.pause();
                }
                st.lock().playing = false;
            }
            Ok(Cmd::Seek(ms)) => {
                if let Some(o) = &out
                    && started
                {
                    let _ = o.player.try_seek(Duration::from_millis(ms));
                }
                st.lock().pos_ms = ms;
            }
            Ok(Cmd::Volume(v)) => {
                volume = v.clamp(0.0, 1.0);
                if let Some(o) = &out {
                    o.player.set_volume(volume * volume);
                }
            }
            Ok(Cmd::Stop) => {
                cur_gen = cur_gen.wrapping_add(1_000_000);
                started = false;
                if let Some(o) = &out {
                    o.player.clear();
                }
                let mut s = st.lock();
                s.loaded = false;
                s.loading = false;
                s.playing = false;
                s.pos_ms = 0;
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
            Err(_) => {}
        }
        if let Some(o) = &out
            && started
        {
            let mut s = st.lock();
            s.pos_ms = o.player.get_pos().as_millis() as u64;
            if o.player.empty() && s.ended_gen != cur_gen {
                s.ended_gen = cur_gen;
                s.playing = false;
                started = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::stream::{Buffered, Fetch};

    struct Mem(Vec<u8>);
    impl Fetch for Mem {
        fn fetch(&self, start: u64, end: u64) -> Result<(Vec<u8>, Option<u64>), String> {
            let len = self.0.len() as u64;
            let e = (end + 1).min(len);
            Ok((self.0[start as usize..e as usize].to_vec(), Some(len)))
        }
    }

    /// AAC in MP4, plain and DASH-fragmented like YouTube format 140, decodes and seeks from the memory stream.
    #[test]
    fn decode_m4a() {
        for f in ["plain.m4a", "dash.m4a"] {
            let data = std::fs::read(format!("{}/tests/fixtures/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let (rd, _) = Buffered::start(Arc::new(Mem(data)), None);
            let mut d = decoder(rd).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert_eq!(d.channels().get(), 2, "{f}");
            assert_eq!(d.sample_rate().get(), 44100, "{f}");
            let n = d.by_ref().take(44100 * 2).filter(|s| s.abs() > 0.01).count();
            assert!(n > 40000, "{f}: audible samples {n}");
            d.try_seek(Duration::from_secs(4)).unwrap_or_else(|e| panic!("{f}: seek {e:?}"));
            let rest = d.count();
            // about 2 s left of 6 s (stereo samples)
            assert!((44100 * 2 * 3 / 2..44100 * 2 * 5 / 2).contains(&rest), "{f}: rest {rest}");
        }
    }
}
