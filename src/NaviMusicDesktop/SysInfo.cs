using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Windows.Media.Control;

namespace NaviMusicDesktop
{
    /// <summary>Bai dang phat tren Windows (moi trinh phat dung bo dieu khien media cua Windows).</summary>
    public sealed class NowPlaying
    {
        public string Title = "", Artist = "", Album = "", App = "";
        public string NextTitle, NextArtist;          // bai tiep theo (chi ytm-rs biet hang cho)
        public bool Playing;
        public long PosMs, DurMs;
        public DateTimeOffset PosAt = DateTimeOffset.Now;
        public string Key => Title + "|" + Artist;
        public long PosNow() => Playing ? PosMs + (long)(DateTimeOffset.Now - PosAt).TotalMilliseconds : PosMs;
    }

    public sealed class MediaWatcher
    {
        GlobalSystemMediaTransportControlsSessionManager mgr;
        public NowPlaying Now { get; private set; } = new NowPlaying();
        string thumbKey = "";
        byte[] thumb;

        public async Task Init()
        {
            try { mgr = await GlobalSystemMediaTransportControlsSessionManager.RequestAsync(); }
            catch (Exception e) { Log.Add("NHẠC", "Không mở được bộ điều khiển media của Windows: " + e.Message); }
        }

        GlobalSystemMediaTransportControlsSession Cur()
        {
            try { return mgr?.GetCurrentSession(); } catch { return null; }
        }

        /// <summary>Doc lai trang thai (goi moi 500 ms).</summary>
        public async Task<NowPlaying> Poll()
        {
            var s = Cur();
            var n = new NowPlaying();
            if (s != null)
            {
                try
                {
                    var p = await s.TryGetMediaPropertiesAsync();
                    n.Title = p?.Title ?? ""; n.Artist = p?.Artist ?? ""; n.Album = p?.AlbumTitle ?? "";
                    if (string.IsNullOrEmpty(n.Artist)) n.Artist = p?.AlbumArtist ?? "";
                    n.App = s.SourceAppUserModelId ?? "";
                    n.Playing = s.GetPlaybackInfo()?.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
                    var t = s.GetTimelineProperties();
                    if (t != null)
                    {
                        n.PosMs = (long)t.Position.TotalMilliseconds;
                        n.DurMs = (long)(t.EndTime - t.StartTime).TotalMilliseconds;
                        n.PosAt = t.LastUpdatedTime.Year < 2000 ? DateTimeOffset.Now : t.LastUpdatedTime;
                        if (n.PosAt > DateTimeOffset.Now) n.PosAt = DateTimeOffset.Now;
                    }
                    if (n.Key != thumbKey && p?.Thumbnail != null)
                    {
                        try
                        {
                            using (var rs = await p.Thumbnail.OpenReadAsync())
                            using (var st = rs.AsStreamForRead())
                            using (var ms = new MemoryStream())
                            {
                                await st.CopyToAsync(ms);
                                thumb = ms.ToArray();
                            }
                            thumbKey = n.Key;
                        }
                        catch { thumb = null; }
                    }
                    else if (p?.Thumbnail == null && n.Key != thumbKey) { thumb = null; }
                }
                catch { }
            }
            Now = n;
            return n;
        }

        /// <summary>Anh bia goc cua bai hien tai (null neu trinh phat khong co).</summary>
        public byte[] Thumb(string key) => key == thumbKey ? thumb : null;

        public async Task PlayPause() { var s = Cur(); if (s != null) await s.TryTogglePlayPauseAsync(); else Keys.Tap(Keys.VK_MEDIA_PLAY_PAUSE); }
        public async Task Next() { var s = Cur(); if (s != null) await s.TrySkipNextAsync(); else Keys.Tap(Keys.VK_MEDIA_NEXT_TRACK); }
        public async Task Prev() { var s = Cur(); if (s != null) await s.TrySkipPreviousAsync(); else Keys.Tap(Keys.VK_MEDIA_PREV_TRACK); }
    }

    static class Keys
    {
        public const byte VK_MEDIA_NEXT_TRACK = 0xB0, VK_MEDIA_PREV_TRACK = 0xB1, VK_MEDIA_PLAY_PAUSE = 0xB3;
        [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
        public static void Tap(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); keybd_event(vk, 0, 2, UIntPtr.Zero); }
    }

    // ------------------------------------------------------------------ am luong (Core Audio)
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorCo { }

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator
    {
        int EnumAudioEndpoints(int dataFlow, int stateMask, out IntPtr devices);
        int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
    }

    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice
    {
        int Activate(ref Guid iid, int clsCtx, IntPtr activationParams, [MarshalAs(UnmanagedType.IUnknown)] out object iface);
    }

    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioEndpointVolume
    {
        int RegisterControlChangeNotify(IntPtr notify);
        int UnregisterControlChangeNotify(IntPtr notify);
        int GetChannelCount(out uint count);
        int SetMasterVolumeLevel(float levelDb, ref Guid ctx);
        int SetMasterVolumeLevelScalar(float level, ref Guid ctx);
        int GetMasterVolumeLevel(out float levelDb);
        int GetMasterVolumeLevelScalar(out float level);
        int SetChannelVolumeLevel(uint ch, float levelDb, ref Guid ctx);
        int SetChannelVolumeLevelScalar(uint ch, float level, ref Guid ctx);
        int GetChannelVolumeLevel(uint ch, out float levelDb);
        int GetChannelVolumeLevelScalar(uint ch, out float level);
        int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid ctx);
        int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
    }

    public static class Volume
    {
        static IAudioEndpointVolume Ep()
        {
            var en = (IMMDeviceEnumerator)new MMDeviceEnumeratorCo();
            en.GetDefaultAudioEndpoint(0, 1, out IMMDevice d);       // eRender, eMultimedia
            Guid iid = typeof(IAudioEndpointVolume).GUID;
            d.Activate(ref iid, 23, IntPtr.Zero, out object o);     // CLSCTX_ALL
            return (IAudioEndpointVolume)o;
        }

        /// <summary>Am luong 0..100 (-1 neu loi).</summary>
        public static int Get()
        {
            try { Ep().GetMasterVolumeLevelScalar(out float v); return (int)Math.Round(v * 100); } catch { return -1; }
        }

        public static int Set(int pct)
        {
            try
            {
                var e = Ep(); Guid g = Guid.Empty;
                e.SetMasterVolumeLevelScalar(Math.Clamp(pct, 0, 100) / 100f, ref g);
                if (pct > 0) e.SetMute(false, ref g);
                e.GetMasterVolumeLevelScalar(out float v); return (int)Math.Round(v * 100);
            }
            catch { return -1; }
        }

        public static int Step(int steps) { int v = Get(); return v < 0 ? -1 : Set(v + steps * 4); }
    }

    // ------------------------------------------------------------------ CPU / RAM / pin
    public static class Stats
    {
        [StructLayout(LayoutKind.Sequential)] struct FILETIME { public uint lo, hi; public ulong V => ((ulong)hi << 32) | lo; }
        [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out FILETIME idle, out FILETIME kernel, out FILETIME user);

        [StructLayout(LayoutKind.Sequential)]
        struct MEMSTATUS { public uint len, load; public ulong total, avail, totalPage, availPage, totalVirt, availVirt, availExt; }
        [DllImport("kernel32.dll")] static extern bool GlobalMemoryStatusEx(ref MEMSTATUS m);

        static ulong pIdle, pTotal;

        public static int Cpu()
        {
            if (!GetSystemTimes(out var i, out var k, out var u)) return -1;
            ulong idle = i.V, total = k.V + u.V;                   // kernel da gom ca idle
            ulong di = idle - pIdle, dt = total - pTotal;
            pIdle = idle; pTotal = total;
            if (dt == 0 || di > dt) return 0;
            return (int)Math.Round(100.0 * (dt - di) / dt);
        }

        public static int Ram()
        {
            var m = new MEMSTATUS { len = (uint)Marshal.SizeOf<MEMSTATUS>() };
            return GlobalMemoryStatusEx(ref m) ? (int)m.load : -1;
        }

        /// <summary>(% pin, -1 = may ban khong co pin; dang cam sac)</summary>
        public static (int pct, bool charging) Battery()
        {
            var p = System.Windows.Forms.SystemInformation.PowerStatus;
            if ((p.BatteryChargeStatus & System.Windows.Forms.BatteryChargeStatus.NoSystemBattery) != 0 || p.BatteryLifePercent > 1.0f) return (-1, false);
            return ((int)Math.Round(p.BatteryLifePercent * 100), p.PowerLineStatus == System.Windows.Forms.PowerLineStatus.Online);
        }
    }

    public static class Wallpaper
    {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfo(uint action, uint param, StringBuilder v, uint winIni);

        /// <summary>Duong dan anh nen Windows dang dung ("" neu khong co).</summary>
        public static string Current()
        {
            var sb = new StringBuilder(520);
            if (SystemParametersInfo(0x0073, (uint)sb.Capacity, sb, 0) && File.Exists(sb.ToString())) return sb.ToString();
            string t = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), @"Microsoft\Windows\Themes\TranscodedWallpaper");
            return File.Exists(t) ? t : "";
        }
    }
}
