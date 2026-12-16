using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Threading.Tasks;
using NaviMusic.Core;

namespace NaviMusicDesktop
{
    /// <summary>
    /// Tra loi co thoi gian, cung nguon va cach cham diem voi app Android:
    /// Musixmatch (token mien phi nhu app desktop) -> LRCLIB -> NetEase. Nguon >= 85 diem dung ngay, khong thi lay diem cao nhat (>= 45).
    /// </summary>
    public static class Lyrics
    {
        static readonly HttpClient http = new HttpClient(new HttpClientHandler { AutomaticDecompression = DecompressionMethods.All }) { Timeout = TimeSpan.FromSeconds(10) };
        const string UA = "NaviMusicDesktop (ESP32 lyrics; Windows)";
        static readonly Dictionary<string, (List<LrcLine> l, string src)> cache = new Dictionary<string, (List<LrcLine>, string)>();

        static async Task<string> Get(string url, params (string k, string v)[] hdr)
        {
            using (var rq = new HttpRequestMessage(HttpMethod.Get, url))
            {
                rq.Headers.TryAddWithoutValidation("User-Agent", UA);
                foreach (var (k, v) in hdr) rq.Headers.TryAddWithoutValidation(k, v);
                using (var r = await http.SendAsync(rq))
                    return r.IsSuccessStatusCode ? await r.Content.ReadAsStringAsync() : null;
            }
        }

        static string E(string s) => Uri.EscapeDataString(s ?? "");

        public static async Task<(List<LrcLine> lines, string src)> Fetch(string title0, string artist0, string album, long durMs)
        {
            string title = Lrc.CleanTitle(title0), artist = Lrc.CleanArtist(artist0);
            if (string.IsNullOrWhiteSpace(title)) return (null, "");
            string key = title + "|" + artist + "|" + durMs / 1000;
            lock (cache) if (cache.TryGetValue(key, out var c)) return c;
            int durS = (int)(durMs / 1000);
            LrcCand best = null; int bestSc = -1;
            var srcs = new (string name, Func<Task<LrcCand>> run)[]
            {
                ("Musixmatch", () => Musixmatch(title, artist, durS)),
                ("LRCLIB", () => Lrclib(title, artist, album, durS, durMs)),
                ("NetEase", () => NetEase(title, artist, durMs)),
            };
            foreach (var (name, run) in srcs)
            {
                LrcCand cand = null;
                try { cand = await run(); } catch (Exception e) { Log.Add("LỜI", name + " lỗi: " + e.Message); }
                if (cand == null) continue;
                int sc = Lrc.Score(cand, durMs);
                if (sc > bestSc) { best = cand; bestSc = sc; }
                if (sc >= 85) break;
            }
            var res = best != null && bestSc >= 45 ? (best.Lines.Take(220).ToList(), best.Src + " · khớp " + bestSc + "%") : ((List<LrcLine>)null, "");
            lock (cache) { if (cache.Count > 50) cache.Clear(); cache[key] = res; }
            return res;
        }

        // ------------------------------------------------------------ Musixmatch
        const string MX = "https://apic-desktop.musixmatch.com/ws/1.1/";
        static readonly (string, string)[] mxH = { ("Cookie", "AWSELB=0; AWSELBCORS=0"), ("Accept", "application/json") };
        static string mxTok = ""; static DateTime mxAt;

        static async Task<string> MxToken(bool force)
        {
            if (!force && mxTok.Length > 0 && DateTime.UtcNow - mxAt < TimeSpan.FromMinutes(9)) return mxTok;
            mxTok = "";
            string r = await Get(MX + "token.get?user_language=en&app_id=web-desktop-app-v1.0&t=" + DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), mxH);
            if (r == null) return null;
            using (var d = JsonDocument.Parse(r))
            {
                var m = d.RootElement.GetProperty("message");
                int code = m.GetProperty("header").GetProperty("status_code").GetInt32();
                string t = code == 200 && m.TryGetProperty("body", out var b) && b.ValueKind == JsonValueKind.Object && b.TryGetProperty("user_token", out var u) ? u.GetString() : "";
                if (string.IsNullOrWhiteSpace(t) || t.StartsWith("UpgradedUnitedToken")) return null;
                mxTok = t; mxAt = DateTime.UtcNow; return t;
            }
        }

        static async Task<JsonElement?> MxCall(string ep, string q)
        {
            for (int attempt = 0; attempt < 2; attempt++)
            {
                string tok = await MxToken(attempt == 1);
                if (tok == null) return null;
                string r = await Get(MX + ep + "?" + q + "&app_id=web-desktop-app-v1.0&usertoken=" + E(tok) + "&t=" + DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), mxH);
                if (r == null) return null;
                using (var d = JsonDocument.Parse(r))
                {
                    var m = d.RootElement.GetProperty("message");
                    int code = m.GetProperty("header").GetProperty("status_code").GetInt32();
                    if (code == 401) { mxTok = ""; continue; }
                    if (code != 200 || !m.TryGetProperty("body", out var b) || b.ValueKind != JsonValueKind.Object) return null;
                    return b.Clone();
                }
            }
            return null;
        }

        static async Task<LrcCand> Musixmatch(string title, string artist, int durS)
        {
            var sb = await MxCall("track.search", "q=" + E((title + " " + artist).Trim()) + "&page_size=6&page=1");
            if (sb == null || !sb.Value.TryGetProperty("track_list", out var list)) return null;
            long bestId = 0, bestLen = 0; double bestSc = 0;
            foreach (var it in list.EnumerateArray())
            {
                if (!it.TryGetProperty("track", out var t)) continue;
                if (Int(t, "has_subtitles") != 1) continue;
                double sT = Lrc.Sim(title, Str(t, "track_name"));
                double sA = string.IsNullOrWhiteSpace(artist) ? 0.7 : Lrc.Sim(artist, Str(t, "artist_name"));
                if (sT < 0.7 || sA < 0.5) continue;
                long len = Int(t, "track_length") * 1000L;
                double sc = sT * 2 + sA;
                if (durS > 0 && len > 0) sc -= Math.Min(1.5, Math.Abs(len / 1000 - durS) / 10.0);
                if (sc > bestSc) { bestSc = sc; bestId = Long(t, "track_id"); bestLen = len; }
            }
            if (bestId == 0) return null;
            var lb = await MxCall("track.subtitle.get", "track_id=" + bestId + "&subtitle_format=lrc");
            if (lb == null || !lb.Value.TryGetProperty("subtitle", out var sub)) return null;
            string body = Str(sub, "subtitle_body");
            return string.IsNullOrWhiteSpace(body) ? null : Lrc.Cand(body, "Musixmatch", bestLen);
        }

        // ------------------------------------------------------------ LRCLIB
        static async Task<LrcCand> Lrclib(string title, string artist, string album, int durS, long durMs)
        {
            const string b = "https://lrclib.net/api/";
            string q = "get?track_name=" + E(title) + "&artist_name=" + E(artist);
            if (!string.IsNullOrWhiteSpace(album)) q += "&album_name=" + E(album);
            if (durS > 0) q += "&duration=" + durS;
            string r1 = await Get(b + q);
            if (r1 != null) using (var d = JsonDocument.Parse(r1)) { var c = LrclibCand(d.RootElement); if (c != null) return c; }
            string r2 = await Get(b + "search?track_name=" + E(title) + (string.IsNullOrWhiteSpace(artist) ? "" : "&artist_name=" + E(artist)));
            if (r2 == null) return null;
            LrcCand best = null; long bestD = long.MaxValue;
            using (var d = JsonDocument.Parse(r2))
            {
                if (d.RootElement.ValueKind != JsonValueKind.Array) return null;
                foreach (var o in d.RootElement.EnumerateArray())
                {
                    var c = LrclibCand(o); if (c == null) continue;
                    long dd = durMs > 0 && c.RepDurMs > 0 ? Math.Abs(c.RepDurMs - durMs) : 0;
                    if (durMs > 0 && dd > 6000) continue;
                    if (dd < bestD) { bestD = dd; best = c; }
                }
            }
            return best;
        }

        static LrcCand LrclibCand(JsonElement o)
        {
            if (o.ValueKind != JsonValueKind.Object) return null;
            if (o.TryGetProperty("instrumental", out var ins) && ins.ValueKind == JsonValueKind.True) return null;
            string s = Str(o, "syncedLyrics");
            if (string.IsNullOrWhiteSpace(s)) return null;
            double dur = o.TryGetProperty("duration", out var du) && du.ValueKind == JsonValueKind.Number ? du.GetDouble() : 0;
            return Lrc.Cand(s, "LRCLIB", (long)(dur * 1000));
        }

        // ------------------------------------------------------------ NetEase
        static readonly (string, string)[] neH = { ("Referer", "https://music.163.com/"), ("Cookie", "appver=2.0.2; os=pc") };

        static async Task<LrcCand> NetEase(string title, string artist, long durMs)
        {
            string sr = await Get("https://music.163.com/api/search/get/web?csrf_token=&hlpretag=&hlposttag=&s=" + E((title + " " + artist).Trim()) + "&type=1&offset=0&total=true&limit=8", neH);
            if (sr == null) return null;
            long bestId = 0, bestLen = 0; double bestSc = 0;
            using (var d = JsonDocument.Parse(sr))
            {
                if (!d.RootElement.TryGetProperty("result", out var res) || res.ValueKind != JsonValueKind.Object || !res.TryGetProperty("songs", out var songs)) return null;
                foreach (var o in songs.EnumerateArray())
                {
                    string art = o.TryGetProperty("artists", out var arr) && arr.GetArrayLength() > 0 ? Str(arr[0], "name") : "";
                    double sT = Lrc.Sim(title, Str(o, "name"));
                    double sA = string.IsNullOrWhiteSpace(artist) ? 0.7 : Lrc.Sim(artist, art);
                    if (sT < 0.7 || sA < 0.5) continue;
                    long len = Long(o, "duration");
                    double sc = sT * 2 + sA;
                    if (durMs > 0 && len > 0) sc -= Math.Min(1.5, Math.Abs(len - durMs) / 10000.0);
                    if (sc > bestSc) { bestSc = sc; bestId = Long(o, "id"); bestLen = len; }
                }
            }
            if (bestId == 0) return null;
            string lr = await Get("https://music.163.com/api/song/lyric?id=" + bestId + "&lv=1&kv=1&tv=-1", neH);
            if (lr == null) return null;
            using (var d = JsonDocument.Parse(lr))
            {
                if (!d.RootElement.TryGetProperty("lrc", out var l)) return null;
                string txt = Str(l, "lyric");
                return string.IsNullOrWhiteSpace(txt) ? null : Lrc.Cand(txt, "NetEase", bestLen);
            }
        }

        // ------------------------------------------------------------ JSON
        static string Str(JsonElement o, string k) => o.ValueKind == JsonValueKind.Object && o.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : "";
        static long Long(JsonElement o, string k) => o.ValueKind == JsonValueKind.Object && o.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out long x) ? x : 0;
        static int Int(JsonElement o, string k) => (int)Long(o, k);
    }
}
