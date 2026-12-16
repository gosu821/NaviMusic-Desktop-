using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using NaviMusic.Core;

namespace NaviMusicDesktop
{
    /// <summary>
    /// Bo nao cua app: dua nhac Windows, anh bia, loi bai hat, thong so may, gio va anh man cho sang ESP32;
    /// nhan lenh tu ESP32 (phat/dung, bai truoc/sau, am luong); cap nhat firmware ESP32 qua BLE.
    /// </summary>
    public sealed class Desk
    {
        public readonly Settings S;
        public readonly EspLink Link;
        public readonly MediaWatcher Media = new MediaWatcher();
        public readonly YtmRs Yt = new YtmRs();
        /// <summary>Bai dang phat: tu ytm-rs (co hang cho => biet bai tiep theo) neu dang dung, khong thi tu bo dieu khien media cua Windows.</summary>
        public NowPlaying Now { get; private set; } = new NowPlaying();
        public bool FromYtm { get; private set; }
        string ytThumbKey = ""; byte[] ytThumb; bool ytThumbBusy;

        public byte[] Thumb(string key) => FromYtm ? (key == ytThumbKey ? ytThumb : null) : Media.Thumb(key);
        readonly ConcurrentQueue<string> cmds = new ConcurrentQueue<string>();
        CancellationTokenSource cts;

        // ---- trang thai cho giao dien
        public string EspFw = "";
        /// <summary>Phien ban de hien / so: so ESP32 bao; chua bao ma co kenh OTA => 8.36 (ban OTA dau tien, hay mat tin FWV).</summary>
        public string EspVer => EspFw.Length > 0 ? EspFw : (Link.Connected && Link.Has(Proto.Ota) ? "8.36" : "");
        public bool Land;
        public int Vol = -1, Cpu = -1, Ram = -1, Bat = -1;
        public bool Chg;
        public string CoverStatus = "", LyrStatus = "", SaverStatus = "", OtaStatus = "";
        public bool OtaBusy;
        public int AodPoolKb;
        public List<LrcLine> LyrLines;

        public Desk(Settings s) { S = s; Link = new EspLink(s); }

        public void Start()
        {
            Link.Command += c => cmds.Enqueue(c);
            Link.ConnectedChanged += on => { if (on) cmds.Enqueue("#CONNECTED"); };
            cts = new CancellationTokenSource();
            _ = Task.Run(() => Loop(cts.Token));
            Link.Start();
            Yt.Start();
        }

        public void Stop()
        {
            try { if (Link.Connected) { Link.Cfg("PC0"); Thread.Sleep(150); } } catch { }
            try { cts?.Cancel(); } catch { }
            Yt.Stop();
            Link.Stop();
        }

        async Task Loop(CancellationToken ct)
        {
            await Media.Init();
            DateTime mediaAt = DateTime.MinValue, statsAt = DateTime.MinValue;
            while (!ct.IsCancellationRequested)
            {
                try
                {
                    while (cmds.TryDequeue(out string c)) await Handle(c);
                    var now = DateTime.Now;
                    if (now - statsAt > TimeSpan.FromSeconds(3)) { statsAt = now; StatsTick(); }
                    if (now - mediaAt > TimeSpan.FromMilliseconds(500)) { mediaAt = now; await MediaTick(); }
                    if (Link.Connected)
                    {
                        CoverTick();
                        LyrTick();
                        SaverTick();
                        OtaWatch();
                        if (now - clockAt > TimeSpan.FromMinutes(10)) { clockAt = now; Link.Cfg(Proto.Clock(DateTimeOffset.Now)); }
                    }
                }
                catch (Exception e) { Log.Add("APP", "Lỗi: " + e.Message); }
                try { await Task.Delay(200, ct); } catch { }
            }
        }

        DateTime clockAt = DateTime.MinValue;

        void OnConnected()
        {
            Link.Cfg("PC1");                                   // ESP32: ket noi nay la laptop => desktop mode
            Link.Cfg("FV");                                    // hoi phien ban firmware
            EspFw = "";
            Link.Cfg(Proto.Clock(DateTimeOffset.Now)); clockAt = DateTime.Now;
            lastMedia = ""; coverKey = ""; coverDone = false; lyrSentKey = ""; aodSig = ""; statsSent = ""; statsSentAt = DateTime.MinValue;
            aodQueue = null; OtaReset();
        }

        // ------------------------------------------------------------ lenh tu ESP32
        async Task Handle(string c)
        {
            if (c == "#CONNECTED") { OnConnected(); return; }
            var (name, arg) = Cmd.Parse(c);
            switch (name)
            {
                case "PLAY_PAUSE": if (FromYtm) await Yt.Send(Ytm.Cmd("toggle")); else await Media.PlayPause(); break;
                case "NEXT": if (FromYtm) await Yt.Send(Ytm.Cmd("next")); else await Media.Next(); break;
                case "PREV": if (FromYtm) await Yt.Send(Ytm.Cmd("prev")); else await Media.Prev(); break;
                case "VOL_UP": SendVol(Volume.Step(1)); break;
                case "VOL_DOWN": SendVol(Volume.Step(-1)); break;
                case "VOLS": if (int.TryParse(arg.TrimStart('+'), out int n)) SendVol(Volume.Step(Math.Clamp(n, -5, 5))); break;
                case "SYNC": lastMedia = ""; coverKey = ""; lyrSentKey = ""; Log.Add("ESP32", "Yêu cầu nạp lại nhạc"); break;
                case "ACK": CoverAck(arg); break;
                case "AODACK": AodAck(arg); break;
                case "OTA": OtaMsg(arg); break;
                case "FWV": EspFw = arg.Trim(); Log.Add("ESP32", "Firmware " + EspFw); break;
                case "AODS": { var p = arg.Split(':'); if (p.Length >= 5 && int.TryParse(p[4], out int kb)) AodPoolKb = kb; } break;
                default:
                    if (name.StartsWith("ROT") && name.Length == 4 && char.IsDigit(name[3]))
                    {
                        bool l = ((name[3] - '0') & 1) == 1;
                        if (l != Land) { Land = l; coverKey = ""; }      // xoay man: gui lai anh bia dung kich thuoc
                    }
                    break;
            }
        }

        void SendVol(int v) { Vol = v; if (v >= 0) Link.Cfg("V" + v); }

        public void PlayPause() => cmds.Enqueue("PLAY_PAUSE");
        public void Next() => cmds.Enqueue("NEXT");
        public void Prev() => cmds.Enqueue("PREV");

        // ------------------------------------------------------------ thong so
        string statsSent = ""; DateTime statsSentAt = DateTime.MinValue;

        void StatsTick()
        {
            Cpu = Stats.Cpu(); Ram = Stats.Ram();
            var (b, ch) = Stats.Battery(); Bat = b; Chg = ch;
            if (Vol < 0) Vol = Volume.Get();
            if (!Link.Connected) return;
            int cpu5 = (int)Math.Round(Cpu / 5.0) * 5;               // lam tron 5% => ESP32 it phai ve lai
            string s = Proto.Stats(cpu5, Ram, Bat, Chg);
            if (s != statsSent || DateTime.Now - statsSentAt > TimeSpan.FromSeconds(30)) { statsSent = s; statsSentAt = DateTime.Now; Link.Cfg(s); }
        }

        // ------------------------------------------------------------ nhac
        string lastMedia = "", trackKey = "";
        DateTime trackAt;

        async Task MediaTick()
        {
            var g = await Media.Poll();
            var y = Yt.Snap;
            FromYtm = Yt.Connected && y != null && y.Title.Length > 0 && (y.Playing || !g.Playing);
            var n = g;
            if (FromYtm)
            {
                n = new NowPlaying
                {
                    Title = y.Title, Artist = y.Artist, Album = y.Album, App = "ytm-rs", Playing = y.Playing,
                    PosMs = Yt.PosMs(), PosAt = DateTimeOffset.Now, DurMs = y.DurationSec * 1000,
                    NextTitle = y.Next?.Title, NextArtist = y.Next?.Artist,
                };
                if (n.Key != ytThumbKey && !ytThumbBusy)
                {
                    ytThumbBusy = true; string key = n.Key, url = y.CoverUrl;
                    _ = Task.Run(async () => { var b = await YtmRs.Image(url); ytThumb = b; ytThumbKey = key; ytThumbBusy = false; });
                }
            }
            Now = n;
            if (n.Key != trackKey) { trackKey = n.Key; trackAt = DateTime.Now; }
            if (!Link.Connected) return;
            string line = Proto.MediaLine(n.Title, n.Artist, n.NextTitle, n.NextArtist, n.Playing);
            if (line != lastMedia) { lastMedia = line; Link.Send(Proto.Media, Encoding.ASCII.GetBytes(line)); }
        }

        // ------------------------------------------------------------ anh bia
        string coverKey = ""; bool coverDone; byte coverFrame; byte[] coverJpg; int coverTries; DateTime coverSentAt; bool coverWait;

        void CoverTick()
        {
            var n = Now;
            if (n.Key != coverKey)
            {
                coverKey = n.Key; coverDone = false; coverJpg = null; coverTries = 0; coverWait = false;
                coverFrame++;
                Link.Clear(EspLink.Q.Bulk);
                Link.Send(Proto.Cover, Proto.ImageFrames(coverFrame, null, Link.Mtu), EspLink.Q.Bulk);   // xoa anh bai cu
                CoverStatus = string.IsNullOrEmpty(n.Title) ? "Chưa có bài đang phát" : "Đang lấy ảnh bìa…";
                return;
            }
            if (coverDone || string.IsNullOrEmpty(n.Title)) return;
            if (coverWait)
            {
                if (DateTime.Now - coverSentAt < TimeSpan.FromSeconds(6)) return;
                coverWait = false;
                if (coverTries >= 3) { coverDone = true; CoverStatus = "ESP32 không xác nhận ảnh bìa"; return; }
            }
            if (coverJpg == null)
            {
                if (DateTime.Now - trackAt < TimeSpan.FromMilliseconds(800)) return;     // cho trinh phat nap anh
                var th = Thumb(n.Key);
                if (th == null)
                {
                    if (DateTime.Now - trackAt > TimeSpan.FromSeconds(8)) { coverDone = true; CoverStatus = "Trình phát không có ảnh bìa"; }
                    return;
                }
                int size = Land ? 288 : 320;
                try { coverJpg = ImageUtil.Fill(th, size, size, 60000); }
                catch (Exception e) { coverDone = true; CoverStatus = "Ảnh bìa lỗi: " + e.Message; return; }
            }
            coverTries++; coverFrame++;
            Link.Send(Proto.Cover, Proto.ImageFrames(coverFrame, coverJpg, Link.Mtu), EspLink.Q.Bulk);
            coverWait = true; coverSentAt = DateTime.Now;
            CoverStatus = "Đang gửi ảnh bìa (" + coverJpg.Length / 1024 + " KB)";
        }

        void CoverAck(string arg)
        {
            var p = arg.Split(':');                      // C:<frame>:<1|0>
            if (p.Length < 3 || p[0] != "C" || !int.TryParse(p[1], out int f) || (byte)f != coverFrame || !coverWait) return;
            coverWait = false;
            if (p[2] == "1") { coverDone = true; CoverStatus = "Đã gửi ảnh bìa"; }
        }

        // ------------------------------------------------------------ loi bai hat
        string lyrKey = "", lyrSentKey = ""; byte lyrId; bool lyrBusy;
        long lyrSyncPos; bool lyrSyncPlaying; DateTime lyrSyncAt;

        void LyrTick()
        {
            var n = Now;
            if (!S.Lyrics || string.IsNullOrEmpty(n.Title))
            {
                if (lyrSentKey != "off") { lyrSentKey = "off"; lyrKey = ""; LyrLines = null; Link.Send(Proto.Lyr, Proto.LyrClear(lyrId), EspLink.Q.Lyr); LyrStatus = S.Lyrics ? "" : "Đã tắt lời bài hát"; }
                return;
            }
            if (n.Key != lyrKey && !lyrBusy && DateTime.Now - trackAt > TimeSpan.FromMilliseconds(600))
            {
                lyrKey = n.Key; lyrBusy = true; LyrLines = null; lyrId++;
                Link.Clear(EspLink.Q.Lyr);
                Link.Send(Proto.Lyr, Proto.LyrClear(lyrId), EspLink.Q.Lyr);
                lyrSentKey = "";
                LyrStatus = "Đang tra lời…";
                string key = n.Key, t = n.Title, a = n.Artist, al = n.Album; long d = n.DurMs;
                _ = Task.Run(async () =>
                {
                    try
                    {
                        var (lines, src) = await Lyrics.Fetch(t, a, al, d);
                        if (key != lyrKey) return;
                        LyrLines = lines;
                        LyrStatus = lines == null ? "Không có lời có thời gian cho bài này" : src + " · " + lines.Count + " dòng";
                    }
                    catch (Exception e) { LyrStatus = "Lỗi tra lời: " + e.Message; }
                    finally { lyrBusy = false; }
                });
                return;
            }
            if (lyrBusy || LyrLines == null || n.Key != lyrKey) return;
            if (lyrSentKey != lyrKey)
            {
                Link.Send(Proto.Lyr, Proto.LyrAll(lyrId, LyrLines, Link.Mtu), EspLink.Q.Lyr);
                lyrSentKey = lyrKey; lyrSyncAt = DateTime.MinValue;
                return;
            }
            if (Link.Pending(EspLink.Q.Lyr) > 0) return;
            long pos = n.PosNow();
            long est = lyrSyncPos + (lyrSyncPlaying ? (long)(DateTime.Now - lyrSyncAt).TotalMilliseconds : 0);
            if (lyrSyncAt == DateTime.MinValue || n.Playing != lyrSyncPlaying || Math.Abs(est - pos) > 350 || DateTime.Now - lyrSyncAt > TimeSpan.FromSeconds(4))
            {
                lyrSyncAt = DateTime.Now; lyrSyncPos = pos; lyrSyncPlaying = n.Playing;
                Link.Send(Proto.Lyr, Proto.LyrSync(lyrId, pos, n.Playing), EspLink.Q.Lyr);
            }
        }

        // ------------------------------------------------------------ man cho
        string aodSig = ""; bool aodBuilding; DateTime sigAt = DateTime.MinValue;
        List<(int item, int orient, byte[] jpg)> aodQueue; int aodIdx, aodTries; byte aodSeq; DateTime aodSentAt; bool aodWait; string aodWant = "";

        public void SaverChanged() { aodSig = ""; }

        string Sig()
        {
            var sb = new StringBuilder();
            sb.Append(S.SaverMode).Append('|').Append(S.SaverSec);
            foreach (var p in SaverFiles()) { sb.Append('|').Append(p); try { sb.Append('@').Append(File.GetLastWriteTimeUtc(p).Ticks); } catch { } }
            return sb.ToString();
        }

        public List<string> SaverFiles()
        {
            if (S.SaverMode == 1) { string w = Wallpaper.Current(); return w.Length > 0 ? new List<string> { w } : new List<string>(); }
            if (S.SaverMode == 2) return S.SaverImages.Where(File.Exists).Take(20).ToList();
            return new List<string>();
        }

        void SaverTick()
        {
            if (aodQueue != null) { AodPump(); return; }
            if (aodBuilding || DateTime.Now - sigAt < TimeSpan.FromSeconds(aodSig.Length == 0 ? 0 : 15)) return;
            sigAt = DateTime.Now;
            string sig = Sig();
            if (sig == aodSig) return;
            aodBuilding = true;
            int mode = S.SaverMode, sec = S.SaverSec;
            var files = SaverFiles();
            int poolKb = AodPoolKb;
            _ = Task.Run(() =>
            {
                try
                {
                    var q = new List<(int, int, byte[])>();
                    long budget = (poolKb > 0 ? poolKb : 2048) * 1024L - 64 * 1024;
                    long used = 0; int item = 0, skipped = 0;
                    foreach (var f in files)
                    {
                        byte[] l, p;
                        try { l = ImageUtil.FillFile(f, 480, 320, 70000); p = ImageUtil.FillFile(f, 320, 480, 70000); }
                        catch { skipped++; continue; }
                        if (used + l.Length + p.Length > budget || q.Count + 2 > 64) { skipped++; continue; }
                        q.Add((item, 0, l)); q.Add((item, 1, p)); used += l.Length + p.Length; item++;
                    }
                    Link.Cfg(mode == 0 || q.Count == 0 ? "DK0" : "DK1");
                    Link.Cfg("AS" + Math.Clamp(sec, 5, 3600));
                    Link.Send(Proto.Aod, Proto.AodClear(), EspLink.Q.Bulk);
                    aodWant = sig;
                    if (mode == 0) { aodSig = sig; SaverStatus = "Màn chờ: đồng hồ"; }
                    else if (q.Count == 0) { aodSig = sig; SaverStatus = mode == 1 ? "Không đọc được ảnh nền Windows, dùng đồng hồ" : "Chưa chọn ảnh, dùng đồng hồ"; }
                    else
                    {
                        aodIdx = 0; aodTries = 0; aodWait = false; aodQueue = q;
                        SaverStatus = "Đang gửi ảnh màn chờ 0/" + q.Count + " (" + used / 1024 + " KB)" + (skipped > 0 ? ", bỏ qua " + skipped + " ảnh" : "");
                    }
                }
                catch (Exception e) { SaverStatus = "Lỗi chuẩn bị ảnh: " + e.Message; aodSig = sig; }
                finally { aodBuilding = false; }
            });
        }

        void AodPump()
        {
            var q = aodQueue;
            if (q == null) return;
            if (aodWait)
            {
                if (DateTime.Now - aodSentAt < TimeSpan.FromSeconds(8)) return;
                aodWait = false;
                if (aodTries >= 3) { aodIdx++; aodTries = 0; }
            }
            if (aodIdx >= q.Count) { aodQueue = null; aodSig = aodWant; SaverStatus = "Đã gửi " + q.Count / 2 + " ảnh màn chờ lên ESP32"; return; }
            if (Link.Pending(EspLink.Q.Bulk) > 0) return;
            var (item, orient, jpg) = q[aodIdx];
            if (aodTries == 0) aodSeq++;                     // gui lai giu nguyen seq: ESP32 nhan ra ban trung
            aodTries++;
            Link.Send(Proto.Aod, Proto.AodFrames(aodSeq, item, orient, 1000, jpg, Link.Mtu), EspLink.Q.Bulk);
            aodWait = true; aodSentAt = DateTime.Now;
        }

        void AodAck(string arg)
        {
            var p = arg.Split(':');                         // <seq>:<1|0>
            if (aodQueue == null || p.Length < 2 || !int.TryParse(p[0], out int s) || (byte)s != aodSeq) return;
            aodWait = false;
            if (p[1] == "1") { aodIdx++; aodTries = 0; SaverStatus = "Đang gửi ảnh màn chờ " + aodIdx + "/" + aodQueue.Count; }
        }

        // ------------------------------------------------------------ cap nhat firmware ESP32 qua BLE
        byte[] otaBin; int otaSent, otaAcked; DateTime otaAckAt;

        void OtaReset() { if (OtaBusy) { OtaBusy = false; otaBin = null; OtaStatus = "Mất kết nối khi đang gửi firmware. ESP32 vẫn chạy bản cũ."; } }

        public void StartFwOta(byte[] bin)
        {
            if (OtaBusy) return;
            if (!Link.Connected) { OtaStatus = "ESP32 chưa kết nối"; return; }
            if (!Link.Has(Proto.Ota)) { OtaStatus = "Firmware trên ESP32 chưa hỗ trợ cập nhật qua Bluetooth"; return; }
            otaBin = bin; otaSent = 0; otaAcked = 0; otaAckAt = DateTime.Now; OtaBusy = true;
            OtaStatus = "Đang chờ ESP32 sẵn sàng…";
            Link.Clear(EspLink.Q.Ota);
            Link.Send(Proto.Ota, Proto.OtaBegin(bin.Length, Updater.Md5Hex(bin)), EspLink.Q.Ota);
            Log.Add("CẬP NHẬT", "Gửi firmware " + bin.Length / 1024 + " KB sang ESP32");
        }

        void OtaFill()
        {
            var b = otaBin; if (b == null) return;
            var list = new List<byte[]>();
            while (otaSent < b.Length && otaSent - otaAcked < 16 * 1024)
            {
                var p = Proto.OtaData(b, otaSent, Link.Mtu); list.Add(p); otaSent += p.Length - 5;
            }
            if (list.Count > 0) Link.Send(Proto.Ota, list, EspLink.Q.Ota);
        }

        void OtaStop(string msg) { OtaBusy = false; otaBin = null; Link.Clear(EspLink.Q.Ota); OtaStatus = msg; Log.Add("CẬP NHẬT", msg); }

        void OtaMsg(string m)
        {
            if (!OtaBusy) return;
            var b = otaBin;
            if (m == "R") { otaAckAt = DateTime.Now; OtaStatus = "Đang gửi firmware: 0%"; OtaFill(); }
            else if (m.StartsWith("A:"))
            {
                if (int.TryParse(m.Substring(2), out int a)) otaAcked = a;
                otaAckAt = DateTime.Now;
                if (b != null) OtaStatus = "Đang gửi firmware: " + (long)otaAcked * 100 / b.Length + "%";
                OtaFill();
            }
            else if (m == "OK") OtaStop("Đã cập nhật ESP32, đang khởi động lại…");
            else if (m.StartsWith("E:")) OtaStop("ESP32 báo lỗi: " + m.Substring(2) + ". ESP32 vẫn chạy bản cũ.");
        }

        void OtaWatch()
        {
            if (!OtaBusy) return;
            var now = DateTime.Now;
            if (now - otaAckAt > TimeSpan.FromSeconds(40))
            {
                Link.Clear(EspLink.Q.Ota); Link.Send(Proto.Ota, Proto.OtaAbort(), EspLink.Q.Ota);
                OtaStop("ESP32 không phản hồi, đã hủy cập nhật. ESP32 vẫn chạy bản cũ.");
            }
            else if (now - otaAckAt > TimeSpan.FromSeconds(3) && otaSent > otaAcked)
            {
                Link.Clear(EspLink.Q.Ota);
                otaSent = otaAcked; otaAckAt = now;
                OtaFill();
            }
        }
    }
}
