using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace NaviMusic.Core
{
    /// <summary>Goi BLE gui sang ESP32 (cung dinh dang voi app Android NaviMusic Bridge).</summary>
    public static class Proto
    {
        public static readonly Guid Svc = U("1");
        public static readonly Guid Media = U("3");
        public static readonly Guid Ctrl = U("4");
        public static readonly Guid Cover = U("8");
        public static readonly Guid Cfg = U("9");
        public static readonly Guid Aod = U("a");
        public static readonly Guid Lyr = U("c");
        public static readonly Guid Ota = U("d");
        static Guid U(string n) => Guid.Parse("7a5c000" + n + "-6d1e-4f3a-9b52-0c3d8e1f2a10");

        /// <summary>Bo dau tieng Viet, chi giu ASCII in duoc, bo '|', cat do dai. Rong => "-" neu dash.</summary>
        public static string Ascii(string s, int max, bool dash)
        {
            if (string.IsNullOrWhiteSpace(s)) return dash ? "-" : "";
            string n = s.Normalize(NormalizationForm.FormD);
            var sb = new StringBuilder();
            foreach (char ch0 in n)
            {
                char ch = ch0 == 'đ' ? 'd' : (ch0 == 'Đ' ? 'D' : ch0);
                if (CharUnicodeInfo.GetUnicodeCategory(ch) == UnicodeCategory.NonSpacingMark) continue;
                if (ch >= 32 && ch <= 126 && ch != '|') sb.Append(ch);
            }
            string o = sb.ToString().Trim();
            if (o.Length > max) o = o.Substring(0, max);
            return o.Length == 0 && dash ? "-" : o;
        }

        /// <summary>MEDIA: ten|ca si|bai tiep|ca si tiep|1/0</summary>
        public static string MediaLine(string title, string artist, string nextTitle, string nextArtist, bool playing)
        {
            if (string.IsNullOrWhiteSpace(title)) return "-|-|-|-|0";
            return Ascii(title, 70, true) + "|" + Ascii(artist, 40, true) + "|" + Ascii(nextTitle, 45, true) + "|" +
                   Ascii(nextArtist, 35, true) + "|" + (playing ? "1" : "0");
        }

        static void Le32(byte[] b, int at, int v) { b[at] = (byte)v; b[at + 1] = (byte)(v >> 8); b[at + 2] = (byte)(v >> 16); b[at + 3] = (byte)(v >> 24); }
        static void Le16(byte[] b, int at, int v) { b[at] = (byte)v; b[at + 1] = (byte)(v >> 8); }
        static int Sum(byte[] d) { uint s = 0; foreach (byte x in d) s += x; return (int)s; }
        public static int Chunk(int mtu) => Math.Clamp(mtu - 3 - 6, 14, 238);

        /// <summary>Anh bia (kenh COVER): header 25 byte [0x01,frame,total,sum,lat,lon,bearing,zoom,mpp] + goi [0x02,frame,offset,data]. jpeg null => xoa anh.</summary>
        public static List<byte[]> ImageFrames(byte frame, byte[] jpeg, int mtu)
        {
            var list = new List<byte[]>();
            var h = new byte[25];
            h[0] = 1; h[1] = frame;
            int total = jpeg?.Length ?? 0;
            Le32(h, 2, total); Le32(h, 6, jpeg == null ? 0 : Sum(jpeg));
            list.Add(h);
            if (jpeg == null) return list;
            int ch = Chunk(mtu);
            for (int off = 0; off < jpeg.Length; off += ch)
            {
                int n = Math.Min(ch, jpeg.Length - off);
                var p = new byte[6 + n];
                p[0] = 2; p[1] = frame; Le32(p, 2, off);
                Buffer.BlockCopy(jpeg, off, p, 6, n);
                list.Add(p);
            }
            return list;
        }

        public static byte[] AodClear() => new byte[] { 0x22 };

        /// <summary>Anh man cho (kenh AOD): header [0x20,seq,item,orient,delay u16,total u32,sum u32] + goi [0x21,seq,offset,data]. orient 0 = ngang 480x320, 1 = doc 320x480.</summary>
        public static List<byte[]> AodFrames(byte seq, int item, int orient, int delayMs, byte[] jpeg, int mtu)
        {
            var list = new List<byte[]>();
            var h = new byte[15];
            h[0] = 0x20; h[1] = seq; h[2] = (byte)item; h[3] = (byte)orient;
            Le16(h, 4, Math.Clamp(delayMs, 60, 60000));
            Le32(h, 6, jpeg.Length); Le32(h, 10, Sum(jpeg));
            list.Add(h);
            int ch = Chunk(mtu);
            for (int off = 0; off < jpeg.Length; off += ch)
            {
                int n = Math.Min(ch, jpeg.Length - off);
                var p = new byte[6 + n];
                p[0] = 0x21; p[1] = seq; Le32(p, 2, off);
                Buffer.BlockCopy(jpeg, off, p, 6, n);
                list.Add(p);
            }
            return list;
        }

        public static byte[] LyrClear(byte id) => new byte[] { 0x40, id };

        /// <summary>Loi bai hat: [0x41,id,tong u16,1] roi moi dong [0x42,id,idx u16,phan,tongphan, (t_ms u32 + UTF-8)].</summary>
        public static List<byte[]> LyrAll(byte id, IList<LrcLine> lines, int mtu)
        {
            int chunk = Math.Clamp(mtu - 3 - 6, 10, 230);
            var list = new List<byte[]>();
            int cnt = lines.Count;
            list.Add(new byte[] { 0x41, id, (byte)(cnt & 0xFF), (byte)((cnt >> 8) & 0xFF), 1 });
            for (int i = 0; i < cnt; i++)
            {
                byte[] tx = Encoding.UTF8.GetBytes(lines[i].Text.Normalize(NormalizationForm.FormC));
                if (tx.Length > 150)
                {
                    int n = 150;
                    while (n > 0 && (tx[n] & 0xC0) == 0x80) n--;
                    Array.Resize(ref tx, n);
                }
                int t = (int)Math.Clamp(lines[i].T, 0, int.MaxValue);
                var pl = new byte[4 + tx.Length];
                Le32(pl, 0, t);
                Buffer.BlockCopy(tx, 0, pl, 4, tx.Length);
                int parts = (pl.Length + chunk - 1) / chunk;
                for (int p = 0; p < parts; p++)
                {
                    int n = Math.Min(chunk, pl.Length - p * chunk);
                    var pk = new byte[6 + n];
                    pk[0] = 0x42; pk[1] = id; pk[2] = (byte)(i & 0xFF); pk[3] = (byte)((i >> 8) & 0xFF);
                    pk[4] = (byte)p; pk[5] = (byte)parts;
                    Buffer.BlockCopy(pl, p * chunk, pk, 6, n);
                    list.Add(pk);
                }
            }
            return list;
        }

        public static byte[] LyrSync(byte id, long posMs, bool playing)
        {
            int t = (int)Math.Clamp(posMs, 0, int.MaxValue);
            var b = new byte[7];
            b[0] = 0x43; b[1] = id; Le32(b, 2, t); b[6] = (byte)(playing ? 1 : 0);
            return b;
        }

        /// <summary>OTA: 0x01 | size LE | md5 hex 32 ky tu.</summary>
        public static byte[] OtaBegin(int size, string md5Hex)
        {
            var b = new byte[37];
            b[0] = 1; Le32(b, 1, size);
            byte[] m = Encoding.ASCII.GetBytes(md5Hex);
            Buffer.BlockCopy(m, 0, b, 5, Math.Min(32, m.Length));
            return b;
        }

        /// <summary>OTA: 0x02 | offset LE | du lieu (toi da mtu - 3 - 5).</summary>
        public static byte[] OtaData(byte[] bin, int off, int mtu)
        {
            int pay = Math.Max(15, mtu - 3 - 5);
            int n = Math.Min(pay, bin.Length - off);
            var b = new byte[5 + n];
            b[0] = 2; Le32(b, 1, off);
            Buffer.BlockCopy(bin, off, b, 5, n);
            return b;
        }

        public static byte[] OtaAbort() => new byte[] { 4 };

        /// <summary>CFG thong so laptop: DS&lt;cpu&gt;|&lt;ram&gt;|&lt;pin, -1 = khong co&gt;|&lt;sac&gt;.</summary>
        public static string Stats(int cpu, int ram, int bat, bool charging) =>
            "DS" + Math.Clamp(cpu, 0, 100) + "|" + Math.Clamp(ram, 0, 100) + "|" + (bat < 0 ? -1 : Math.Clamp(bat, 0, 100)) + "|" + (charging ? 1 : 0);

        /// <summary>CFG dong bo gio: AC&lt;epoch giay&gt;|&lt;lech mui gio, phut&gt;.</summary>
        public static string Clock(DateTimeOffset now) => "AC" + now.ToUnixTimeSeconds() + "|" + (int)now.Offset.TotalMinutes;
    }
}
