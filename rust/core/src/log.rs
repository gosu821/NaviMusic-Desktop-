//! Nhat ky dung chung (tab NHAT KY): giu 400 dong moi nhat.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static GEN: AtomicU64 = AtomicU64::new(0);
/// Gio dia phuong "HH:MM:SS" do app Windows cai (lib core khong tu doc mui gio).
static CLOCK: Mutex<Option<fn() -> String>> = Mutex::new(None);

pub fn set_clock(f: fn() -> String) {
    *CLOCK.lock().unwrap() = Some(f);
}

pub fn add(tag: &str, msg: &str) {
    let t = CLOCK.lock().unwrap().map(|f| f()).unwrap_or_default();
    let l = format!("{t}  {tag}  {msg}");
    let mut v = LINES.lock().unwrap();
    v.push(l);
    if v.len() > 400 {
        v.remove(0);
    }
    GEN.fetch_add(1, Ordering::Relaxed);
}

pub fn snapshot() -> Vec<String> {
    LINES.lock().unwrap().clone()
}

/// Tang moi khi co dong moi (giao dien biet khi nao ve lai).
pub fn generation() -> u64 {
    GEN.load(Ordering::Relaxed)
}
