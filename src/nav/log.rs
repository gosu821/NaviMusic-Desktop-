//! In-app log (tab "Nhật ký"), last 400 lines.

use parking_lot::Mutex;
use std::sync::LazyLock;

static LINES: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn add(tag: &str, msg: &str) {
    ::log::info!("[{tag}] {msg}");
    let l = format!("{}  {tag}  {msg}", chrono::Local::now().format("%H:%M:%S"));
    let mut v = LINES.lock();
    v.push(l);
    if v.len() > 400 {
        v.remove(0);
    }
    COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn snapshot() -> Vec<String> {
    LINES.lock().clone()
}

/// Changes every time a line is added.
pub fn count() -> usize {
    COUNT.load(std::sync::atomic::Ordering::Relaxed)
}
