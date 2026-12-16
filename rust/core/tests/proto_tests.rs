//! Chuyen 1:1 tu tests/ProtoTests (ban C#).

use navimusic_core::{lrc, lrc::LrcCand, lrc::LrcLine, proto, util, ytm};

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn jpg() -> Vec<u8> {
    (0..1000u32).map(|i| (i * 7) as u8).collect()
}
fn sum(b: &[u8]) -> u32 {
    b.iter().map(|&x| x as u32).sum()
}

#[test]
fn ascii_and_media() {
    assert_eq!(
        proto::ascii("Đường về nhà|Hà Nội", 99, true),
        "Duong ve nhaHa Noi"
    );
    assert_eq!(proto::ascii("", 10, true), "-");
    assert_eq!(proto::ascii("   ", 10, false), "");
    assert_eq!(proto::ascii("abcdef", 3, true), "abc");
    assert_eq!(
        proto::media_line("Sơn Tùng", "M-TP", "", "", true),
        "Son Tung|M-TP|-|-|1"
    );
    assert_eq!(proto::media_line("", "x", "", "", true), "-|-|-|-|0");
}

#[test]
fn image_frames() {
    let j = jpg();
    let fr = proto::image_frames(9, Some(&j), 247);
    assert!(
        fr[0].len() == 25 && fr[0][0] == 1 && fr[0][1] == 9,
        "img header"
    );
    assert_eq!(u32_at(&fr[0], 2), 1000);
    assert_eq!(u32_at(&fr[0], 6), sum(&j));
    let mut re = Vec::new();
    for p in &fr[1..] {
        assert!(
            p[0] == 2 && p[1] == 9 && u32_at(p, 2) as usize == re.len(),
            "img chunk offset"
        );
        assert!(p.len() <= 247 - 3, "img chunk <= mtu");
        re.extend_from_slice(&p[6..]);
    }
    assert_eq!(re, j);
    let clr = proto::image_frames(3, None, 247);
    assert!(
        clr.len() == 1 && u32_at(&clr[0], 2) == 0,
        "img clear = total 0"
    );
    assert!(
        proto::image_frames(1, Some(&j), 23)[1..]
            .iter()
            .all(|p| p.len() <= 20),
        "img mtu 23 chunk 14"
    );
}

#[test]
fn aod_frames() {
    let j = jpg();
    let ao = proto::aod_frames(5, 2, 1, 30, &j, 185);
    assert!(
        ao[0].len() == 15 && ao[0][0] == 0x20 && ao[0][1] == 5 && ao[0][2] == 2 && ao[0][3] == 1,
        "aod header"
    );
    assert_eq!(
        ao[0][4] as u32 | (ao[0][5] as u32) << 8,
        60,
        "aod delay clamp 60"
    );
    assert!(
        u32_at(&ao[0], 6) == 1000 && u32_at(&ao[0], 10) == sum(&j),
        "aod total/sum"
    );
    let mut ra = Vec::new();
    for p in &ao[1..] {
        assert!(
            p[0] == 0x21 && u32_at(p, 2) as usize == ra.len(),
            "aod chunk"
        );
        ra.extend_from_slice(&p[6..]);
    }
    assert_eq!(ra, j);
}

#[test]
fn lyrics_frames() {
    let lines = vec![
        LrcLine::new(1500, "Một hai ba"),
        LrcLine::new(70000, "ố".repeat(120)),
    ];
    let lp = proto::lyr_all(7, &lines, 40);
    assert_eq!(lp[0], vec![0x41, 7, 2, 0, 1]);
    let mut got: std::collections::BTreeMap<u32, Vec<u8>> = Default::default();
    for p in &lp[1..] {
        assert!(p[0] == 0x42 && p[1] == 7 && p.len() <= 40 - 3, "lyr pkt");
        let i = p[2] as u32 | (p[3] as u32) << 8;
        got.entry(i).or_default().extend_from_slice(&p[6..]);
    }
    assert_eq!(u32_at(&got[&0], 0), 1500);
    assert_eq!(
        String::from_utf8(got[&0][4..].to_vec()).unwrap(),
        "Một hai ba"
    );
    let l1 = &got[&1][4..];
    assert!(l1.len() <= 150);
    assert_eq!(
        String::from_utf8(l1.to_vec()).unwrap(),
        "ố".repeat(l1.len() / 3)
    );
    let sy = proto::lyr_sync(7, 65432, true);
    assert!(
        sy[0] == 0x43 && u32_at(&sy, 2) == 65432 && sy[6] == 1,
        "lyr sync"
    );
}

#[test]
fn ota_frames() {
    let bin: Vec<u8> = (0..600u32).map(|i| i as u8).collect();
    let ob = proto::ota_begin(600, "0123456789abcdef0123456789abcdef");
    assert!(ob.len() == 37 && ob[0] == 1 && u32_at(&ob, 1) == 600);
    assert_eq!(&ob[5..37], b"0123456789abcdef0123456789abcdef");
    let od = proto::ota_data(&bin, 500, 247);
    assert!(
        od[0] == 2 && u32_at(&od, 1) == 500 && od.len() == 5 + 100,
        "ota tail"
    );
    assert_eq!(
        proto::ota_data(&bin, 0, 247).len(),
        247 - 3,
        "ota full pkt = mtu-3"
    );
    assert_eq!(proto::md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
}

#[test]
fn cfg_strings() {
    assert_eq!(proto::stats(37, 88, -5, true), "DS37|88|-1|1");
    assert_eq!(proto::stats(120, -3, 64, false), "DS100|0|64|0");
    // 2026-12-16 22:00 +07:00
    assert_eq!(proto::clock(1797433200, 420), "AC1797433200|420");
}

#[test]
fn versions() {
    assert!(util::ver_newer("v1.0.1", "1.0.0"));
    assert!(!util::ver_newer("v1.0", "1.0.0"));
    assert!(!util::ver_newer("abc", "1.0"));
    assert!(util::ver_newer("8.10", "8.9"));
}

#[test]
fn lrc_all() {
    let pl = lrc::parse(
        "[ar:x]\n[00:01.50]Mot\n[00:03]Hai\n[01:02.345][00:02.1]Ba <00:02.5>ba\n[00:05.00]\n",
    );
    assert_eq!(pl.len(), 4);
    assert!(
        pl[0].t == 1500
            && pl[1].t == 2100
            && pl[1].text == "Ba ba"
            && pl[2].t == 3000
            && pl[3].t == 62345,
        "{pl:?}"
    );
    assert!(lrc::cand("[00:01]Composed by: X\n[00:02]a\n[00:03]b", "s", 0).is_none());
    let c = LrcCand {
        lines: (0..20)
            .map(|i| LrcLine::new(10000 + i * 9000, "x"))
            .collect(),
        src: "s".into(),
        rep_dur_ms: 200000,
    };
    assert_eq!(lrc::score(&c, 200000), 100);
    assert!(lrc::score(&c, 120000) < 45);
    assert_eq!(
        lrc::sim("Chúng Ta Của Tương Lai", "chung ta cua tuong lai"),
        1.0
    );
    assert!(lrc::sim("abc", "xyz") < 0.2);
    assert_eq!(lrc::clean_title("Hello (Official Video) feat. X"), "Hello");
    assert_eq!(lrc::clean_artist("Son Tung M-TP - Topic"), "Son Tung M-TP");
    assert_eq!(lrc::clean_artist("A & B"), "A");
    assert!(
        lrc::index_at(&pl, 0) == -1
            && lrc::index_at(&pl, 2500) == 1
            && lrc::index_at(&pl, 999999) == 3
    );
}

#[test]
fn crop_and_cmd() {
    assert_eq!(util::crop_fill(1920, 1080, 480, 320), (150, 0, 1620, 1080));
    assert_eq!(util::crop_fill(1920, 1080, 320, 480), (600, 0, 720, 1080));
    assert_eq!(util::crop_fill(500, 1000, 320, 320), (0, 250, 500, 500));
    assert_eq!(proto::parse_cmd("VOLS:-2"), ("VOLS".into(), "-2".into()));
    assert_eq!(proto::parse_cmd("NEXT"), ("NEXT".into(), "".into()));
    assert_eq!(
        proto::parse_cmd("ACK:C:12:1"),
        ("ACK".into(), "C:12:1".into())
    );
}

#[test]
fn ytm_snapshot_and_cmds() {
    let snap = ytm::parse_snapshot("{\"id\":\"abcdefghijk\",\"index\":3,\"title\":\"Paris in the Rain\",\"artist\":\"Lauv\",\"album\":null,\"cover_url\":\"https://x/a.jpg\",\"playing\":true,\"liked\":false,\"disliked\":false,\"repeat\":\"off\",\"shuffle\":false,\"volume\":0.5,\"position\":75,\"duration\":216,\"up_next\":[{\"index\":4,\"id\":\"zzzzzzzzzzz\",\"title\":\"I Like Me Better\",\"artist\":\"Lauv\",\"cover_url\":null,\"duration\":197}]}").unwrap();
    assert!(
        snap.title == "Paris in the Rain"
            && snap.playing
            && snap.position_sec == 75
            && snap.duration_sec == 216
            && snap.album.is_empty()
    );
    let n = snap.next().unwrap();
    assert!(n.title == "I Like Me Better" && n.index == 4 && n.duration_sec == 197);
    assert!(
        ytm::parse_snapshot("{\"title\":\"\",\"up_next\":[]}")
            .unwrap()
            .next()
            .is_none()
    );
    assert!(
        snap.has_queue
            && !ytm::parse_snapshot("{\"title\":\"x\",\"playing\":true}")
                .unwrap()
                .has_queue
    );
    assert_eq!(
        ytm::enqueue("abcdefghijk", true),
        "{\"cmd\":\"enqueue\",\"value\":\"abcdefghijk\",\"next\":true}"
    );
    assert_eq!(
        ytm::jump(4, "zz"),
        "{\"cmd\":\"jump\",\"value\":4,\"id\":\"zz\"}"
    );
    assert_eq!(ytm::cmd("next"), "{\"cmd\":\"next\"}");
    assert!(ytm::search_body("a\"b").contains("\"query\":\"a\\\"b\""));
    assert!(ytm::search_body("x").contains(&format!("\"params\":\"{}\"", ytm::SONGS_FILTER)));
    assert!(serde_json::from_str::<serde_json::Value>(&ytm::search_body("x")).is_ok());
    assert!(serde_json::from_str::<serde_json::Value>(&ytm::next_body("abc")).is_ok());
    assert_eq!(ytm::parse_duration("3:22"), 202);
    assert_eq!(ytm::parse_duration("1:02:03"), 3723);
    assert_eq!(ytm::parse_duration("Lauv"), 0);
}

#[test]
fn ytm_search_parse() {
    let row = "{\"musicResponsiveListItemRenderer\":{\"thumbnail\":{\"musicThumbnailRenderer\":{\"thumbnail\":{\"thumbnails\":[{\"url\":\"s.jpg\"},{\"url\":\"l.jpg\"}]}}},".to_string()
        + "\"flexColumns\":[{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Paris in the Rain\"}]}}},"
        + "{\"musicResponsiveListItemFlexColumnRenderer\":{\"text\":{\"runs\":[{\"text\":\"Lauv\"},{\"text\":\" & \"},{\"text\":\"Friend\"},{\"text\":\" • \"},{\"text\":\"I met you when I was 18.\",\"navigationEndpoint\":{\"browseEndpoint\":{\"browseEndpointContextSupportedConfigs\":{\"browseEndpointContextMusicConfig\":{\"pageType\":\"MUSIC_PAGE_TYPE_ALBUM\"}}}}},{\"text\":\" • \"},{\"text\":\"3:36\"}]}}}],"
        + "\"playlistItemData\":{\"videoId\":\"abcdefghijk\"}}}";
    let json = format!(
        "{{\"contents\":{{\"tabbedSearchResultsRenderer\":{{\"tabs\":[{{\"tabRenderer\":{{\"content\":{{\"sectionListRenderer\":{{\"contents\":[{{\"itemSectionRenderer\":{{}}}},{{\"musicShelfRenderer\":{{\"contents\":[{},{}]}}}}]}}}}}}}}]}}}}}}",
        row,
        row.replace("abcdefghijk", "")
    );
    let f = ytm::parse_search(&json);
    assert_eq!(f.len(), 1);
    let s = &f[0];
    assert_eq!(s.id, "abcdefghijk");
    assert_eq!(s.title, "Paris in the Rain");
    assert_eq!(s.artist, "Lauv & Friend");
    assert_eq!(s.album, "I met you when I was 18.");
    assert_eq!(s.duration_sec, 216);
    assert_eq!(s.thumb, "l.jpg");
    assert!(ytm::parse_search("{}").is_empty());
}

#[test]
fn ytm_next_parse() {
    // Dang du kien cua youtubei/v1/next (se doi chieu voi du lieu that trong CI --selftest).
    let item = |id: &str, t: &str| {
        format!(
            "{{\"playlistPanelVideoRenderer\":{{\"videoId\":\"{id}\",\"title\":{{\"runs\":[{{\"text\":\"{t}\"}}]}},\"longBylineText\":{{\"runs\":[{{\"text\":\"Lauv\"}},{{\"text\":\" • \"}},{{\"text\":\"Album X\",\"navigationEndpoint\":{{\"browseEndpoint\":{{\"browseEndpointContextSupportedConfigs\":{{\"browseEndpointContextMusicConfig\":{{\"pageType\":\"MUSIC_PAGE_TYPE_ALBUM\"}}}}}}}}}},{{\"text\":\" • \"}},{{\"text\":\"2018\"}}]}},\"lengthText\":{{\"runs\":[{{\"text\":\"3:17\"}}]}},\"thumbnail\":{{\"thumbnails\":[{{\"url\":\"a\"}},{{\"url\":\"b\"}}]}}}}}}"
        )
    };
    let json = format!(
        "{{\"contents\":{{\"singleColumnMusicWatchNextResultsRenderer\":{{\"tabbedRenderer\":{{\"watchNextTabbedResultsRenderer\":{{\"tabs\":[{{\"tabRenderer\":{{\"content\":{{\"musicQueueRenderer\":{{\"content\":{{\"playlistPanelRenderer\":{{\"contents\":[{},{},{},{{\"automixPreviewVideoRenderer\":{{}}}}]}}}}}}}}}}}}]}}}}}}}}}}",
        item("aaaaaaaaaaa", "One"),
        item("bbbbbbbbbbb", "Two"),
        item("aaaaaaaaaaa", "One again")
    );
    let q = ytm::parse_next(&json);
    assert_eq!(q.len(), 2, "trung id bi bo");
    assert_eq!(q[1].id, "bbbbbbbbbbb");
    assert_eq!(q[1].title, "Two");
    assert_eq!(q[1].artist, "Lauv");
    assert_eq!(q[1].album, "Album X");
    assert_eq!(q[1].duration_sec, 197);
    assert_eq!(q[1].thumb, "b");
}
