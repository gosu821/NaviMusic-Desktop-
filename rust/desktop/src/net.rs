//! HTTP cho app: loi bai hat, anh bia, YouTube Music (InnerTube), GitHub. Dung TLS cua Windows (schannel).

use navimusic_core::lyrics::Http;
use navimusic_core::ytm::{self, Song};
use std::collections::HashMap;
use std::io::Read;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

fn tls() -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build()
}

pub fn agent(timeout: u64, redirects: u32) -> Agent {
    Agent::config_builder()
        .tls_config(tls())
        .http_status_as_error(false)
        .max_redirects(redirects)
        .max_redirects_will_error(false)
        .timeout_global(Some(Duration::from_secs(timeout)))
        .build()
        .into()
}

/// Loi bai hat (10 s), giong ban C#.
pub static LYR: LazyLock<Agent> = LazyLock::new(|| agent(10, 5));
/// YouTube Music, anh (15 s).
pub static WEB: LazyLock<Agent> = LazyLock::new(|| agent(15, 5));
/// GitHub: khong tu theo chuyen huong (link tai cua asset khong duoc kem token).
pub static GH: LazyLock<Agent> = LazyLock::new(|| agent(300, 0));

pub struct LyricsHttp;
const LYR_UA: &str = "NaviMusicDesktop (ESP32 lyrics; Windows)";

impl Http for LyricsHttp {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Option<String>, String> {
        let mut rq = LYR.get(url).header("User-Agent", LYR_UA);
        for (k, v) in headers {
            rq = rq.header(*k, *v);
        }
        let mut r = rq.call().map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Ok(None);
        }
        r.body_mut()
            .with_config()
            .limit(20 << 20)
            .read_to_string()
            .map(Some)
            .map_err(|e| e.to_string())
    }
}

static IMG_CACHE: LazyLock<Mutex<HashMap<String, Vec<u8>>>> = LazyLock::new(Default::default);

/// Tai anh (bia bai, anh nho ket qua tim), co bo nho dem.
pub fn image(url: &str) -> Option<Vec<u8>> {
    if url.is_empty() {
        return None;
    }
    if let Some(b) = IMG_CACHE.lock().unwrap().get(url) {
        return Some(b.clone());
    }
    let mut r = WEB.get(url).header("User-Agent", ytm::UA).call().ok()?;
    if !r.status().is_success() {
        return None;
    }
    let b = r
        .body_mut()
        .with_config()
        .limit(20 << 20)
        .read_to_vec()
        .ok()?;
    let mut c = IMG_CACHE.lock().unwrap();
    if c.len() > 200 {
        c.clear();
    }
    c.insert(url.to_string(), b.clone());
    Some(b)
}

/// POST toi InnerTube cua music.youtube.com (endpoint: "search" hoac "next"), tra JSON goc.
pub fn innertube(endpoint: &str, body: &str) -> Result<String, String> {
    let o = ytm::ORIGIN;
    let mut r = WEB
        .post(&format!("{o}/youtubei/v1/{endpoint}?prettyPrint=false"))
        .header("Content-Type", "application/json")
        .header("User-Agent", ytm::UA)
        .header("Origin", o)
        .header("X-Origin", o)
        .header("Referer", &format!("{o}/"))
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", ytm::CLIENT_VERSION)
        .header("Cookie", "SOCS=CAISAiAD")
        .send(body)
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("YouTube Music HTTP {}", r.status().as_u16()));
    }
    r.body_mut()
        .with_config()
        .limit(50 << 20)
        .read_to_string()
        .map_err(|e| e.to_string())
}

pub fn search(q: &str) -> Result<Vec<Song>, String> {
    Ok(ytm::parse_search(&innertube(
        "search",
        &ytm::search_body(q),
    )?))
}

/// Danh sach phat tu dong theo bai (radio cua bai dang nghe).
#[allow(dead_code)] // dung o trinh phat tich hop (phan B)
pub fn radio(id: &str) -> Result<Vec<Song>, String> {
    Ok(ytm::parse_next(&innertube("next", &ytm::next_body(id))?))
}

/// Doc het than tra loi, bao % qua `progress`.
pub fn read_progress(
    r: &mut ureq::http::Response<ureq::Body>,
    mut progress: impl FnMut(i32),
) -> Result<Vec<u8>, String> {
    let total = r
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let mut rd = r.body_mut().with_config().limit(500 << 20).reader();
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let mut last = -1;
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        let p = if total > 0 {
            (out.len() as u64 * 100 / total) as i32
        } else {
            0
        };
        if p != last {
            last = p;
            progress(p);
        }
    }
    Ok(out)
}
