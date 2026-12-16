using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using NaviMusic.Core;

namespace NaviMusicDesktop
{
    /// <summary>Doc GitHub Release (repo private, token chi doc luu tren may nay) cho app Windows va firmware ESP32.</summary>
    public static class Updater
    {
        public const string Owner = "gosu821";
        public const string AppRepo = "NaviMusic-Desktop-";
        public const string FwRepo = "NaviMusicESP32-S3";
        public const string AppAsset = "NaviMusicDesktop.exe";
        public const string FwAsset = "firmware_ota.bin";

        public sealed class Rel { public string Tag = "", Notes = "", Url = ""; public long Size; }

        public static Rel App, Fw;
        public static string LastError = "";
        public static DateTime CheckedAt;

        public static string Current
        {
            get
            {
                var v = Assembly.GetExecutingAssembly().GetName().Version;
                return v == null ? "0" : v.Major + "." + v.Minor + "." + v.Build;
            }
        }

        static readonly HttpClient http = new HttpClient(new HttpClientHandler { AllowAutoRedirect = false }) { Timeout = TimeSpan.FromMinutes(5) };

        static HttpRequestMessage Rq(string url, string tok, string accept)
        {
            var rq = new HttpRequestMessage(HttpMethod.Get, url);
            rq.Headers.TryAddWithoutValidation("Accept", accept);
            rq.Headers.TryAddWithoutValidation("X-GitHub-Api-Version", "2022-11-28");
            rq.Headers.TryAddWithoutValidation("User-Agent", "NaviMusicDesktop");
            if (!string.IsNullOrEmpty(tok)) rq.Headers.Authorization = new AuthenticationHeaderValue("Bearer", tok);
            return rq;
        }

        static async Task<Rel> Latest(string tok, string repo, string asset)
        {
            using (var r = await http.SendAsync(Rq("https://api.github.com/repos/" + Owner + "/" + repo + "/releases/latest", tok, "application/vnd.github+json")))
            {
                if (r.StatusCode == HttpStatusCode.NotFound) return null;
                if (r.StatusCode == HttpStatusCode.Unauthorized) throw new Exception("token sai hoặc hết hạn");
                if (!r.IsSuccessStatusCode) throw new Exception("GitHub HTTP " + (int)r.StatusCode);
                using (var d = JsonDocument.Parse(await r.Content.ReadAsStringAsync()))
                {
                    var j = d.RootElement;
                    var rel = new Rel
                    {
                        Tag = j.TryGetProperty("tag_name", out var t) ? t.GetString() ?? "" : "",
                        Notes = j.TryGetProperty("body", out var b) && b.ValueKind == JsonValueKind.String ? b.GetString().Trim() : ""
                    };
                    if (j.TryGetProperty("assets", out var arr))
                        foreach (var a in arr.EnumerateArray())
                            if (a.GetProperty("name").GetString() == asset) { rel.Url = a.GetProperty("url").GetString(); rel.Size = a.GetProperty("size").GetInt64(); }
                    return rel;
                }
            }
        }

        public static async Task<bool> Check(Settings s)
        {
            if (string.IsNullOrWhiteSpace(s.GhToken)) { LastError = "Chưa nhập token GitHub"; return false; }
            try
            {
                App = await Latest(s.GhToken.Trim(), AppRepo, AppAsset);
                try { Fw = await Latest(s.GhToken.Trim(), FwRepo, FwAsset); } catch (Exception e) { Log.Add("CẬP NHẬT", "Firmware: " + e.Message); }
                LastError = ""; CheckedAt = DateTime.Now;
                return true;
            }
            catch (Exception e) { LastError = e.Message; Log.Add("CẬP NHẬT", "Lỗi kiểm tra: " + e.Message); return false; }
        }

        public static bool AppNew => App != null && App.Url.Length > 0 && Ver.Newer(App.Tag, Current);
        public static bool FwNew(string espFw) => Fw != null && Fw.Url.Length > 0 && espFw.Length > 0 && Ver.Newer(Fw.Tag, espFw);

        /// <summary>Tai asset qua API (Accept octet-stream), tu theo 302 sang link tai khong kem token.</summary>
        public static async Task<byte[]> Download(Settings s, string apiUrl, Action<int> progress)
        {
            var r = await http.SendAsync(Rq(apiUrl, s.GhToken.Trim(), "application/octet-stream"), HttpCompletionOption.ResponseHeadersRead);
            if ((int)r.StatusCode >= 300 && (int)r.StatusCode < 400)
            {
                var loc = r.Headers.Location ?? throw new Exception("không có link tải");
                r.Dispose();
                r = await http.SendAsync(Rq(loc.ToString(), null, "application/octet-stream"), HttpCompletionOption.ResponseHeadersRead);
            }
            using (r)
            {
                if (!r.IsSuccessStatusCode) throw new Exception("tải lỗi HTTP " + (int)r.StatusCode);
                long total = r.Content.Headers.ContentLength ?? 0;
                using (var st = await r.Content.ReadAsStreamAsync())
                using (var ms = new MemoryStream())
                {
                    var buf = new byte[65536]; int n; long got = 0; int last = -1;
                    while ((n = await st.ReadAsync(buf, 0, buf.Length)) > 0)
                    {
                        ms.Write(buf, 0, n); got += n;
                        int p = total > 0 ? (int)(got * 100 / total) : 0;
                        if (p != last) { last = p; progress?.Invoke(p); }
                    }
                    return ms.ToArray();
                }
            }
        }

        public static string Md5Hex(byte[] b)
        {
            using (var m = MD5.Create())
            {
                var h = m.ComputeHash(b); var sb = new StringBuilder();
                foreach (var x in h) sb.Append(x.ToString("x2"));
                return sb.ToString();
            }
        }

        /// <summary>Ghi exe moi canh exe cu, chay script doi app thoat roi thay file va mo lai.</summary>
        public static void InstallApp(byte[] exe)
        {
            string cur = Environment.ProcessPath;
            string dir = Path.GetDirectoryName(cur);
            string neu = Path.Combine(Path.GetTempPath(), "NaviMusicDesktop.new.exe");
            File.WriteAllBytes(neu, exe);
            string cmd = Path.Combine(Path.GetTempPath(), "navimusic_update.cmd");
            int pid = Environment.ProcessId;
            File.WriteAllText(cmd,
                "@echo off\r\n" +
                "chcp 65001 >nul\r\n" +
                ":wait\r\n" +
                "tasklist /FI \"PID eq " + pid + "\" | find \"" + pid + "\" >nul && (timeout /t 1 /nobreak >nul & goto wait)\r\n" +
                "copy /Y \"" + neu + "\" \"" + cur + "\" >nul\r\n" +
                "del \"" + neu + "\" >nul 2>&1\r\n" +
                "start \"\" \"" + cur + "\"\r\n" +
                "del \"%~f0\"\r\n", new UTF8Encoding(false));
            Process.Start(new ProcessStartInfo("cmd.exe", "/c \"" + cmd + "\"") { CreateNoWindow = true, UseShellExecute = false, WorkingDirectory = dir });
        }
    }
}
