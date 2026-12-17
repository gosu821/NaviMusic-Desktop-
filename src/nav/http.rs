//! Plain HTTP GET for the ESP32 parts (covers, lyrics, GitHub releases), from any thread: ytm-rs's
//! reqwest is async only, so each call runs on a small runtime of its own.

use std::time::Duration;

pub struct Resp {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// GET `url` with `headers`; redirects followed only if `follow`. `progress(got, total)` while the body arrives.
pub fn get(url: &str, headers: &[(&str, String)], timeout: Duration, follow: bool, progress: &dyn Fn(u64, u64)) -> Result<Resp, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let c = reqwest::Client::builder()
            .user_agent("NaviMusicDesktop")
            .timeout(timeout)
            .redirect(if follow { reqwest::redirect::Policy::limited(10) } else { reqwest::redirect::Policy::none() })
            .build()
            .map_err(|e| e.to_string())?;
        let mut rq = c.get(url);
        for (k, v) in headers {
            rq = rq.header(*k, v.as_str());
        }
        let mut r = rq.send().await.map_err(|e| e.to_string())?;
        let status = r.status().as_u16();
        let location = r.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let total = r.content_length().unwrap_or(0);
        let mut body = Vec::new();
        while let Some(c) = r.chunk().await.map_err(|e| e.to_string())? {
            body.extend_from_slice(&c);
            progress(body.len() as u64, total);
        }
        Ok(Resp { status, location, body })
    })
}
