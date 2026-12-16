//! Ket noi BLE toi ESP32 NaviMusic (giong ban C#): tu tim (UUID NaviMusic, ten "NaviMusic" hoac dia chi lan truoc),
//! noi, dang ky CTRL, gui theo hang doi uu tien cua `Link`. Mat ket noi thi tim lai.

use crate::sys::com_init;
use navimusic_core::link::Link;
use navimusic_core::log;
use navimusic_core::proto::{self, Uuid};
use navimusic_core::settings::Settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs as Adv, BluetoothLEAdvertisementWatcher as Watcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue as Cccd,
    GattCommunicationStatus, GattSession, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Foundation::TypedEventHandler;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::core::{GUID, IInspectable, Ref};

struct Conn {
    dev: BluetoothLEDevice,
    session: Option<GattSession>,
    ctrl_token: i64,
    status_token: i64,
}

#[derive(Default)]
struct Shared {
    chars: HashMap<Uuid, GattCharacteristic>,
    conn: Option<Conn>,
}

pub struct Ble {
    link: Arc<Link>,
    settings: Arc<Mutex<Settings>>,
    dir: PathBuf,
    sh: Mutex<Shared>,
    lost: AtomicU64,
}

impl Ble {
    pub fn start(link: Arc<Link>, settings: Arc<Mutex<Settings>>, dir: PathBuf) -> Arc<Ble> {
        let b = Arc::new(Ble {
            link,
            settings,
            dir,
            sh: Mutex::new(Shared::default()),
            lost: AtomicU64::new(0),
        });
        let c = b.clone();
        thread::Builder::new()
            .name("ble-connect".into())
            .spawn(move || c.connect_loop())
            .ok();
        let s = b.clone();
        thread::Builder::new()
            .name("ble-send".into())
            .spawn(move || s.send_loop())
            .ok();
        b
    }

    fn connect_loop(self: Arc<Self>) {
        com_init();
        self.link.set_status("Đang khởi động");
        loop {
            if self.lost.swap(0, Ordering::SeqCst) != 0 {
                log::add("BLE", "ESP32 ngắt kết nối");
                self.cleanup();
            }
            if !self.link.connected() {
                if let Err(e) = self.connect_once() {
                    log::add("BLE", &format!("Lỗi kết nối: {e}"));
                    self.cleanup();
                }
            }
            thread::sleep(Duration::from_millis(if self.link.connected() {
                2000
            } else {
                3000
            }));
        }
    }

    fn scan(&self, ms: u64) -> u64 {
        let last = self.settings.lock().unwrap().last_addr;
        let (tx, rx) = mpsc::channel::<u64>();
        let tx = Mutex::new(tx);
        let w = match Watcher::new() {
            Ok(w) => w,
            Err(e) => {
                log::add("BLE", &format!("Không bật được Bluetooth: {}", e.message()));
                return 0;
            }
        };
        let _ = w.SetScanningMode(BluetoothLEScanningMode::Active);
        let svc = GUID::from_u128(proto::SVC);
        let tok = w.Received(&TypedEventHandler::new(
            move |_: Ref<Watcher>, a: Ref<Adv>| {
                let a = a.ok()?;
                let addr = a.BluetoothAddress()?;
                let ad = a.Advertisement()?;
                let mut hit = last != 0 && addr == last;
                if !hit {
                    hit = ad
                        .LocalName()
                        .map(|n| n.to_string_lossy() == "NaviMusic")
                        .unwrap_or(false);
                }
                if !hit && let Ok(us) = ad.ServiceUuids() {
                    let n = us.Size().unwrap_or(0);
                    hit = (0..n).any(|i| us.GetAt(i).map(|g| g == svc).unwrap_or(false));
                }
                if hit {
                    let _ = tx.lock().unwrap().send(addr);
                }
                Ok(())
            },
        ));
        if w.Start().is_err() {
            return 0;
        }
        let found = rx.recv_timeout(Duration::from_millis(ms)).unwrap_or(0);
        let _ = w.Stop();
        if let Ok(t) = tok {
            let _ = w.RemoveReceived(t);
        }
        found
    }

    fn connect_once(self: &Arc<Self>) -> windows::core::Result<()> {
        self.link.set_status("Đang tìm ESP32…");
        let addr = self.scan(12000);
        if addr == 0 {
            self.link
                .set_status("Chưa thấy ESP32 (bật ESP32 và Bluetooth)");
            return Ok(());
        }
        self.link.set_status("Đang nối ESP32…");
        let dev = match BluetoothLEDevice::FromBluetoothAddressAsync(addr)?.join() {
            Ok(d) => d,
            Err(_) => {
                self.link.set_status("Không mở được thiết bị");
                return Ok(());
            }
        };
        let sr = dev
            .GetGattServicesForUuidWithCacheModeAsync(
                GUID::from_u128(proto::SVC),
                BluetoothCacheMode::Uncached,
            )?
            .join()?;
        let st = sr.Status()?;
        let services = sr.Services()?;
        if st != GattCommunicationStatus::Success || services.Size()? == 0 {
            self.link
                .set_status(&format!("ESP32 không trả lời ({})", st.0));
            let _ = dev.Close();
            return Ok(());
        }
        let svc = services.GetAt(0)?;
        let cr = svc
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)?
            .join()?;
        if cr.Status()? != GattCommunicationStatus::Success {
            self.link.set_status("Không đọc được đặc tính BLE");
            let _ = dev.Close();
            return Ok(());
        }
        let list = cr.Characteristics()?;
        let mut chars = HashMap::new();
        for i in 0..list.Size()? {
            let c = list.GetAt(i)?;
            chars.insert(c.Uuid()?.to_u128(), c);
        }
        if ![proto::CTRL, proto::CFG, proto::MEDIA]
            .iter()
            .all(|u| chars.contains_key(u))
        {
            self.link.set_status("Firmware ESP32 không đúng");
            let _ = dev.Close();
            return Ok(());
        }

        let mut mtu = 23usize;
        let session = match GattSession::FromDeviceIdAsync(&dev.BluetoothDeviceId()?)
            .and_then(|o| o.join())
        {
            Ok(s) => {
                let _ = s.SetMaintainConnection(true);
                mtu = s.MaxPduSize().map(|m| m as usize).unwrap_or(23);
                let link = self.link.clone();
                let _ = s.MaxPduSizeChanged(&TypedEventHandler::new(
                    move |s: Ref<GattSession>, _: Ref<IInspectable>| {
                        if let Ok(m) = s.ok()?.MaxPduSize() {
                            link.set_mtu(m as usize);
                        }
                        Ok(())
                    },
                ));
                Some(s)
            }
            Err(e) => {
                log::add("BLE", &format!("GattSession: {}", e.message()));
                None
            }
        };

        let ctrl = chars[&proto::CTRL].clone();
        let link = self.link.clone();
        let ctrl_token = ctrl.ValueChanged(&TypedEventHandler::new(
            move |_: Ref<GattCharacteristic>, a: Ref<GattValueChangedEventArgs>| {
                let buf = a.ok()?.CharacteristicValue()?;
                let mut arr = windows::core::Array::<u8>::new();
                CryptographicBuffer::CopyToByteArray(&buf, &mut arr)?;
                let s = String::from_utf8_lossy(&arr);
                link.push_cmd(&s);
                Ok(())
            },
        ))?;
        let st = ctrl
            .WriteClientCharacteristicConfigurationDescriptorAsync(Cccd::Notify)?
            .join()?;
        if st != GattCommunicationStatus::Success {
            self.link
                .set_status(&format!("Không đăng ký được thông báo ({})", st.0));
            let _ = ctrl.RemoveValueChanged(ctrl_token);
            let _ = dev.Close();
            return Ok(());
        }

        let me = Arc::downgrade(self);
        let status_token = dev.ConnectionStatusChanged(&TypedEventHandler::new(
            move |d: Ref<BluetoothLEDevice>, _: Ref<IInspectable>| {
                if d.ok()?.ConnectionStatus()? == BluetoothConnectionStatus::Disconnected
                    && let Some(b) = me.upgrade()
                {
                    b.lost.store(1, Ordering::SeqCst);
                }
                Ok(())
            },
        ))?;

        let name = dev
            .Name()
            .map(|n| n.to_string_lossy())
            .ok()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "NaviMusic".into());
        {
            let mut s = self.settings.lock().unwrap();
            if s.last_addr != addr {
                s.last_addr = addr;
                s.save(&self.dir);
            }
        }
        let ids: Vec<Uuid> = chars.keys().copied().collect();
        {
            let mut sh = self.sh.lock().unwrap();
            sh.chars = chars;
            sh.conn = Some(Conn {
                dev,
                session,
                ctrl_token,
                status_token,
            });
        }
        self.link.on_connected(ids, mtu, &name);
        self.link.set_status(&format!("Đã nối {name}"));
        log::add("BLE", &format!("Đã nối ESP32 {addr:012X} MTU {mtu}"));
        Ok(())
    }

    fn cleanup(&self) {
        let was = self.link.connected();
        let (chars, conn) = {
            let mut sh = self.sh.lock().unwrap();
            (std::mem::take(&mut sh.chars), sh.conn.take())
        };
        if let Some(c) = conn {
            if let Some(ch) = chars.get(&proto::CTRL) {
                let _ = ch.RemoveValueChanged(c.ctrl_token);
            }
            let _ = c.dev.RemoveConnectionStatusChanged(c.status_token);
            if let Some(s) = c.session {
                let _ = s.Close();
            }
            let _ = c.dev.Close();
        }
        self.link.on_disconnected();
        if was {
            self.link.set_status("Mất kết nối, đang tìm lại…");
        }
    }

    fn send_loop(self: Arc<Self>) {
        com_init();
        loop {
            let Some((u, d)) = self.link.pop(Duration::from_millis(500)) else {
                continue;
            };
            if !self.link.connected() {
                continue;
            }
            let c = self.sh.lock().unwrap().chars.get(&u).cloned();
            let Some(c) = c else { continue };
            let r = CryptographicBuffer::CreateFromByteArray(&d)
                .and_then(|b| {
                    c.WriteValueWithResultAndOptionAsync(&b, GattWriteOption::WriteWithoutResponse)
                })
                .and_then(|o| o.join());
            match r {
                Ok(w) => {
                    if let Ok(st) = w.Status()
                        && st != GattCommunicationStatus::Success
                    {
                        log::add("BLE", &format!("Gửi lỗi: {}", st.0));
                    }
                }
                Err(e) => {
                    log::add("BLE", &format!("Gửi lỗi: {}", e.message()));
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
}
