//! Cat / thu nho anh va nen JPEG baseline (JPEGDEC tren ESP32 khong doc JPEG progressive).

use crate::util::crop_fill;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader};
use std::io::Cursor;

pub fn decode(src: &[u8]) -> Result<DynamicImage, String> {
    ImageReader::new(Cursor::new(src))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())
}

/// Cat cho vua khung w x h (cat giua, khong meo), roi nen JPEG giam chat luong tu 82 (buoc 8) den khi <= max_bytes hoac con 34.
pub fn fill(src: &[u8], w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    fill_img(&decode(src)?, w, h, max_bytes)
}

pub fn fill_file(path: &str, w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    fill(&b, w, h, max_bytes)
}

pub fn fill_img(img: &DynamicImage, w: u32, h: u32, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (x, y, cw, ch) = crop_fill(img.width() as i32, img.height() as i32, w as i32, h as i32);
    if cw <= 0 || ch <= 0 {
        return Err("ảnh rỗng".into());
    }
    let rgb = img
        .crop_imm(x as u32, y as u32, cw as u32, ch as u32)
        .to_rgb8();
    let rs = image::imageops::resize(&rgb, w, h, FilterType::CatmullRom);
    let mut q: u8 = 82;
    loop {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, q)
            .encode_image(&rs)
            .map_err(|e| e.to_string())?;
        if out.len() <= max_bytes || q <= 34 {
            return Ok(out);
        }
        q -= 8;
    }
}

/// JPEG nay co phai baseline (SOF0) khong. Dung trong kiem thu.
pub fn is_baseline_jpeg(b: &[u8]) -> bool {
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return false;
        }
        let m = b[i + 1];
        if m == 0xC0 {
            return true;
        }
        if m == 0xC2 || m == 0xC1 || m == 0xC3 {
            return false;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        i += 2 + len;
    }
    false
}
