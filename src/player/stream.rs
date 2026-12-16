//! Audio bytes kept in memory while they arrive over HTTP, readable and seekable by the decoder.
//! Nothing is written to disk.

use parking_lot::{Condvar, Mutex};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::time::Duration;

/// One byte range request. Returns the bytes and, when known, the total size.
pub trait Fetch: Send + Sync + 'static {
    fn fetch(&self, start: u64, end_incl: u64) -> Result<(Vec<u8>, Option<u64>), String>;
}

#[derive(Default)]
struct State {
    buf: Vec<u8>,
    total: Option<u64>,
    err: Option<String>,
    cancel: bool,
}

struct Shared {
    st: Mutex<State>,
    cv: Condvar,
}

/// Reader handed to the decoder. Dropping it stops the download.
pub struct Buffered {
    sh: Arc<Shared>,
    pos: u64,
}

/// Handle kept by the player to watch progress.
#[derive(Clone)]
pub struct Progress(Arc<Shared>);

impl Progress {
    /// (bytes received, total size)
    pub fn get(&self) -> (u64, Option<u64>) {
        let st = self.0.st.lock();
        (st.buf.len() as u64, st.total)
    }
    pub fn error(&self) -> Option<String> {
        self.0.st.lock().err.clone()
    }
}

pub const CHUNK: u64 = 1 << 20;

impl Buffered {
    /// Starts downloading in a background thread. `total` may be known in advance.
    pub fn start(fetch: Arc<dyn Fetch>, total: Option<u64>) -> (Buffered, Progress) {
        let sh = Arc::new(Shared { st: Mutex::new(State { total, ..Default::default() }), cv: Condvar::new() });
        let s2 = sh.clone();
        std::thread::Builder::new()
            .name("audio-download".into())
            .spawn(move || download(fetch, s2))
            .expect("thread");
        (Buffered { sh: sh.clone(), pos: 0 }, Progress(sh))
    }

    pub fn total(&self) -> Option<u64> {
        self.sh.st.lock().total
    }

    /// Wait until the size is known (first response) or an error.
    pub fn wait_total(&self, timeout: Duration) -> Result<u64, String> {
        let mut st = self.sh.st.lock();
        let end = std::time::Instant::now() + timeout;
        loop {
            if let Some(t) = st.total {
                return Ok(t);
            }
            if let Some(e) = &st.err {
                return Err(e.clone());
            }
            if self.sh.cv.wait_until(&mut st, end).timed_out() {
                return Err("tải nhạc quá lâu".into());
            }
        }
    }
}

fn download(fetch: Arc<dyn Fetch>, sh: Arc<Shared>) {
    let mut fails = 0;
    loop {
        let (start, total) = {
            let st = sh.st.lock();
            if st.cancel {
                return;
            }
            (st.buf.len() as u64, st.total)
        };
        if total.is_some_and(|t| start >= t) {
            return;
        }
        let end = match total {
            Some(t) => (start + CHUNK).min(t) - 1,
            None => start + CHUNK - 1,
        };
        match fetch.fetch(start, end) {
            Ok((data, tot)) => {
                fails = 0;
                let mut st = sh.st.lock();
                if st.cancel {
                    return;
                }
                if st.total.is_none() {
                    st.total = tot.or(if (data.len() as u64) < end - start + 1 { Some(start + data.len() as u64) } else { None });
                }
                let empty = data.is_empty();
                st.buf.extend_from_slice(&data);
                if empty && st.total.is_none() {
                    st.total = Some(st.buf.len() as u64);
                }
                sh.cv.notify_all();
                if empty {
                    return;
                }
            }
            Err(e) => {
                fails += 1;
                if fails >= 4 {
                    sh.st.lock().err = Some(e);
                    sh.cv.notify_all();
                    return;
                }
                std::thread::sleep(Duration::from_millis(400 * fails));
            }
        }
    }
}

impl Drop for Buffered {
    fn drop(&mut self) {
        self.sh.st.lock().cancel = true;
        self.sh.cv.notify_all();
    }
}

impl Read for Buffered {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let mut st = self.sh.st.lock();
        loop {
            let have = st.buf.len() as u64;
            if self.pos < have {
                let n = ((have - self.pos) as usize).min(out.len());
                let p = self.pos as usize;
                out[..n].copy_from_slice(&st.buf[p..p + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if st.total.is_some_and(|t| self.pos >= t) {
                return Ok(0);
            }
            if let Some(e) = &st.err {
                return Err(std::io::Error::other(e.clone()));
            }
            if st.cancel {
                return Err(std::io::Error::other("đã dừng"));
            }
            self.sh.cv.wait_for(&mut st, Duration::from_millis(500));
        }
    }
}

impl Seek for Buffered {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => {
                let t = self.wait_total(Duration::from_secs(30)).map_err(std::io::Error::other)?;
                t as i64 + d
            }
        };
        if p < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "seek trước đầu"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

/// HTTP range requests with the headers yt-dlp says the stream needs.
pub struct HttpFetch {
    pub client: reqwest::blocking::Client,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl Fetch for HttpFetch {
    fn fetch(&self, start: u64, end_incl: u64) -> Result<(Vec<u8>, Option<u64>), String> {
        let mut rq = self.client.get(&self.url).header("Range", format!("bytes={start}-{end_incl}"));
        for (k, v) in &self.headers {
            rq = rq.header(k.as_str(), v.as_str());
        }
        let r = rq.send().map_err(|e| format!("mạng lỗi: {e}"))?;
        let st = r.status().as_u16();
        if st == 416 {
            return Ok((vec![], Some(start)));
        }
        if st != 206 && st != 200 {
            return Err(format!("máy chủ nhạc trả lỗi HTTP {st}"));
        }
        let total = r
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok());
        let whole = st == 200;
        let b = r.bytes().map_err(|e| format!("mạng lỗi: {e}"))?.to_vec();
        if whole {
            // server ignored Range: keep only the part asked for
            let len = b.len() as u64;
            let s = start.min(len) as usize;
            let e = (end_incl + 1).min(len) as usize;
            return Ok((b[s..e].to_vec(), Some(len)));
        }
        Ok((b, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mem(Vec<u8>, bool);
    impl Fetch for Mem {
        fn fetch(&self, start: u64, end: u64) -> Result<(Vec<u8>, Option<u64>), String> {
            std::thread::sleep(Duration::from_millis(5));
            let len = self.0.len() as u64;
            let e = (end + 1).min(len);
            Ok((self.0[start as usize..e as usize].to_vec(), if self.1 { Some(len) } else { None }))
        }
    }

    #[test]
    fn read_seek_all() {
        for known in [true, false] {
            let data: Vec<u8> = (0..(CHUNK as usize * 2 + 12345)).map(|i| (i % 251) as u8).collect();
            let (mut b, prog) = Buffered::start(Arc::new(Mem(data.clone(), known)), None);
            let mut out = vec![];
            b.read_to_end(&mut out).unwrap();
            assert_eq!(out, data);
            assert_eq!(b.seek(SeekFrom::End(-10)).unwrap(), data.len() as u64 - 10);
            let mut t = [0u8; 10];
            b.read_exact(&mut t).unwrap();
            assert_eq!(&t[..], &data[data.len() - 10..]);
            b.seek(SeekFrom::Start(5)).unwrap();
            b.read_exact(&mut t).unwrap();
            assert_eq!(&t[..], &data[5..15]);
            assert_eq!(prog.get().0, data.len() as u64);
        }
    }

    /// Tiny HTTP server answering Range requests with 206 and Content-Range, like googlevideo.
    fn serve(data: Vec<u8>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let data = data.clone();
                std::thread::spawn(move || {
                    let mut c = c;
                    let mut rd = BufReader::new(c.try_clone().unwrap());
                    let (mut a, mut b) = (0usize, data.len() - 1);
                    loop {
                        let mut line = String::new();
                        if rd.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        if let Some(r) = line.to_lowercase().strip_prefix("range: bytes=") {
                            let r = r.trim();
                            let (x, y) = r.split_once('-').unwrap();
                            a = x.parse().unwrap();
                            b = y.parse::<usize>().unwrap().min(data.len() - 1);
                        }
                    }
                    let body = &data[a..=b];
                    let h = format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{}\r\nConnection: close\r\n\r\n", body.len(), data.len());
                    let _ = c.write_all(h.as_bytes());
                    let _ = c.write_all(body);
                });
            }
        });
        format!("http://{addr}/audio.m4a")
    }

    #[test]
    fn http_ranges_and_decode() {
        let data = std::fs::read(format!("{}/tests/fixtures/dash.m4a", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let url = serve(data.clone());
        let f = HttpFetch { client: reqwest::blocking::Client::new(), url, headers: vec![("User-Agent".into(), "test".into())] };
        let (part, total) = f.fetch(10, 19).unwrap();
        assert_eq!((part.as_slice(), total), (&data[10..20], Some(data.len() as u64)));
        // whole pipeline: HTTP -> memory buffer -> AAC decoder, size unknown in advance
        let (rd, _) = Buffered::start(Arc::new(f), None);
        let d = crate::player::engine::decoder(rd).unwrap();
        assert!(d.count() > 44100 * 2 * 5);
    }

    struct Bad;
    impl Fetch for Bad {
        fn fetch(&self, _: u64, _: u64) -> Result<(Vec<u8>, Option<u64>), String> {
            Err("403".into())
        }
    }

    #[test]
    fn error_surfaces() {
        let (mut b, p) = Buffered::start(Arc::new(Bad), None);
        let mut t = [0u8; 4];
        assert!(b.read(&mut t).is_err());
        assert_eq!(p.error().as_deref(), Some("403"));
    }
}
