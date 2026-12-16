//! Crop, scale and compress pictures to baseline JPEG for the ESP32 (its JPEGDEC cannot read progressive JPEG).

use crate::core::geo;
use image::{DynamicImage, imageops::FilterType};

pub fn fill(img: &DynamicImage, w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (x, y, cw, ch) = geo::crop_fill(img.width() as i32, img.height() as i32, w as i32, h as i32);
    let cut = img.crop_imm(x.max(0) as u32, y.max(0) as u32, cw.max(1) as u32, ch.max(1) as u32);
    let rgb = cut.resize_exact(w, h, FilterType::CatmullRom).to_rgb8();
    let mut q = 82u8;
    loop {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).encode_image(&rgb).map_err(|e| e.to_string())?;
        if out.len() <= max_bytes || q <= 34 {
            return Ok(out);
        }
        q -= 8;
    }
}

pub fn fill_bytes(src: &[u8], w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(src).map_err(|e| format!("ảnh lỗi: {e}"))?;
    fill(&img, w, h, max_bytes)
}

pub fn fill_file(path: &str, w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let img = image::open(path).map_err(|e| format!("không mở được ảnh: {e}"))?;
    fill(&img, w, h, max_bytes)
}

/// Bigger cover for the player: YouTube thumbnail urls accept a size suffix.
pub fn big_thumb(url: &str, size: u32) -> String {
    if (url.contains("googleusercontent.com") || url.contains("ggpht.com"))
        && let Some(i) = url.rfind("=w")
    {
        return format!("{}=w{size}-h{size}-l90-rj", &url[..i]);
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_size_and_baseline() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(640, 360, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8])));
        let j = fill(&img, 320, 320, 60000).unwrap();
        assert!(j.len() <= 60000);
        let back = image::load_from_memory(&j).unwrap();
        assert_eq!((back.width(), back.height()), (320, 320));
        // SOF0 marker (baseline), no SOF2 (progressive)
        assert!(j.windows(2).any(|w| w == [0xFF, 0xC0]));
        assert!(!j.windows(2).any(|w| w == [0xFF, 0xC2]));
        assert_eq!(big_thumb("https://lh3.googleusercontent.com/abc=w60-h60-l90-rj", 544), "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj");
        assert_eq!(big_thumb("https://i.ytimg.com/vi/x/hq.jpg", 544), "https://i.ytimg.com/vi/x/hq.jpg");
    }
}
