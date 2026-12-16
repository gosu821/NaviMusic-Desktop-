//! Thumbnails fetched in the background and handed to egui as bytes ("bytes://<url>").

use crossbeam_channel::{Sender, unbounded};
use egui::load::Bytes;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
enum St {
    Loading,
    Ready(Bytes),
    Failed,
}

pub struct Images {
    map: Arc<Mutex<HashMap<String, St>>>,
    tx: Sender<String>,
}

impl Images {
    pub fn new(ctx: egui::Context, http: reqwest::blocking::Client) -> Self {
        let map: Arc<Mutex<HashMap<String, St>>> = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = unbounded::<String>();
        for i in 0..6 {
            let (rx, map, ctx, http) = (rx.clone(), map.clone(), ctx.clone(), http.clone());
            std::thread::Builder::new()
                .name(format!("img{i}"))
                .spawn(move || {
                    while let Ok(url) = rx.recv() {
                        let r = http.get(&url).send().ok().filter(|r| r.status().is_success()).and_then(|r| r.bytes().ok());
                        let st = match r {
                            Some(b) => St::Ready(Bytes::from(b.to_vec())),
                            None => St::Failed,
                        };
                        map.lock().insert(url, st);
                        ctx.request_repaint();
                    }
                })
                .ok();
        }
        Images { map, tx }
    }

    /// Image for `url` when loaded (starts loading otherwise).
    pub fn get(&self, url: &str) -> Option<egui::Image<'static>> {
        if url.is_empty() {
            return None;
        }
        let mut m = self.map.lock();
        match m.get(url) {
            Some(St::Ready(b)) => Some(egui::Image::from_bytes(format!("bytes://{url}"), b.clone())),
            Some(_) => None,
            None => {
                if m.len() > 1500 {
                    m.retain(|_, v| !matches!(v, St::Ready(_)));
                }
                m.insert(url.to_string(), St::Loading);
                let _ = self.tx.send(url.to_string());
                None
            }
        }
    }

    /// Raw bytes (for the window behind the now playing view or the ESP32).
    pub fn put(&self, key: &str, bytes: Vec<u8>) {
        self.map.lock().insert(key.to_string(), St::Ready(Bytes::from(bytes)));
    }
}
