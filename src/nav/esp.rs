//! Bluetooth LE link to the ESP32 NaviMusic display: finds it (service UUID, name "NaviMusic" or the last
//! address), connects, listens on CTRL and sends packets from priority queues
//! (Hi: CFG / MEDIA, then OTA, lyrics, bulk images). Reconnects by itself.

use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Q {
    Hi = 0,
    Ota = 1,
    Lyr = 2,
    Bulk = 3,
}

type Packet = (Uuid, Vec<u8>);

pub enum Event {
    Connected,
    Disconnected,
    Cmd(String),
}

pub struct Link {
    pub connected: AtomicBool,
    pub mtu: AtomicUsize,
    pub status: Mutex<String>,
    pub name: Mutex<String>,
    pub addr: AtomicU64,
    chars: Mutex<Vec<Uuid>>,
    qs: Mutex<[VecDeque<Packet>; 4]>,
    wake: (Sender<()>, Receiver<()>),
    pub events: (Sender<Event>, Receiver<Event>),
    stop: AtomicBool,
}

impl Link {
    pub fn new(last_addr: u64) -> Arc<Link> {
        Arc::new(Link {
            connected: AtomicBool::new(false),
            mtu: AtomicUsize::new(23),
            status: Mutex::new("Đang khởi động".into()),
            name: Mutex::new(String::new()),
            addr: AtomicU64::new(last_addr),
            chars: Mutex::new(vec![]),
            qs: Mutex::new(Default::default()),
            wake: unbounded(),
            events: unbounded(),
            stop: AtomicBool::new(false),
        })
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }
    pub fn mtu(&self) -> usize {
        self.mtu.load(Ordering::Relaxed)
    }
    pub fn status(&self) -> String {
        self.status.lock().clone()
    }
    fn set_status(&self, s: &str) {
        *self.status.lock() = s.to_string();
    }

    /// Does the connected firmware have this characteristic (e.g. OTA)?
    pub fn has(&self, u: Uuid) -> bool {
        self.chars.lock().contains(&u)
    }

    pub fn send(&self, u: Uuid, data: Vec<u8>, q: Q) {
        self.send_all(u, vec![data], q);
    }

    pub fn send_all(&self, u: Uuid, data: Vec<Vec<u8>>, q: Q) {
        if !self.is_connected() || !self.has(u) {
            return;
        }
        let mut qs = self.qs.lock();
        for d in data {
            qs[q as usize].push_back((u, d));
        }
        drop(qs);
        let _ = self.wake.0.send(());
    }

    pub fn cfg(&self, s: &str) {
        self.send(crate::nav::proto::CFG, s.as_bytes().to_vec(), Q::Hi);
    }

    pub fn clear(&self, q: Q) {
        self.qs.lock()[q as usize].clear();
    }

    pub fn pending(&self, q: Q) -> usize {
        self.qs.lock()[q as usize].len()
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn pop(&self) -> Option<(Uuid, Vec<u8>)> {
        let mut qs = self.qs.lock();
        qs.iter_mut().find_map(|q| q.pop_front())
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn lost(&self) {
        let was = self.connected.swap(false, Ordering::Relaxed);
        for q in self.qs.lock().iter_mut() {
            q.clear();
        }
        self.chars.lock().clear();
        if was {
            self.set_status("Mất kết nối, đang tìm lại…");
            let _ = self.events.0.send(Event::Disconnected);
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.0.send(());
    }

    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::Builder::new().name("ble".into()).spawn(move || imp::run(me)).ok();
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::nav::proto;
    use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
    use btleplug::platform::{Adapter, Manager, Peripheral};
    use futures_util::StreamExt;
    use std::time::Duration;

    pub fn run(link: Arc<Link>) {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(r) => r,
            Err(e) => {
                link.set_status(&format!("Lỗi khởi động Bluetooth: {e}"));
                return;
            }
        };
        rt.block_on(main(link));
    }

    async fn adapter() -> Result<Adapter, String> {
        let m = Manager::new().await.map_err(|e| e.to_string())?;
        m.adapters().await.map_err(|e| e.to_string())?.into_iter().next().ok_or_else(|| "máy không có Bluetooth".to_string())
    }

    async fn main(link: Arc<Link>) {
        while !link.stop.load(Ordering::Relaxed) {
            match adapter().await {
                Ok(a) => {
                    if let Err(e) = session(&link, &a).await {
                        crate::nav::log::add("BLE", &format!("Lỗi kết nối: {e}"));
                        link.lost();
                    }
                }
                Err(e) => link.set_status(&format!("Bluetooth chưa sẵn sàng ({e})")),
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    async fn find(link: &Link, a: &Adapter) -> Result<Option<Peripheral>, String> {
        link.set_status("Đang tìm ESP32…");
        a.start_scan(ScanFilter::default()).await.map_err(|e| e.to_string())?;
        let last = link.addr.load(Ordering::Relaxed);
        let mut found = None;
        for _ in 0..24 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            for p in a.peripherals().await.map_err(|e| e.to_string())? {
                let Ok(Some(pr)) = p.properties().await else { continue };
                let name = pr.local_name.clone().or(pr.advertisement_name.clone()).unwrap_or_default();
                let hit = pr.services.contains(&proto::SVC) || name == "NaviMusic" || (last != 0 && u64::from(pr.address) == last);
                if hit {
                    found = Some(p);
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let _ = a.stop_scan().await;
        Ok(found)
    }

    async fn session(link: &Arc<Link>, a: &Adapter) -> Result<(), String> {
        let Some(p) = find(link, a).await? else {
            link.set_status("Chưa thấy ESP32 (bật ESP32 và Bluetooth)");
            return Ok(());
        };
        link.set_status("Đang nối ESP32…");
        if !p.is_connected().await.unwrap_or(false) {
            p.connect().await.map_err(|e| format!("không nối được: {e}"))?;
        }
        p.discover_services().await.map_err(|e| format!("không đọc được dịch vụ: {e}"))?;
        let chars: Vec<_> = p.characteristics().into_iter().filter(|c| c.service_uuid == proto::SVC).collect();
        let has = |u: Uuid| chars.iter().any(|c| c.uuid == u);
        if !has(proto::CTRL) || !has(proto::CFG) || !has(proto::MEDIA) {
            let _ = p.disconnect().await;
            link.set_status("Firmware ESP32 không đúng");
            return Ok(());
        }
        let ctrl = chars.iter().find(|c| c.uuid == proto::CTRL).unwrap().clone();
        let mut notes = p.notifications().await.map_err(|e| e.to_string())?;
        p.subscribe(&ctrl).await.map_err(|e| format!("không đăng ký được thông báo: {e}"))?;
        let addr = u64::from(p.address());
        let name = p.properties().await.ok().flatten().and_then(|x| x.local_name).unwrap_or_else(|| "NaviMusic".into());
        *link.chars.lock() = chars.iter().map(|c| c.uuid).collect();
        link.addr.store(addr, Ordering::Relaxed);
        *link.name.lock() = name.clone();
        link.mtu.store((p.mtu() as usize).max(23), Ordering::Relaxed);
        link.connected.store(true, Ordering::Relaxed);
        link.set_status(&format!("Đã nối {name}"));
        crate::nav::log::add("BLE", &format!("Đã nối ESP32 {addr:012X} MTU {}", link.mtu()));
        let _ = link.events.0.send(Event::Connected);

        // sender: one packet at a time, highest priority queue first
        let (p2, l2) = (p.clone(), link.clone());
        let by_uuid: std::collections::HashMap<Uuid, btleplug::api::Characteristic> = chars.iter().map(|c| (c.uuid, c.clone())).collect();
        let sender = tokio::spawn(async move {
            loop {
                if !l2.is_connected() || l2.stop.load(Ordering::Relaxed) {
                    return;
                }
                l2.mtu.store((p2.mtu() as usize).max(23), Ordering::Relaxed);
                match l2.pop() {
                    Some((u, d)) => {
                        if let Some(c) = by_uuid.get(&u)
                            && let Err(e) = p2.write(c, &d, WriteType::WithoutResponse).await
                        {
                            crate::nav::log::add("BLE", &format!("Gửi lỗi: {e}"));
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                    None => {
                        let rx = l2.wake.1.clone();
                        let _ = tokio::task::spawn_blocking(move || rx.recv_timeout(Duration::from_millis(300))).await;
                    }
                }
            }
        });

        // receive CTRL notifications and watch the connection
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                n = notes.next() => match n {
                    Some(v) if v.uuid == proto::CTRL => {
                        let s = String::from_utf8_lossy(&v.value).trim().to_string();
                        if !s.is_empty() { let _ = link.events.0.send(Event::Cmd(s)); }
                    }
                    Some(_) => {}
                    None => break,
                },
                _ = tick.tick() => {
                    if link.stop.load(Ordering::Relaxed) || !p.is_connected().await.unwrap_or(false) { break; }
                }
            }
        }
        crate::nav::log::add("BLE", "ESP32 ngắt kết nối");
        link.lost();
        sender.abort();
        let _ = p.disconnect().await;
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn run(link: Arc<Link>) {
        link.set_status("Bluetooth chỉ có trên bản Windows");
    }
}
