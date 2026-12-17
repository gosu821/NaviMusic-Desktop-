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
    ctx: egui::Context,
    http: reqwest::blocking::Client,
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
        Images { map, tx, ctx, http }
    }

    /// Small, blurred copy of a picture for the glass background (made once per url).
    pub fn blurred(&self, url: &str) -> Option<egui::Image<'static>> {
        if url.is_empty() {
            return None;
        }
        let key = format!("blur://{url}");
        {
            let mut m = self.map.lock();
            match m.get(&key) {
                Some(St::Ready(b)) => return Some(egui::Image::from_bytes(format!("bytes://{key}"), b.clone())),
                Some(_) => return None,
                None => {
                    m.insert(key.clone(), St::Loading);
                }
            }
        }
        let (map, http, ctx, url) = (self.map.clone(), self.http.clone(), self.ctx.clone(), url.to_string());
        std::thread::spawn(move || {
            let b = http.get(&url).send().ok().filter(|r| r.status().is_success()).and_then(|r| r.bytes().ok());
            let st = match b.and_then(|b| blur(&b, url.contains("ytimg.com/vi"))) {
                Some(png) => St::Ready(Bytes::from(png)),
                None => St::Failed,
            };
            map.lock().insert(key, st);
            ctx.request_repaint();
        });
        None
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

/// 48x48 blurred PNG of a picture (YouTube 4:3 video thumbnails lose their black bars first).
pub fn blur(bytes: &[u8], video: bool) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if video && w * 3 == h * 4 {
        img = img.crop_imm(0, h / 8, w, h * 3 / 4);
    }
    let small = img.resize_to_fill(48, 48, image::imageops::FilterType::Triangle).blur(3.5);
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn blur_picture() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(480, 360, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])));
        let mut b = std::io::Cursor::new(Vec::new());
        img.write_to(&mut b, image::ImageFormat::Jpeg).unwrap();
        let png = super::blur(&b.into_inner(), true).unwrap();
        let back = image::load_from_memory(&png).unwrap();
        assert_eq!((back.width(), back.height()), (48, 48));
    }
}
