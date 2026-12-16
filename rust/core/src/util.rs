//! So phien ban, cat anh, vai ham nho.

/// So phien ban "v1.2.3" / "8.37". `None` neu khong doc duoc.
fn parts(v: &str) -> Option<Vec<u64>> {
    let s = v.trim().trim_start_matches(['v', 'V']);
    if s.is_empty()
        || !s
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    s.split('.').map(|p| p.parse().ok()).collect()
}

/// `latest` moi hon `current`? Khong doc duoc thi coi la khong moi.
pub fn ver_newer(latest: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parts(latest), parts(current)) else {
        return false;
    };
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Vung cat giua anh nguon (x, y, w, h) de lap day khung dich ma khong meo.
pub fn crop_fill(sw: i32, sh: i32, dw: i32, dh: i32) -> (i32, i32, i32, i32) {
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
        return (0, 0, sw.max(0), sh.max(0));
    }
    let rs = sw as f64 / sh as f64;
    let rd = dw as f64 / dh as f64;
    if rs > rd {
        let w = (sh as f64 * rd).round() as i32;
        return ((sw - w) / 2, 0, w, sh);
    }
    let h = (sw as f64 / rd).round() as i32;
    (0, (sh - h) / 2, sw, h)
}

/// "m:ss" tu mili giay.
pub fn mmss(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Thoat chuoi cho JSON (giong ban C#: chi thoat " \ va ky tu dieu khien).
pub fn json_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

/// Ma hoa URL (thanh phan truy van), giong Uri.EscapeDataString.
pub fn url_enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}
