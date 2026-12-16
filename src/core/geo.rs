//! Image geometry.

/// Centered crop (x, y, w, h) of a source image that fills the target frame without distortion.
pub fn crop_fill(sw: i32, sh: i32, dw: i32, dh: i32) -> (i32, i32, i32, i32) {
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
        return (0, 0, sw.max(0), sh.max(0));
    }
    let rs = sw as f64 / sh as f64;
    let rd = dw as f64 / dh as f64;
    if rs > rd {
        let w = (sh as f64 * rd).round_ties_even() as i32;
        return ((sw - w) / 2, 0, w, sh);
    }
    let h = (sw as f64 / rd).round_ties_even() as i32;
    (0, (sh - h) / 2, sw, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crops() {
        assert_eq!(crop_fill(1920, 1080, 480, 320), (150, 0, 1620, 1080));
        assert_eq!(crop_fill(1920, 1080, 320, 480), (600, 0, 720, 1080));
        assert_eq!(crop_fill(500, 1000, 320, 320), (0, 250, 500, 500));
        assert_eq!(crop_fill(0, 10, 5, 5), (0, 0, 0, 10));
    }
}
