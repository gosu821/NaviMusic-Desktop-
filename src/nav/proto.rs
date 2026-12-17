//! BLE packets sent to the ESP32 NaviMusic firmware (same format as the Android app NaviMusic Bridge).

use super::lrc::LrcLine;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use uuid::Uuid;

const fn u(n: u8) -> Uuid {
    // 7a5c000N-6d1e-4f3a-9b52-0c3d8e1f2a10
    Uuid::from_u128(0x7a5c_0000_6d1e_4f3a_9b52_0c3d_8e1f_2a10 | ((n as u128) << 96))
}
pub const SVC: Uuid = u(0x1);
pub const MEDIA: Uuid = u(0x3);
pub const CTRL: Uuid = u(0x4);
pub const COVER: Uuid = u(0x8);
pub const CFG: Uuid = u(0x9);
pub const AOD: Uuid = u(0xa);
pub const LYR: Uuid = u(0xc);
pub const OTA: Uuid = u(0xd);

/// Strip Vietnamese accents, keep printable ASCII without '|', cut to `max` chars. Empty gives "-" when `dash`.
pub fn ascii(s: &str, max: usize, dash: bool) -> String {
    if s.trim().is_empty() {
        return if dash { "-".into() } else { String::new() };
    }
    let mut o = String::new();
    for c0 in s.nfd() {
        let c = match c0 {
            'đ' => 'd',
            'Đ' => 'D',
            c => c,
        };
        if is_combining_mark(c) {
            continue;
        }
        if (' '..='~').contains(&c) && c != '|' {
            o.push(c);
        }
    }
    let mut o: String = o.trim().to_string();
    if o.len() > max {
        o.truncate(max);
    }
    if o.is_empty() && dash { "-".into() } else { o }
}

/// MEDIA: title|artist|next title|next artist|1/0
pub fn media_line(title: &str, artist: &str, next_title: &str, next_artist: &str, playing: bool) -> String {
    if title.trim().is_empty() {
        return "-|-|-|-|0".into();
    }
    format!(
        "{}|{}|{}|{}|{}",
        ascii(title, 70, true),
        ascii(artist, 40, true),
        ascii(next_title, 45, true),
        ascii(next_artist, 35, true),
        if playing { 1 } else { 0 }
    )
}

fn le32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn le16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
fn sum(d: &[u8]) -> u32 {
    d.iter().fold(0u32, |a, &x| a.wrapping_add(x as u32))
}
pub fn chunk(mtu: usize) -> usize {
    (mtu as i64 - 3 - 6).clamp(14, 238) as usize
}

fn split(kind: u8, id: u8, data: &[u8], mtu: usize, out: &mut Vec<Vec<u8>>) {
    let ch = chunk(mtu);
    let mut off = 0;
    while off < data.len() {
        let n = ch.min(data.len() - off);
        let mut p = vec![0u8; 6 + n];
        p[0] = kind;
        p[1] = id;
        le32(&mut p, 2, off as u32);
        p[6..].copy_from_slice(&data[off..off + n]);
        out.push(p);
        off += n;
    }
}

/// Cover art (COVER): 25 byte header [0x01,frame,total,sum,...] then [0x02,frame,offset,data]. `None` clears the image.
pub fn image_frames(frame: u8, jpeg: Option<&[u8]>, mtu: usize) -> Vec<Vec<u8>> {
    let mut h = vec![0u8; 25];
    h[0] = 1;
    h[1] = frame;
    le32(&mut h, 2, jpeg.map_or(0, |j| j.len() as u32));
    le32(&mut h, 6, jpeg.map_or(0, sum));
    let mut list = vec![h];
    if let Some(j) = jpeg {
        split(2, frame, j, mtu, &mut list);
    }
    list
}

pub fn aod_clear() -> Vec<u8> {
    vec![0x22]
}

/// Screensaver image (AOD): header [0x20,seq,item,orient,delay u16,total u32,sum u32] then [0x21,seq,offset,data].
/// orient 0 = landscape 480x320, 1 = portrait 320x480.
pub fn aod_frames(seq: u8, item: u8, orient: u8, delay_ms: i32, jpeg: &[u8], mtu: usize) -> Vec<Vec<u8>> {
    let mut h = vec![0u8; 15];
    h[0] = 0x20;
    h[1] = seq;
    h[2] = item;
    h[3] = orient;
    le16(&mut h, 4, delay_ms.clamp(60, 60000) as u16);
    le32(&mut h, 6, jpeg.len() as u32);
    le32(&mut h, 10, sum(jpeg));
    let mut list = vec![h];
    split(0x21, seq, jpeg, mtu, &mut list);
    list
}

pub fn lyr_clear(id: u8) -> Vec<u8> {
    vec![0x40, id]
}

/// Lyrics: [0x41,id,count u16,1] then per line [0x42,id,idx u16,part,parts,(t_ms u32 + UTF-8)].
/// Lines with word timing also get [0x44,id,idx u16,first,count, count x (end byte u8, start u16, dur u16)]:
/// each word ends at that byte of the line's UTF-8, starts `start` ms after the line, lasts `dur` ms.
pub fn lyr_all(id: u8, lines: &[LrcLine], mtu: usize) -> Vec<Vec<u8>> {
    let chunk = (mtu as i64 - 3 - 6).clamp(10, 230) as usize;
    let cnt = lines.len();
    let mut list = vec![vec![0x41, id, (cnt & 0xFF) as u8, ((cnt >> 8) & 0xFF) as u8, 1]];
    let mut words = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let (mut tx, ends) = line_bytes(l);
        if tx.len() > 150 {
            let mut n = 150;
            while n > 0 && (tx[n] & 0xC0) == 0x80 {
                n -= 1;
            }
            tx.truncate(n);
        }
        let t = l.t.clamp(0, i32::MAX as i64) as u32;
        let mut pl = t.to_le_bytes().to_vec();
        pl.extend_from_slice(&tx);
        let parts = pl.len().div_ceil(chunk);
        for p in 0..parts {
            let n = chunk.min(pl.len() - p * chunk);
            let mut pk = vec![0x42, id, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8, p as u8, parts as u8];
            pk.extend_from_slice(&pl[p * chunk..p * chunk + n]);
            list.push(pk);
        }
        // word timing: only the words inside the (possibly shortened) text
        let ws: Vec<(u8, u16, u16)> = l
            .words
            .iter()
            .zip(ends)
            .filter(|(_, e)| *e > 0 && *e <= tx.len())
            .map(|(w, e)| (e as u8, (w.t - l.t).clamp(0, 65535) as u16, w.dur.clamp(1, 65535) as u16))
            .collect();
        let per = ((mtu as i64 - 3 - 6) / 5).clamp(2, 40) as usize;
        for (k, c) in ws.chunks(per).enumerate() {
            let mut pk = vec![0x44, id, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8, (k * per) as u8, c.len() as u8];
            for (e, st, d) in c {
                pk.push(*e);
                pk.extend_from_slice(&st.to_le_bytes());
                pk.extend_from_slice(&d.to_le_bytes());
            }
            words.push(pk);
        }
    }
    // word timing after every line: the ESP32 keeps it beside lines it already has
    list.extend(words);
    list
}

/// A line's NFC UTF-8, and where each of its words ends in it (empty without word timing).
fn line_bytes(l: &LrcLine) -> (Vec<u8>, Vec<usize>) {
    if l.words.is_empty() {
        return (l.text.nfc().collect::<String>().into_bytes(), vec![]);
    }
    let mut tx = Vec::new();
    let mut ends = Vec::new();
    for w in &l.words {
        tx.extend(w.text.nfc().collect::<String>().into_bytes());
        ends.push(tx.len());
    }
    (tx, ends)
}

pub fn lyr_sync(id: u8, pos_ms: i64, playing: bool) -> Vec<u8> {
    let mut b = vec![0u8; 7];
    b[0] = 0x43;
    b[1] = id;
    le32(&mut b, 2, pos_ms.clamp(0, i32::MAX as i64) as u32);
    b[6] = playing as u8;
    b
}

/// OTA: 0x01 | size LE | md5 hex (32 chars).
pub fn ota_begin(size: usize, md5_hex: &str) -> Vec<u8> {
    let mut b = vec![0u8; 37];
    b[0] = 1;
    le32(&mut b, 1, size as u32);
    let m = md5_hex.as_bytes();
    let n = m.len().min(32);
    b[5..5 + n].copy_from_slice(&m[..n]);
    b
}

/// OTA: 0x02 | offset LE | data (at most mtu - 3 - 5).
pub fn ota_data(bin: &[u8], off: usize, mtu: usize) -> Vec<u8> {
    let pay = (mtu as i64 - 3 - 5).max(15) as usize;
    let n = pay.min(bin.len() - off);
    let mut b = vec![0u8; 5 + n];
    b[0] = 2;
    le32(&mut b, 1, off as u32);
    b[5..].copy_from_slice(&bin[off..off + n]);
    b
}

pub fn ota_abort() -> Vec<u8> {
    vec![4]
}

/// CFG laptop stats: DS<cpu>|<ram>|<battery, -1 = none>|<charging>.
pub fn stats(cpu: i32, ram: i32, bat: i32, charging: bool) -> String {
    format!("DS{}|{}|{}|{}", cpu.clamp(0, 100), ram.clamp(0, 100), if bat < 0 { -1 } else { bat.clamp(0, 100) }, charging as i32)
}

/// CFG clock sync: AC<epoch seconds>|<UTC offset, minutes>.
pub fn clock<Tz: chrono::TimeZone>(now: &chrono::DateTime<Tz>) -> String {
    use chrono::Offset;
    format!("AC{}|{}", now.timestamp(), now.offset().fix().local_minus_utc() / 60)
}

/// CTRL command from the ESP32: "NEXT", "VOLS:-2", "ACK:C:12:1" -> (name, arg).
pub fn parse_cmd(raw: &str) -> (String, String) {
    let c = raw.trim();
    match c.find(':') {
        Some(i) => (c[..i].to_string(), c[i + 1..].to_string()),
        None => (c.to_string(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::lrc::LrcLine;

    fn u32at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    #[test]
    fn lyrics_word_timing() {
        use crate::nav::lrc::Word;
        let w = |t, dur, s: &str| Word { t, dur, text: s.into() };
        let l = LrcLine { t: 1000, text: String::new(), words: vec![w(1000, 300, "Một "), w(1400, 500, "hai")] };
        let lp = lyr_all(3, &[l], 247);
        let line = lp.iter().find(|p| p[0] == 0x42).unwrap();
        assert_eq!(&line[10..], "Một hai".as_bytes());
        let wp = lp.iter().find(|p| p[0] == 0x44).unwrap();
        assert_eq!(&wp[..6], &[0x44, 3, 0, 0, 0, 2]);
        // "Một " is 6 bytes (ộ is 3), starts at 0 ms for 300; "hai" ends at 9, starts 400 ms later for 500
        assert_eq!(&wp[6..], &[6, 0, 0, 44, 1, 9, 144, 1, 244, 1]);
        assert_eq!(lp.last().unwrap()[0], 0x44);
    }

    #[test]
    fn uuids() {
        assert_eq!(SVC.to_string(), "7a5c0001-6d1e-4f3a-9b52-0c3d8e1f2a10");
        assert_eq!(OTA.to_string(), "7a5c000d-6d1e-4f3a-9b52-0c3d8e1f2a10");
    }

    #[test]
    fn ascii_and_media() {
        assert_eq!(ascii("Đường về nhà|Hà Nội", 99, true), "Duong ve nhaHa Noi");
        assert_eq!(ascii("", 10, true), "-");
        assert_eq!(ascii("   ", 10, false), "");
        assert_eq!(ascii("abcdef", 3, true), "abc");
        assert_eq!(media_line("Sơn Tùng", "M-TP", "", "", true), "Son Tung|M-TP|-|-|1");
        assert_eq!(media_line("", "x", "", "", true), "-|-|-|-|0");
        assert_eq!(media_line("A", "B", "Chạy ngay đi", "Sơn Tùng", false), "A|B|Chay ngay di|Son Tung|0");
    }

    #[test]
    fn cover_frames() {
        let jpg: Vec<u8> = (0..1000).map(|i| (i * 7) as u8).collect();
        let fr = image_frames(9, Some(&jpg), 247);
        assert!(fr[0].len() == 25 && fr[0][0] == 1 && fr[0][1] == 9);
        assert_eq!(u32at(&fr[0], 2), 1000);
        assert_eq!(u32at(&fr[0], 6), jpg.iter().map(|&b| b as u32).sum::<u32>());
        let mut re = vec![];
        for p in &fr[1..] {
            assert!(p[0] == 2 && p[1] == 9 && u32at(p, 2) as usize == re.len());
            assert!(p.len() <= 247 - 3);
            re.extend_from_slice(&p[6..]);
        }
        assert_eq!(re, jpg);
        let clr = image_frames(3, None, 247);
        assert!(clr.len() == 1 && u32at(&clr[0], 2) == 0);
        assert!(image_frames(1, Some(&jpg), 23)[1..].iter().all(|p| p.len() <= 20));
    }

    #[test]
    fn aod() {
        let jpg: Vec<u8> = (0..1000).map(|i| (i * 7) as u8).collect();
        let ao = aod_frames(5, 2, 1, 30, &jpg, 185);
        assert!(ao[0].len() == 15 && ao[0][..4] == [0x20, 5, 2, 1]);
        assert_eq!(ao[0][4] as u16 | (ao[0][5] as u16) << 8, 60);
        assert!(u32at(&ao[0], 6) == 1000 && u32at(&ao[0], 10) == jpg.iter().map(|&b| b as u32).sum::<u32>());
        let mut ra = vec![];
        for p in &ao[1..] {
            assert!(p[0] == 0x21 && u32at(p, 2) as usize == ra.len());
            ra.extend_from_slice(&p[6..]);
        }
        assert_eq!(ra, jpg);
    }

    #[test]
    fn lyrics() {
        let lines = vec![LrcLine { t: 1500, text: "Một hai ba".into(), ..Default::default() }, LrcLine { t: 70000, text: "ố".repeat(120), ..Default::default() }];
        let lp = lyr_all(7, &lines, 40);
        assert_eq!(lp[0], vec![0x41, 7, 2, 0, 1]);
        let mut got: std::collections::BTreeMap<usize, Vec<u8>> = Default::default();
        for p in &lp[1..] {
            assert!(p[0] == 0x42 && p[1] == 7 && p.len() <= 40 - 3);
            got.entry(p[2] as usize | (p[3] as usize) << 8).or_default().extend_from_slice(&p[6..]);
        }
        assert_eq!(u32at(&got[&0], 0), 1500);
        assert_eq!(std::str::from_utf8(&got[&0][4..]).unwrap(), "Một hai ba");
        let l1 = &got[&1][4..];
        assert!(l1.len() <= 150 && std::str::from_utf8(l1).unwrap() == "ố".repeat(l1.len() / 3));
        let sy = lyr_sync(7, 65432, true);
        assert!(sy[0] == 0x43 && u32at(&sy, 2) == 65432 && sy[6] == 1);
    }

    #[test]
    fn ota() {
        let bin: Vec<u8> = (0..600).map(|i| i as u8).collect();
        let ob = ota_begin(600, "0123456789abcdef0123456789abcdef");
        assert!(ob.len() == 37 && ob[0] == 1 && u32at(&ob, 1) == 600 && &ob[5..37] == b"0123456789abcdef0123456789abcdef");
        let od = ota_data(&bin, 500, 247);
        assert!(od[0] == 2 && u32at(&od, 1) == 500 && od.len() == 5 + 100);
        assert_eq!(ota_data(&bin, 0, 247).len(), 247 - 3);
    }

    #[test]
    fn cfg() {
        assert_eq!(stats(37, 88, -5, true), "DS37|88|-1|1");
        assert_eq!(stats(120, -3, 64, false), "DS100|0|64|0");
        use chrono::TimeZone;
        let t = chrono::FixedOffset::east_opt(7 * 3600).unwrap().with_ymd_and_hms(2026, 12, 16, 22, 0, 0).unwrap();
        assert_eq!(clock(&t), "AC1797433200|420");
        assert_eq!(parse_cmd("VOLS:-2"), ("VOLS".into(), "-2".into()));
        assert_eq!(parse_cmd("NEXT"), ("NEXT".into(), "".into()));
        assert_eq!(parse_cmd("ACK:C:12:1"), ("ACK".into(), "C:12:1".into()));
    }
}
