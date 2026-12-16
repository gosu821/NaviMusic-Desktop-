using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.WebSockets;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32;
using NaviMusic.Core;

namespace NaviMusicDesktop
{
    /// <summary>
    /// Noi voi ytm-rs (https://github.com/grapedjuice/ytm-rs) qua cong dieu khien cua no: ws://127.0.0.1:26540
    /// (trong ytm-rs: Settings › Connections › Stream Deck). Nhan bai dang phat + hang cho, gui phat/dung/bai sau/them bai.
    /// Tim bai: goi thang YouTube Music (InnerTube) giong ytm-rs, roi mo link bai bang ytm-rs de phat ngay.
    /// </summary>
    public sealed class YtmRs
    {
        public bool Connected { get; private set; }
        public YtmSnap Snap { get; private set; }
        public DateTime SnapAt { get; private set; }
        public string Status { get; private set; } = "Chưa nối ytm-rs";
        public event Action Changed;

        ClientWebSocket ws;
        bool oldWarned;
        public bool HasQueue => Connected && Snap != null && Snap.HasQueue;
        CancellationTokenSource cts;
        readonly SemaphoreSlim sendLock = new SemaphoreSlim(1, 1);

        public void Start()
        {
            cts = new CancellationTokenSource();
            _ = Task.Run(() => Loop(cts.Token));
        }

        public void Stop() { try { cts?.Cancel(); ws?.Abort(); } catch { } }

        async Task Loop(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                try
                {
                    ws = new ClientWebSocket();
                    using (var to = new CancellationTokenSource(3000))
                    using (var both = CancellationTokenSource.CreateLinkedTokenSource(ct, to.Token))
                        await ws.ConnectAsync(new Uri("ws://127.0.0.1:" + Ytm.Port), both.Token);
                    Connected = true; Status = "Đã nối ytm-rs";
                    oldWarned = false;
                    Log.Add("YTM-RS", "Đã nối ytm-rs");
                    var buf = new byte[65536];
                    var msg = new MemoryStream();
                    while (ws.State == WebSocketState.Open && !ct.IsCancellationRequested)
                    {
                        var r = await ws.ReceiveAsync(new ArraySegment<byte>(buf), ct);
                        if (r.MessageType == WebSocketMessageType.Close) break;
                        msg.Write(buf, 0, r.Count);
                        if (!r.EndOfMessage) continue;
                        string json = Encoding.UTF8.GetString(msg.ToArray()); msg.SetLength(0);
                        try
                        {
                            var s = Ytm.ParseSnapshot(json);
                            if (s != null)
                            {
                                Snap = s; SnapAt = DateTime.Now;
                                Status = s.HasQueue ? "Đã nối ytm-rs" : "Đã nối ytm-rs bản cũ: chưa có Tiếp theo và Thêm vào hàng chờ. Lên bản nightly: ytm-rs › Settings › About › Updates.";
                                if (!s.HasQueue && !oldWarned) { oldWarned = true; Log.Add("YTM-RS", "Bản ytm-rs chưa gửi hàng chờ (cần 0.4.3 nightly trở lên)"); }
                                Changed?.Invoke();
                            }
                        }
                        catch (Exception e) { Log.Add("YTM-RS", "JSON lỗi: " + e.Message); }
                    }
                }
                catch { }
                bool was = Connected;
                Connected = false; Snap = null;
                Status = Exe() == null ? "Chưa cài ytm-rs" : "Chưa nối ytm-rs: mở ytm-rs, bật Settings › Connections › Stream Deck";
                if (was) { Log.Add("YTM-RS", "Mất kết nối ytm-rs"); Changed?.Invoke(); }
                try { ws?.Dispose(); } catch { }
                try { await Task.Delay(3000, ct); } catch { }
            }
        }

        public async Task Send(string json)
        {
            var w = ws;
            if (!Connected || w == null || w.State != WebSocketState.Open) return;
            await sendLock.WaitAsync();
            try { await w.SendAsync(new ArraySegment<byte>(Encoding.UTF8.GetBytes(json)), WebSocketMessageType.Text, true, CancellationToken.None); }
            catch (Exception e) { Log.Add("YTM-RS", "Gửi lỗi: " + e.Message); }
            finally { sendLock.Release(); }
        }

        /// <summary>Vi tri dang phat (ms), tinh tien theo thoi gian tu lan nhan cuoi.</summary>
        public long PosMs()
        {
            var s = Snap; if (s == null) return 0;
            long p = s.PositionSec * 1000 + (s.Playing ? (long)(DateTime.Now - SnapAt).TotalMilliseconds : 0);
            return s.DurationSec > 0 ? Math.Min(p, s.DurationSec * 1000) : p;
        }

        // ------------------------------------------------------------ mo ytm-rs / phat 1 bai
        /// <summary>Duong dan ytm-rs.exe (bo cai dang ky link ytm-rs:// trong HKCU/HKLM).</summary>
        public static string Exe()
        {
            foreach (var root in new[] { Registry.CurrentUser, Registry.LocalMachine })
            {
                try
                {
                    using (var k = root.OpenSubKey(@"Software\Classes\ytm-rs\shell\open\command"))
                    {
                        var m = Regex.Match(k?.GetValue("") as string ?? "", "^\"([^\"]+)\"");
                        if (m.Success && File.Exists(m.Groups[1].Value)) return m.Groups[1].Value;
                    }
                }
                catch { }
            }
            try                                           // ban portable (vd E:\ytm-rs) khong dang ky link: lay duong dan tu tien trinh dang chay
            {
                foreach (var pr in Process.GetProcessesByName("ytm-rs"))
                    using (pr) { string f = pr.MainModule?.FileName; if (f != null && File.Exists(f)) return f; }
            }
            catch { }
            string p = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "ytm-rs", "ytm-rs.exe");
            return File.Exists(p) ? p : null;
        }

        public static bool Open(string arg = null)
        {
            string exe = Exe();
            if (exe == null) return false;
            var psi = new ProcessStartInfo(exe) { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(exe) };
            if (!string.IsNullOrEmpty(arg)) psi.ArgumentList.Add(arg);
            Process.Start(psi);
            return true;
        }

        /// <summary>Phat ngay 1 bai: mo link bai bang ytm-rs (ban dang chay nhan link qua named pipe). Khong co exe thi them vao sau bai dang phat roi chuyen bai.</summary>
        public async Task PlayNow(string id)
        {
            if (Open("https://music.youtube.com/watch?v=" + id)) return;
            await Send(Ytm.Enqueue(id, true));
            await Task.Delay(600);
            await Send(Ytm.Cmd("next"));
        }

        // ------------------------------------------------------------ tim bai
        static readonly HttpClient http = new HttpClient(new HttpClientHandler { AutomaticDecompression = DecompressionMethods.All }) { Timeout = TimeSpan.FromSeconds(15) };
        const string Origin = "https://music.youtube.com";
        const string UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

        public static async Task<List<YtmSong>> Search(string q)
        {
            using (var rq = new HttpRequestMessage(HttpMethod.Post, Origin + "/youtubei/v1/search?prettyPrint=false"))
            {
                rq.Content = new StringContent(Ytm.SearchBody(q), Encoding.UTF8, "application/json");
                rq.Headers.TryAddWithoutValidation("User-Agent", UA);
                rq.Headers.TryAddWithoutValidation("Origin", Origin);
                rq.Headers.TryAddWithoutValidation("X-Origin", Origin);
                rq.Headers.TryAddWithoutValidation("Referer", Origin + "/");
                rq.Headers.TryAddWithoutValidation("X-YouTube-Client-Name", "67");
                rq.Headers.TryAddWithoutValidation("X-YouTube-Client-Version", Ytm.ClientVersion);
                rq.Headers.TryAddWithoutValidation("Cookie", "SOCS=CAISAiAD");
                using (var r = await http.SendAsync(rq))
                {
                    if (!r.IsSuccessStatusCode) throw new Exception("YouTube Music HTTP " + (int)r.StatusCode);
                    return Ytm.ParseSearch(await r.Content.ReadAsStringAsync());
                }
            }
        }

        static readonly Dictionary<string, byte[]> imgCache = new Dictionary<string, byte[]>();

        /// <summary>Tai anh (bia bai, anh nho ket qua tim), co bo nho dem.</summary>
        public static async Task<byte[]> Image(string url)
        {
            if (string.IsNullOrEmpty(url)) return null;
            lock (imgCache) if (imgCache.TryGetValue(url, out var b)) return b;
            try
            {
                var bytes = await http.GetByteArrayAsync(url);
                lock (imgCache) { if (imgCache.Count > 200) imgCache.Clear(); imgCache[url] = bytes; }
                return bytes;
            }
            catch { return null; }
        }
    }
}
