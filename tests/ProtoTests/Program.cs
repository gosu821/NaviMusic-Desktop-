using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using NaviMusic.Core;

// Bai test khong can thu vien ngoai: chay "dotnet run --project tests/ProtoTests", ma thoat != 0 neu co loi.
static class P
{
    static int fails;
    static void Check(bool ok, string msg) { if (!ok) { fails++; Console.WriteLine("FAIL: " + msg); } }
    static uint U32(byte[] b, int at) => (uint)(b[at] | b[at + 1] << 8 | b[at + 2] << 16 | b[at + 3] << 24);

    static int Main()
    {
        // Ascii: bo dau tieng Viet, bo '|', cat do dai
        Check(Proto.Ascii("Đường về nhà|Hà Nội", 99, true) == "Duong ve nhaHa Noi", "ascii vi: " + Proto.Ascii("Đường về nhà|Hà Nội", 99, true));
        Check(Proto.Ascii("", 10, true) == "-", "ascii empty dash");
        Check(Proto.Ascii("   ", 10, false) == "", "ascii blank");
        Check(Proto.Ascii("abcdef", 3, true) == "abc", "ascii max");
        Check(Proto.MediaLine("Sơn Tùng", "M-TP", null, null, true) == "Son Tung|M-TP|-|-|1", "media line: " + Proto.MediaLine("Sơn Tùng", "M-TP", null, null, true));
        Check(Proto.MediaLine(null, "x", null, null, true) == "-|-|-|-|0", "media empty");

        // Anh bia: header 25 byte, tong + checksum dung, du lieu ghep lai dung
        var jpg = Enumerable.Range(0, 1000).Select(i => (byte)(i * 7)).ToArray();
        var fr = Proto.ImageFrames(9, jpg, 247);
        Check(fr[0].Length == 25 && fr[0][0] == 1 && fr[0][1] == 9, "img header");
        Check(U32(fr[0], 2) == 1000, "img total");
        Check(U32(fr[0], 6) == (uint)jpg.Sum(b => (long)b), "img sum");
        var re = new List<byte>();
        foreach (var p in fr.Skip(1)) { Check(p[0] == 2 && p[1] == 9 && U32(p, 2) == re.Count, "img chunk offset"); Check(p.Length <= 247 - 3, "img chunk <= mtu"); re.AddRange(p.Skip(6)); }
        Check(re.SequenceEqual(jpg), "img reassemble");
        var clr = Proto.ImageFrames(3, null, 247);
        Check(clr.Count == 1 && U32(clr[0], 2) == 0, "img clear = total 0");
        Check(Proto.ImageFrames(1, jpg, 23).Skip(1).All(p => p.Length <= 20), "img mtu 23 chunk 14");

        // AOD
        var ao = Proto.AodFrames(5, 2, 1, 30, jpg, 185);
        Check(ao[0].Length == 15 && ao[0][0] == 0x20 && ao[0][1] == 5 && ao[0][2] == 2 && ao[0][3] == 1, "aod header");
        Check((ao[0][4] | ao[0][5] << 8) == 60, "aod delay clamp 60");
        Check(U32(ao[0], 6) == 1000 && U32(ao[0], 10) == (uint)jpg.Sum(b => (long)b), "aod total/sum");
        var ra = new List<byte>(); foreach (var p in ao.Skip(1)) { Check(p[0] == 0x21 && U32(p, 2) == ra.Count, "aod chunk"); ra.AddRange(p.Skip(6)); }
        Check(ra.SequenceEqual(jpg), "aod reassemble");

        // Loi bai hat: ghep lai dung tung dong (ke ca dong dai bi chia nhieu phan, cat 150 byte o ranh gioi UTF-8)
        var lines = new List<LrcLine> { new LrcLine(1500, "Một hai ba"), new LrcLine(70000, new string('ố', 120)) };
        var lp = Proto.LyrAll(7, lines, 40);
        Check(lp[0].SequenceEqual(new byte[] { 0x41, 7, 2, 0, 1 }), "lyr header");
        var got = new Dictionary<int, List<byte>>();
        foreach (var p in lp.Skip(1)) { Check(p[0] == 0x42 && p[1] == 7 && p.Length <= 40 - 3, "lyr pkt"); int i = p[2] | p[3] << 8; if (!got.ContainsKey(i)) got[i] = new List<byte>(); got[i].AddRange(p.Skip(6)); }
        Check(U32(got[0].ToArray(), 0) == 1500 && Encoding.UTF8.GetString(got[0].Skip(4).ToArray()) == "Một hai ba", "lyr line 0");
        var l1 = got[1].Skip(4).ToArray();
        Check(l1.Length <= 150 && Encoding.UTF8.GetString(l1) == new string('ố', l1.Length / 3), "lyr utf8 cut");
        var sy = Proto.LyrSync(7, 65432, true);
        Check(sy[0] == 0x43 && U32(sy, 2) == 65432 && sy[6] == 1, "lyr sync");

        // OTA
        var bin = Enumerable.Range(0, 600).Select(i => (byte)i).ToArray();
        var ob = Proto.OtaBegin(600, "0123456789abcdef0123456789abcdef");
        Check(ob.Length == 37 && ob[0] == 1 && U32(ob, 1) == 600 && Encoding.ASCII.GetString(ob, 5, 32) == "0123456789abcdef0123456789abcdef", "ota begin");
        var od = Proto.OtaData(bin, 500, 247);
        Check(od[0] == 2 && U32(od, 1) == 500 && od.Length == 5 + 100, "ota tail");
        Check(Proto.OtaData(bin, 0, 247).Length == 247 - 3, "ota full pkt = mtu-3");

        // CFG
        Check(Proto.Stats(37, 88, -5, true) == "DS37|88|-1|1", "stats no battery");
        Check(Proto.Stats(120, -3, 64, false) == "DS100|0|64|0", "stats clamp");
        Check(Proto.Clock(new DateTimeOffset(2026, 12, 16, 22, 0, 0, TimeSpan.FromHours(7))) == "AC1797433200|420", "clock: " + Proto.Clock(new DateTimeOffset(2026, 12, 16, 22, 0, 0, TimeSpan.FromHours(7))));

        // Phien ban
        Check(Ver.Newer("v1.0.1", "1.0.0") && !Ver.Newer("v1.0", "1.0.0") && !Ver.Newer("abc", "1.0") && Ver.Newer("8.10", "8.9"), "ver");

        // LRC
        var pl = Lrc.Parse("[ar:x]\n[00:01.50]Mot\n[00:03]Hai\n[01:02.345][00:02.1]Ba <00:02.5>ba\n[00:05.00]\n");
        Check(pl.Count == 4 && pl[0].T == 1500 && pl[1].T == 2100 && pl[1].Text == "Ba ba" && pl[2].T == 3000 && pl[3].T == 62345, "lrc parse");
        Check(Lrc.Cand("[00:01]Composed by: X\n[00:02]a\n[00:03]b", "s", 0) == null, "lrc cand needs 3 lines without meta");
        var cand = new LrcCand(Enumerable.Range(0, 20).Select(i => new LrcLine(10000 + i * 9000, "x")).ToList(), "s", 200000);
        Check(Lrc.Score(cand, 200000) == 100, "score perfect: " + Lrc.Score(cand, 200000));
        Check(Lrc.Score(cand, 120000) < 45, "score wrong song");
        Check(Lrc.Sim("Chúng Ta Của Tương Lai", "chung ta cua tuong lai") == 1.0 && Lrc.Sim("abc", "xyz") < 0.2, "sim");
        Check(Lrc.CleanTitle("Hello (Official Video) feat. X") == "Hello", "clean title");
        Check(Lrc.CleanArtist("Son Tung M-TP - Topic") == "Son Tung M-TP" && Lrc.CleanArtist("A & B") == "A", "clean artist");
        Check(Lrc.IndexAt(pl, 0) == -1 && Lrc.IndexAt(pl, 2500) == 1 && Lrc.IndexAt(pl, 999999) == 3, "index at");

        // Cat anh
        Check(Geo.CropFill(1920, 1080, 480, 320) == (150, 0, 1620, 1080), "crop wide: " + Geo.CropFill(1920, 1080, 480, 320));
        Check(Geo.CropFill(1920, 1080, 320, 480) == (600, 0, 720, 1080), "crop tall: " + Geo.CropFill(1920, 1080, 320, 480));
        Check(Geo.CropFill(500, 1000, 320, 320) == (0, 250, 500, 500), "crop square");

        Check(Cmd.Parse("VOLS:-2") == ("VOLS", "-2") && Cmd.Parse("NEXT") == ("NEXT", "") && Cmd.Parse("ACK:C:12:1") == ("ACK", "C:12:1"), "cmd parse");

        // ytm-rs: anh chup trang thai (WebSocket) va bai tiep theo
        var snap = Ytm.ParseSnapshot("{\"id\":\"abcdefghijk\",\"index\":3,\"title\":\"Paris in the Rain\",\"artist\":\"Lauv\",\"album\":null,\"cover_url\":\"https://x/a.jpg\",\"playing\":true,\"liked\":false,\"disliked\":false,\"repeat\":\"off\",\"shuffle\":false,\"volume\":0.5,\"position\":75,\"duration\":216,\"up_next\":[{\"index\":4,\"id\":\"zzzzzzzzzzz\",\"title\":\"I Like Me Better\",\"artist\":\"Lauv\",\"cover_url\":null,\"duration\":197}]}");
        Check(snap.Title == "Paris in the Rain" && snap.Playing && snap.PositionSec == 75 && snap.DurationSec == 216 && snap.Album == "", "ytm snap");
        Check(snap.Next != null && snap.Next.Title == "I Like Me Better" && snap.Next.Index == 4 && snap.Next.DurationSec == 197, "ytm up next");
        Check(Ytm.ParseSnapshot("{\"title\":\"\",\"up_next\":[]}").Next == null, "ytm empty queue");
        Check(snap.HasQueue && !Ytm.ParseSnapshot("{\"title\":\"x\",\"playing\":true}").HasQueue, "ytm 0.4.2 has no queue");
        Check(Ytm.Enqueue("abcdefghijk", true) == "{\"cmd\":\"enqueue\",\"value\":\"abcdefghijk\",\"next\":true}", "ytm enqueue");
        Check(Ytm.Jump(4, "zz") == "{\"cmd\":\"jump\",\"value\":4,\"id\":\"zz\"}" && Ytm.Cmd("next") == "{\"cmd\":\"next\"}", "ytm jump/next");
        Check(Ytm.SearchBody("a\"b").Contains("\"query\":\"a\\\"b\"") && Ytm.SearchBody("x").Contains("\"params\":\"" + Ytm.SongsFilter + "\""), "ytm search body");
        Check(Ytm.ParseDuration("3:22") == 202 && Ytm.ParseDuration("1:02:03") == 3723 && Ytm.ParseDuration("Lauv") == 0, "ytm duration");
        string row = "{\"musicResponsiveListItemRenderer\":{\"thumbnail\":{\"musicThumbnailRenderer\":{\"thumbnail\":{\"thumbnails\":[{\"url\":\"s.jpg\"},{\"url\":\"l.jpg\"}]}}}," +
            "\"flexColumns\":[{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Paris in the Rain\"}]}}}," +
            "{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Lauv\"},{\"text\":\" & \"},{\"text\":\"Friend\"},{\"text\":\" • \"},{\"text\":\"I met you when I was 18.\",\"navigationEndpoint\":{\"browseEndpoint\":{\"browseEndpointContextSupportedConfigs\":{\"browseEndpointContextMusicConfig\":{\"pageType\":\"MUSIC_PAGE_TYPE_ALBUM\"}}}}},{\"text\":\" • \"},{\"text\":\"3:36\"}]}}}]," +
            "\"playlistItemData\":{\"videoId\":\"abcdefghijk\"}}}";
        var found = Ytm.ParseSearch("{\"contents\":{\"tabbedSearchResultsRenderer\":{\"tabs\":[{\"tabRenderer\":{\"content\":{\"sectionListRenderer\":{\"contents\":[{\"itemSectionRenderer\":{}},{\"musicShelfRenderer\":{\"contents\":[" + row + "," + row.Replace("abcdefghijk", "") + "]}}]}}}}]}}}");
        Check(found.Count == 1, "ytm search count: " + found.Count);
        Check(found.Count == 1 && found[0].Id == "abcdefghijk" && found[0].Title == "Paris in the Rain" && found[0].Artist == "Lauv & Friend" && found[0].Album == "I met you when I was 18." && found[0].DurationSec == 216 && found[0].Thumb == "l.jpg",
              "ytm search row: " + (found.Count > 0 ? found[0].Artist + "|" + found[0].Album + "|" + found[0].DurationSec : ""));
        Check(Ytm.ParseSearch("{}").Count == 0, "ytm search empty");

        Console.WriteLine(fails == 0 ? "RESULT: ALL PASS" : "RESULT: " + fails + " FAIL");
        return fails == 0 ? 0 : 1;
    }
}
