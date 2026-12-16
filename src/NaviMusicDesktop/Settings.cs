using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;

namespace NaviMusicDesktop
{
    /// <summary>Cai dat luu o %APPDATA%\NaviMusicDesktop\settings.json (token chi nam tren may nay).</summary>
    public sealed class Settings
    {
        public string Theme { get; set; } = "system";          // light | dark | system
        public bool AutoStart { get; set; } = true;
        public string GhToken { get; set; } = "";
        public bool UpdCheck { get; set; } = true;
        public bool UpdNotify { get; set; } = true;
        public bool UpdAuto { get; set; } = false;
        public int SaverMode { get; set; } = 1;                 // 0 = dong ho, 1 = anh nen Windows, 2 = anh tu chon
        public int SaverSec { get; set; } = 60;                 // giay doi anh (trinh chieu)
        public List<string> SaverImages { get; set; } = new List<string>();
        public bool Lyrics { get; set; } = true;
        public ulong LastAddr { get; set; } = 0;

        public static string Dir => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "NaviMusicDesktop");
        static string FilePath => Path.Combine(Dir, "settings.json");
        static readonly JsonSerializerOptions Opt = new JsonSerializerOptions { WriteIndented = true };

        public static Settings Load()
        {
            try { if (File.Exists(FilePath)) return JsonSerializer.Deserialize<Settings>(File.ReadAllText(FilePath)) ?? new Settings(); }
            catch (Exception e) { Log.Add("CÀI ĐẶT", "Lỗi đọc cài đặt: " + e.Message); }
            return new Settings();
        }

        public void Save()
        {
            try { Directory.CreateDirectory(Dir); File.WriteAllText(FilePath, JsonSerializer.Serialize(this, Opt)); }
            catch (Exception e) { Log.Add("CÀI ĐẶT", "Lỗi lưu cài đặt: " + e.Message); }
        }
    }

    public static class Log
    {
        public static readonly List<string> Lines = new List<string>();
        public static event Action Changed;
        public static void Add(string tag, string msg)
        {
            string l = DateTime.Now.ToString("HH:mm:ss") + "  " + tag + "  " + msg;
            lock (Lines) { Lines.Add(l); if (Lines.Count > 400) Lines.RemoveAt(0); }
            try { Changed?.Invoke(); } catch { }
        }
        public static string[] Snapshot() { lock (Lines) return Lines.ToArray(); }
    }
}
