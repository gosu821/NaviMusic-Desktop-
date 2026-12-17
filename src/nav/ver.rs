//! Version strings like "v1.2.3" or "8.37".

fn parts(v: &str) -> Option<Vec<u64>> {
    let s = v.trim().trim_start_matches(['v', 'V']);
    if s.is_empty() {
        return None;
    }
    s.split('.').map(|p| if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) { None } else { p.parse().ok() }).collect()
}

/// Is `latest` newer than `current`? Unreadable versions are never newer.
pub fn newer(latest: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parts(latest), parts(current)) else { return false };
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare() {
        assert!(newer("v1.0.1", "1.0.0"));
        assert!(!newer("v1.0", "1.0.0"));
        assert!(!newer("abc", "1.0"));
        assert!(newer("8.10", "8.9"));
        assert!(newer("v2.0.0", "1.1.1"));
        assert!(!newer("", "1.0"));
    }
}
