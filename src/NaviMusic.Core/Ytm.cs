using System;
using System.Collections.Generic;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace NaviMusic.Core
{
    public sealed class YtmSong
    {
        public string Id = "", Title = "", Artist = "", Album = "", Thumb = "";
        public int DurationSec;
        public int Index = -1;                         // vi tri trong hang cho cua ytm-rs (up_next)
    }

    /// <summary>Anh chup trang thai ytm-rs gui qua WebSocket (ws://127.0.0.1:26540, Settings › Connections › Stream Deck).</summary>
    public sealed class YtmSnap
    {
        public string Id = "", Title = "", Artist = "", Album = "", CoverUrl = "";
        public bool Playing;
        public long PositionSec, DurationSec;
        public float Volume = 1;
        public List<YtmSong> UpNext = new List<YtmSong>();
        /// <summary>ytm-rs co gui hang cho (tu ban 0.4.3 nightly; 0.4.2 chua co up_next / enqueue / jump).</summary>
        public bool HasQueue;
        public YtmSong Next => UpNext.Count > 0 ? UpNext[0] : null;
    }

    /// <summary>Doc JSON cua ytm-rs (remote) va ket qua tim bai cua YouTube Music (InnerTube WEB_REMIX), lam giong ytm-rs.</summary>
    public static class Ytm
    {
        public const int Port = 26540;
        /// <summary>Bo loc "Bai hat" khi tim (giong chip Songs tren music.youtube.com, lay tu ytm-rs src/ytm.rs).</summary>
        public const string SongsFilter = "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D";
        /// <summary>Phien ban client du phong ytm-rs dung (src/ytmapi.rs FALLBACK_VERSION).</summary>
        public const string ClientVersion = "1.20261006.10.00";

        static string S(JsonElement o, string k) => o.ValueKind == JsonValueKind.Object && o.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : "";
        static long L(JsonElement o, string k) => o.ValueKind == JsonValueKind.Object && o.TryGetProperty(k, out var v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out long x) ? x : 0;
        static JsonElement P(JsonElement o, params object[] path)
        {
            var cur = o;
            foreach (var p in path)
            {
                if (p is string k) { if (cur.ValueKind != JsonValueKind.Object || !cur.TryGetProperty(k, out cur)) return default; }
                else { int i = (int)p; if (cur.ValueKind != JsonValueKind.Array || i >= cur.GetArrayLength()) return default; cur = cur[i]; }
            }
            return cur;
        }

        public static YtmSnap ParseSnapshot(string json)
        {
            using (var d = JsonDocument.Parse(json))
            {
                var o = d.RootElement;
                if (o.ValueKind != JsonValueKind.Object) return null;
                var s = new YtmSnap
                {
                    Id = S(o, "id"), Title = S(o, "title"), Artist = S(o, "artist"), Album = S(o, "album"), CoverUrl = S(o, "cover_url"),
                    Playing = o.TryGetProperty("playing", out var pl) && pl.ValueKind == JsonValueKind.True,
                    PositionSec = L(o, "position"), DurationSec = L(o, "duration"),
                };
                if (o.TryGetProperty("volume", out var vo) && vo.ValueKind == JsonValueKind.Number) s.Volume = (float)vo.GetDouble();
                s.HasQueue = o.TryGetProperty("up_next", out var un) && un.ValueKind == JsonValueKind.Array;
                if (s.HasQueue)
                    foreach (var it in un.EnumerateArray())
                        s.UpNext.Add(new YtmSong { Id = S(it, "id"), Title = S(it, "title"), Artist = S(it, "artist"), Thumb = S(it, "cover_url"), DurationSec = (int)L(it, "duration"), Index = (int)L(it, "index") });
                return s;
            }
        }

        static string Esc(string s)
        {
            var sb = new StringBuilder();
            foreach (char c in s ?? "")
            {
                if (c == '"' || c == '\\') sb.Append('\\').Append(c);
                else if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                else sb.Append(c);
            }
            return sb.ToString();
        }

        /// <summary>Lenh gui ytm-rs: toggle, next, prev, enqueue (value = id, next = true/false), jump (value = index, id).</summary>
        public static string Cmd(string cmd) => "{\"cmd\":\"" + Esc(cmd) + "\"}";
        public static string Enqueue(string id, bool next) => "{\"cmd\":\"enqueue\",\"value\":\"" + Esc(id) + "\",\"next\":" + (next ? "true" : "false") + "}";
        public static string Jump(int index, string id) => "{\"cmd\":\"jump\",\"value\":" + index + ",\"id\":\"" + Esc(id) + "\"}";

        /// <summary>Than yeu cau tim bai (POST music.youtube.com/youtubei/v1/search).</summary>
        public static string SearchBody(string query, string hl = "vi", string gl = "VN") =>
            "{\"context\":{\"client\":{\"clientName\":\"WEB_REMIX\",\"clientVersion\":\"" + ClientVersion + "\",\"hl\":\"" + hl + "\",\"gl\":\"" + gl + "\"}},\"query\":\"" + Esc(query) + "\",\"params\":\"" + SongsFilter + "\"}";

        static readonly Regex Dur = new Regex(@"^\d{1,2}(:\d{2}){1,2}$");

        public static int ParseDuration(string t)
        {
            if (t == null || !Dur.IsMatch(t.Trim())) return 0;
            int s = 0; foreach (var p in t.Trim().Split(':')) s = s * 60 + int.Parse(p);
            return s;
        }

        /// <summary>Cac bai trong ket qua tim (bo loc Bai hat).</summary>
        public static List<YtmSong> ParseSearch(string json)
        {
            var o = new List<YtmSong>();
            using (var d = JsonDocument.Parse(json))
            {
                var secs = P(d.RootElement, "contents", "tabbedSearchResultsRenderer", "tabs", 0, "tabRenderer", "content", "sectionListRenderer", "contents");
                if (secs.ValueKind != JsonValueKind.Array) return o;
                foreach (var sec in secs.EnumerateArray())
                {
                    var items = P(sec, "musicShelfRenderer", "contents");
                    if (items.ValueKind != JsonValueKind.Array) continue;
                    foreach (var it in items.EnumerateArray())
                    {
                        var r = P(it, "musicResponsiveListItemRenderer");
                        var s = Row(r);
                        if (s != null) o.Add(s);
                    }
                }
            }
            return o;
        }

        static YtmSong Row(JsonElement r)
        {
            if (r.ValueKind != JsonValueKind.Object) return null;
            var c0 = P(r, "flexColumns", 0, "musicResponsiveListItemFlexColumnRenderer", "text", "runs");
            if (c0.ValueKind != JsonValueKind.Array || c0.GetArrayLength() == 0) return null;
            var s = new YtmSong { Title = S(c0[0], "text") };
            s.Id = S(P(r, "playlistItemData"), "videoId");
            if (s.Id.Length == 0) s.Id = S(P(c0[0], "navigationEndpoint", "watchEndpoint"), "videoId");
            if (s.Id.Length == 0 || s.Title.Length == 0) return null;
            var c1 = P(r, "flexColumns", 1, "musicResponsiveListItemFlexColumnRenderer", "text", "runs");
            if (c1.ValueKind == JsonValueKind.Array)
            {
                var art = new StringBuilder(); bool inArt = true;
                foreach (var run in c1.EnumerateArray())
                {
                    string t = S(run, "text");
                    if (t.Trim() == "•") { inArt = false; continue; }
                    string page = S(P(run, "navigationEndpoint", "browseEndpoint", "browseEndpointContextSupportedConfigs", "browseEndpointContextMusicConfig"), "pageType");
                    if (inArt) { if (!(art.Length == 0 && (t == "Song" || t == "Bài hát"))) art.Append(t); continue; }
                    if (page == "MUSIC_PAGE_TYPE_ALBUM") s.Album = t;
                    else if (s.DurationSec == 0 && ParseDuration(t) > 0) s.DurationSec = ParseDuration(t);
                }
                s.Artist = art.ToString().Trim();
            }
            var th = P(r, "thumbnail", "musicThumbnailRenderer", "thumbnail", "thumbnails");
            if (th.ValueKind == JsonValueKind.Array && th.GetArrayLength() > 0) s.Thumb = S(th[th.GetArrayLength() - 1], "url");
            return s;
        }
    }
}
