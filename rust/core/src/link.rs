//! Phan chung cua ket noi BLE toi ESP32: hang doi gui uu tien (Hi > Ota > Lyr > Bulk), trang thai ket noi,
//! va lenh CTRL tu ESP32. Phan Bluetooth that (WinRT) nam o app Windows; kiem thu dung ESP32 gia.

use crate::proto::{self, Uuid};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Q {
    Hi = 0,
    Ota = 1,
    Lyr = 2,
    Bulk = 3,
}

/// Lenh tu ESP32 (CTRL) hoac su kien ket noi, gui toi bo nao (Desk).
pub const CONNECTED: &str = "#CONNECTED";

pub struct Link {
    qs: Mutex<[VecDeque<(Uuid, Vec<u8>)>; 4]>,
    wake: Condvar,
    connected: AtomicBool,
    mtu: AtomicUsize,
    chars: Mutex<HashSet<Uuid>>,
    cmd_tx: Mutex<Sender<String>>,
    cmd_rx: Mutex<Receiver<String>>,
    conn_gen: AtomicU64,
    pub status: Mutex<String>,
    pub device: Mutex<String>,
}

impl Default for Link {
    fn default() -> Self {
        let (tx, rx) = channel();
        Link {
            qs: Mutex::new(Default::default()),
            wake: Condvar::new(),
            connected: AtomicBool::new(false),
            mtu: AtomicUsize::new(23),
            chars: Mutex::new(HashSet::new()),
            cmd_tx: Mutex::new(tx),
            cmd_rx: Mutex::new(rx),
            conn_gen: AtomicU64::new(0),
            status: Mutex::new("Đang khởi động".into()),
            device: Mutex::new(String::new()),
        }
    }
}

impl Link {
    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }
    pub fn mtu(&self) -> usize {
        self.mtu.load(Ordering::SeqCst)
    }
    pub fn set_mtu(&self, m: usize) {
        self.mtu.store(m.max(23), Ordering::SeqCst)
    }
    pub fn has(&self, u: Uuid) -> bool {
        self.connected() && self.chars.lock().unwrap().contains(&u)
    }
    pub fn generation(&self) -> u64 {
        self.conn_gen.load(Ordering::SeqCst)
    }
    pub fn set_status(&self, s: &str) {
        *self.status.lock().unwrap() = s.to_string();
    }
    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }

    /// Lop BLE goi khi da noi xong (da dang ky CTRL notify).
    pub fn on_connected(&self, chars: impl IntoIterator<Item = Uuid>, mtu: usize, name: &str) {
        *self.chars.lock().unwrap() = chars.into_iter().collect();
        self.set_mtu(mtu);
        *self.device.lock().unwrap() = name.to_string();
        self.conn_gen.fetch_add(1, Ordering::SeqCst);
        self.clear_all();
        self.connected.store(true, Ordering::SeqCst);
        self.set_status(&format!("Đã nối {name}"));
        self.push_cmd(CONNECTED);
    }

    /// Lop BLE goi khi mat ket noi.
    pub fn on_disconnected(&self) {
        let was = self.connected.swap(false, Ordering::SeqCst);
        self.clear_all();
        self.chars.lock().unwrap().clear();
        if was {
            self.set_status("Mất kết nối, đang tìm lại…");
        }
    }

    /// Lenh CTRL nhan tu ESP32 (chuoi UTF-8 da cat khoang trang).
    pub fn push_cmd(&self, c: &str) {
        let c = c.trim();
        if !c.is_empty() {
            let _ = self.cmd_tx.lock().unwrap().send(c.to_string());
        }
    }

    pub fn take_cmds(&self) -> Vec<String> {
        self.cmd_rx.lock().unwrap().try_iter().collect()
    }

    pub fn send(&self, u: Uuid, data: Vec<Vec<u8>>, q: Q) {
        if !self.has(u) {
            return;
        }
        let mut qs = self.qs.lock().unwrap();
        for d in data {
            qs[q as usize].push_back((u, d));
        }
        self.wake.notify_all();
    }
    pub fn send1(&self, u: Uuid, data: Vec<u8>, q: Q) {
        self.send(u, vec![data], q)
    }
    pub fn cfg(&self, s: &str) {
        self.send1(proto::CFG, s.as_bytes().to_vec(), Q::Hi)
    }
    pub fn clear(&self, q: Q) {
        self.qs.lock().unwrap()[q as usize].clear();
    }
    fn clear_all(&self) {
        let mut qs = self.qs.lock().unwrap();
        for q in qs.iter_mut() {
            q.clear();
        }
    }
    pub fn pending(&self, q: Q) -> usize {
        self.qs.lock().unwrap()[q as usize].len()
    }

    /// Lay goi tiep theo theo thu tu uu tien (lop BLE ghi WriteWithoutResponse). Doi toi da `wait` neu rong.
    pub fn pop(&self, wait: Duration) -> Option<(Uuid, Vec<u8>)> {
        let mut qs = self.qs.lock().unwrap();
        loop {
            for q in qs.iter_mut() {
                if let Some(x) = q.pop_front() {
                    return Some(x);
                }
            }
            if wait.is_zero() {
                return None;
            }
            let (g, to) = self.wake.wait_timeout(qs, wait).unwrap();
            qs = g;
            if to.timed_out() {
                for q in qs.iter_mut() {
                    if let Some(x) = q.pop_front() {
                        return Some(x);
                    }
                }
                return None;
            }
        }
    }
}
