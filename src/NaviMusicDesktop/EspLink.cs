using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using NaviMusic.Core;
using Windows.Devices.Bluetooth;
using Windows.Devices.Bluetooth.Advertisement;
using Windows.Devices.Bluetooth.GenericAttributeProfile;
using Windows.Security.Cryptography;

namespace NaviMusicDesktop
{
    /// <summary>
    /// Ket noi BLE toi ESP32 NaviMusic: tu tim (quang ba co UUID NaviMusic hoac ten "NaviMusic"), noi, dang ky CTRL,
    /// gui theo hang doi uu tien (CFG/MEDIA truoc, roi OTA, loi bai hat, anh). Mat ket noi => tu tim lai.
    /// </summary>
    public sealed class EspLink
    {
        public enum Q { Hi = 0, Ota = 1, Lyr = 2, Bulk = 3 }

        public event Action<string> Command;          // lenh CTRL tu ESP32
        public event Action<bool> ConnectedChanged;

        public bool Connected { get; private set; }
        public int Mtu { get; private set; } = 23;
        public string Status { get; private set; } = "Đang khởi động";
        public string DeviceName { get; private set; } = "";
        public ulong Address { get; private set; }

        readonly Settings set;
        BluetoothLEDevice dev;
        GattSession session;
        GattDeviceService svc;
        readonly Dictionary<Guid, GattCharacteristic> ch = new Dictionary<Guid, GattCharacteristic>();
        readonly List<(GattCharacteristic c, byte[] d)>[] qs = { new List<(GattCharacteristic, byte[])>(), new List<(GattCharacteristic, byte[])>(), new List<(GattCharacteristic, byte[])>(), new List<(GattCharacteristic, byte[])>() };
        readonly SemaphoreSlim wake = new SemaphoreSlim(0);
        CancellationTokenSource cts;
        int gen;                                       // tang moi lan ket noi lai de bo goi cu

        public EspLink(Settings s) { set = s; }

        public void Start()
        {
            cts = new CancellationTokenSource();
            _ = Task.Run(() => ConnectLoop(cts.Token));
            _ = Task.Run(() => SendLoop(cts.Token));
        }

        public void Stop()
        {
            try { cts?.Cancel(); } catch { }
            Cleanup();
        }

        void SetStatus(string s) { Status = s; }

        // ------------------------------------------------------------- tim va noi
        async Task ConnectLoop(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                if (!Connected)
                {
                    try { await ConnectOnce(ct); }
                    catch (Exception e) { Log.Add("BLE", "Lỗi kết nối: " + e.Message); Cleanup(); }
                }
                try { await Task.Delay(Connected ? 2000 : 3000, ct); } catch { }
            }
        }

        async Task<ulong> Scan(CancellationToken ct, int ms)
        {
            ulong found = 0;
            var w = new BluetoothLEAdvertisementWatcher { ScanningMode = BluetoothLEScanningMode.Active };
            var done = new TaskCompletionSource<bool>();
            w.Received += (s, a) =>
            {
                try
                {
                    var ad = a.Advertisement;
                    bool hit = ad.ServiceUuids.Contains(Proto.Svc) || string.Equals(ad.LocalName, "NaviMusic", StringComparison.Ordinal)
                               || (set.LastAddr != 0 && a.BluetoothAddress == set.LastAddr);
                    if (hit && found == 0) { found = a.BluetoothAddress; done.TrySetResult(true); }
                }
                catch { }
            };
            w.Start();
            try { await Task.WhenAny(done.Task, Task.Delay(ms, ct)); } catch { }
            try { w.Stop(); } catch { }
            return found;
        }

        async Task ConnectOnce(CancellationToken ct)
        {
            SetStatus("Đang tìm ESP32…");
            ulong addr = await Scan(ct, 12000);
            if (addr == 0) { SetStatus("Chưa thấy ESP32 (bật ESP32 và Bluetooth)"); return; }
            SetStatus("Đang nối ESP32…");
            dev = await BluetoothLEDevice.FromBluetoothAddressAsync(addr);
            if (dev == null) { SetStatus("Không mở được thiết bị"); return; }
            var sr = await dev.GetGattServicesForUuidAsync(Proto.Svc, BluetoothCacheMode.Uncached);
            if (sr.Status != GattCommunicationStatus.Success || sr.Services.Count == 0) { SetStatus("ESP32 không trả lời (" + sr.Status + ")"); Cleanup(); return; }
            svc = sr.Services[0];
            var cr = await svc.GetCharacteristicsAsync(BluetoothCacheMode.Uncached);
            if (cr.Status != GattCommunicationStatus.Success) { SetStatus("Không đọc được đặc tính BLE"); Cleanup(); return; }
            ch.Clear();
            foreach (var c in cr.Characteristics) ch[c.Uuid] = c;
            if (!ch.ContainsKey(Proto.Ctrl) || !ch.ContainsKey(Proto.Cfg) || !ch.ContainsKey(Proto.Media)) { SetStatus("Firmware ESP32 không đúng"); Cleanup(); return; }

            try
            {
                session = await GattSession.FromDeviceIdAsync(dev.BluetoothDeviceId);
                session.MaintainConnection = true;
                Mtu = session.MaxPduSize;
                session.MaxPduSizeChanged += (s, a) => { try { Mtu = s.MaxPduSize; } catch { } };
            }
            catch (Exception e) { Log.Add("BLE", "GattSession: " + e.Message); Mtu = 23; }

            var ctrl = ch[Proto.Ctrl];
            ctrl.ValueChanged += OnCtrl;
            var st = await ctrl.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue.Notify);
            if (st != GattCommunicationStatus.Success) { SetStatus("Không đăng ký được thông báo (" + st + ")"); Cleanup(); return; }

            dev.ConnectionStatusChanged += OnConnStatus;
            Address = addr; DeviceName = dev.Name ?? "NaviMusic";
            if (set.LastAddr != addr) { set.LastAddr = addr; set.Save(); }
            Interlocked.Increment(ref gen);
            Connected = true;
            SetStatus("Đã nối " + DeviceName);
            Log.Add("BLE", "Đã nối ESP32 " + addr.ToString("X12") + " MTU " + Mtu);
            ConnectedChanged?.Invoke(true);
        }

        void OnConnStatus(BluetoothLEDevice d, object o)
        {
            if (d.ConnectionStatus == BluetoothConnectionStatus.Disconnected && Connected)
            {
                Log.Add("BLE", "ESP32 ngắt kết nối");
                Cleanup();
            }
        }

        void OnCtrl(GattCharacteristic c, GattValueChangedEventArgs a)
        {
            try
            {
                CryptographicBuffer.CopyToByteArray(a.CharacteristicValue, out byte[] b);
                string s = System.Text.Encoding.UTF8.GetString(b ?? new byte[0]).Trim();
                if (s.Length > 0) Command?.Invoke(s);
            }
            catch (Exception e) { Log.Add("BLE", "Lỗi đọc CTRL: " + e.Message); }
        }

        void Cleanup()
        {
            bool was = Connected;
            Connected = false;
            lock (qs) foreach (var q in qs) q.Clear();
            try { if (ch.TryGetValue(Proto.Ctrl, out var c)) c.ValueChanged -= OnCtrl; } catch { }
            ch.Clear();
            try { if (dev != null) dev.ConnectionStatusChanged -= OnConnStatus; } catch { }
            try { svc?.Dispose(); } catch { }
            try { session?.Dispose(); } catch { }
            try { dev?.Dispose(); } catch { }
            svc = null; session = null; dev = null;
            if (was) { SetStatus("Mất kết nối, đang tìm lại…"); ConnectedChanged?.Invoke(false); }
        }

        // ------------------------------------------------------------- gui
        public bool Has(Guid uuid) => ch.ContainsKey(uuid);

        public void Send(Guid uuid, byte[] data, Q q = Q.Hi) => Send(uuid, new[] { data }, q);

        public void Send(Guid uuid, IEnumerable<byte[]> data, Q q)
        {
            if (!Connected || !ch.TryGetValue(uuid, out var c)) return;
            lock (qs) foreach (var d in data) qs[(int)q].Add((c, d));
            wake.Release();
        }

        public void Cfg(string s) => Send(Proto.Cfg, System.Text.Encoding.ASCII.GetBytes(s), Q.Hi);

        public void Clear(Q q) { lock (qs) qs[(int)q].Clear(); }

        public int Pending(Q q) { lock (qs) return qs[(int)q].Count; }

        async Task SendLoop(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                (GattCharacteristic c, byte[] d) item = (null, null);
                lock (qs)
                {
                    foreach (var q in qs) if (q.Count > 0) { item = q[0]; q.RemoveAt(0); break; }
                }
                if (item.c == null)
                {
                    try { await wake.WaitAsync(500, ct); } catch { }
                    continue;
                }
                if (!Connected) continue;
                try
                {
                    var r = await item.c.WriteValueWithResultAsync(CryptographicBuffer.CreateFromByteArray(item.d), GattWriteOption.WriteWithoutResponse);
                    if (r.Status != GattCommunicationStatus.Success) Log.Add("BLE", "Gửi lỗi: " + r.Status);
                }
                catch (Exception e)
                {
                    Log.Add("BLE", "Gửi lỗi: " + e.Message);
                    await Task.Delay(200);
                }
            }
        }
    }
}
