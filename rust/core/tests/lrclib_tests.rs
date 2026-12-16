use navimusic_core::lyrics::{Http, Lyrics};

fn lrc(start: i64, step: i64, n: i64) -> String {
    (0..n)
        .map(|i| {
            let t = start + i * step;
            format!("[{:02}:{:02}.00] Dòng {i}\n", t / 60, t % 60)
        })
        .collect()
}

/// LRCLIB: ban "get" lech (dong cuoi qua thoi luong bai), ban tim khop.
struct H;
impl Http for H {
    fn get(&self, url: &str, _h: &[(&str, &str)]) -> Result<Option<String>, String> {
        let item = |s: String| serde_json::json!({"trackName":"Lạc Trôi","duration":233.0,"instrumental":false,"syncedLyrics":s});
        if url.starts_with("https://lrclib.net/api/get?") {
            return Ok(Some(item(lrc(27, 5, 54)).to_string()));
        }
        if url.starts_with("https://lrclib.net/api/search?") {
            return Ok(Some(serde_json::json!([item(lrc(29, 3, 60))]).to_string()));
        }
        Ok(None)
    }
}

#[test]
fn lrclib_get_with_bad_timing_falls_back_to_search() {
    let (l, src) = Lyrics::default().fetch(&H, "Lạc Trôi", "Sơn Tùng M-TP", "", 233_000);
    let l = l.expect("co loi");
    assert_eq!(l.len(), 60, "lay ban tim (60 dong), khong lay ban get lech");
    assert!(src.starts_with("LRCLIB · khớp"), "{src}");
}
