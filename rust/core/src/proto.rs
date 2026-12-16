//! Goi BLE gui sang ESP32 (cung dinh dang voi app Android NaviMusic Bridge va ban C# 1.1.1).

use crate::lrc::LrcLine;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// UUID 128 bit dang so (doi sang GUID cua Windows bang `GUID::from_u128`).
pub type Uuid = u128;

const fn u(n: u128) -> Uuid {
    // "7a5c000N-6d1e-4f3a-9b52-0c3d8e1f2a10"
    (0x7a5c_0000_u128 + n) << 96 | 0x6d1e_4f3a_9b52_0c3d_8e1f_2a10_u128
}

pub const SVC: Uuid = u(0x1);
pub const MEDIA: Uuid = u(0x3);
pub const CTRL: Uuid = u(0x4);
pub const COVER: Uuid = u(0x8);
pub const CFG: Uuid = u(0x9);
pub const AOD: Uuid = u(0xa);
pub const LYR: Uuid = u(0xc);
pub const OTA: Uuid = u(0xd);

/// Bo dau tieng Viet, chi giu ASCII in duoc, bo '|', cat do dai. Rong => "-" neu `dash`.
pub fn ascii(s: &str, max: usize, dash: bool) -> String {
    if s.trim().is_empty() {
        return if dash { "-".into() } else { String::new() };
    }
    let mut o = String::new();
    for ch0 in s.nfd() {
        let ch = match ch0 {
            'đ' => 'd',
            'Đ' => 'D',
            c => c,
        };
        if is_combining_mark(ch) {
            continue;
        }
        if (' '..='~').contains(&ch) && ch != '|' {
            o.push(ch);
        }
    }
    let mut o: String = o.trim().to_string();
    if o.len() > max {
        o.truncate(max);
    }
    if o.is_empty() && dash { "-".into() } else { o }
}

/// MEDIA: ten|ca si|bai tiep|ca si tiep|1/0
pub fn media_line(
    title: &str,
    artist: &str,
    next_title: &str,
    next_artist: &str,
    playing: bool,
) -> String {
    if title.trim().is_empty() {
        return "-|-|-|-|0".into();
    }
    format!(
        "{}|{}|{}|{}|{}",
        ascii(title, 70, true),
        ascii(artist, 40, true),
        ascii(next_title, 45, true),
        ascii(next_artist, 35, true),
        if playing { "1" } else { "0" }
    )
}

fn le32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn le16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
/// Tong cac byte (u32, tran thi quay vong) - ESP32 dung de kiem tra anh.
pub fn sum(d: &[u8]) -> u32 {
    d.iter().fold(0u32, |s, &x| s.wrapping_add(x as u32))
}
pub fn chunk(mtu: usize) -> usize {
    (mtu as i64 - 3 - 6).clamp(14, 238) as usize
}

/// Anh bia (kenh COVER): header 25 byte [0x01,frame,total,sum,...] + goi [0x02,frame,offset,data]. `None` => xoa anh.
pub fn image_frames(frame: u8, jpeg: Option<&[u8]>, mtu: usize) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let mut h = vec![0u8; 25];
    h[0] = 1;
    h[1] = frame;
    le32(&mut h, 2, jpeg.map_or(0, |j| j.len() as u32));
    le32(&mut h, 6, jpeg.map_or(0, sum));
    list.push(h);
    let Some(jpeg) = jpeg else { return list };
    let ch = chunk(mtu);
    let mut off = 0;
    while off < jpeg.len() {
        let n = ch.min(jpeg.len() - off);
        let mut p = vec![0u8; 6 + n];
        p[0] = 2;
        p[1] = frame;
        le32(&mut p, 2, off as u32);
        p[6..].copy_from_slice(&jpeg[off..off + n]);
        list.push(p);
        off += ch;
    }
    list
}

pub fn aod_clear() -> Vec<u8> {
    vec![0x22]
}

/// Anh man cho (kenh AOD): header [0x20,seq,item,orient,delay u16,total u32,sum u32] + goi [0x21,seq,offset,data].
/// orient 0 = ngang 480x320, 1 = doc 320x480.
pub fn aod_frames(
    seq: u8,
    item: u8,
    orient: u8,
    delay_ms: i32,
    jpeg: &[u8],
    mtu: usize,
) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let mut h = vec![0u8; 15];
    h[0] = 0x20;
    h[1] = seq;
    h[2] = item;
    h[3] = orient;
    le16(&mut h, 4, delay_ms.clamp(60, 60000) as u16);
    le32(&mut h, 6, jpeg.len() as u32);
    le32(&mut h, 10, sum(jpeg));
    list.push(h);
    let ch = chunk(mtu);
    let mut off = 0;
    while off < jpeg.len() {
        let n = ch.min(jpeg.len() - off);
        let mut p = vec![0u8; 6 + n];
        p[0] = 0x21;
        p[1] = seq;
        le32(&mut p, 2, off as u32);
        p[6..].copy_from_slice(&jpeg[off..off + n]);
        list.push(p);
        off += ch;
    }
    list
}

pub fn lyr_clear(id: u8) -> Vec<u8> {
    vec![0x40, id]
}

/// Loi bai hat: [0x41,id,tong u16,1] roi moi dong [0x42,id,idx u16,phan,tongphan,(t_ms u32 + UTF-8)].
pub fn lyr_all(id: u8, lines: &[LrcLine], mtu: usize) -> Vec<Vec<u8>> {
    let chunk = (mtu as i64 - 3 - 6).clamp(10, 230) as usize;
    let cnt = lines.len();
    let mut list = vec![vec![
        0x41,
        id,
        (cnt & 0xFF) as u8,
        ((cnt >> 8) & 0xFF) as u8,
        1,
    ]];
    for (i, l) in lines.iter().enumerate() {
        let text: String = l.text.nfc().collect();
        let mut tx = text.into_bytes();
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
            let mut pk = vec![
                0x42,
                id,
                (i & 0xFF) as u8,
                ((i >> 8) & 0xFF) as u8,
                p as u8,
                parts as u8,
            ];
            pk.extend_from_slice(&pl[p * chunk..p * chunk + n]);
            list.push(pk);
        }
    }
    list
}

pub fn lyr_sync(id: u8, pos_ms: i64, playing: bool) -> Vec<u8> {
    let mut b = vec![0u8; 7];
    b[0] = 0x43;
    b[1] = id;
    le32(&mut b, 2, pos_ms.clamp(0, i32::MAX as i64) as u32);
    b[6] = playing as u8;
    b
}

/// OTA: 0x01 | size LE | md5 hex 32 ky tu.
pub fn ota_begin(size: usize, md5_hex: &str) -> Vec<u8> {
    let mut b = vec![0u8; 37];
    b[0] = 1;
    le32(&mut b, 1, size as u32);
    let m = md5_hex.as_bytes();
    let n = m.len().min(32);
    b[5..5 + n].copy_from_slice(&m[..n]);
    b
}

/// OTA: 0x02 | offset LE | du lieu (toi da mtu - 3 - 5).
pub fn ota_data(bin: &[u8], off: usize, mtu: usize) -> Vec<u8> {
    let pay = (mtu as i64 - 3 - 5).max(15) as usize;
    let n = pay.min(bin.len() - off);
    let mut b = vec![0u8; 5];
    b[0] = 2;
    le32(&mut b, 1, off as u32);
    b.extend_from_slice(&bin[off..off + n]);
    b
}

pub fn ota_abort() -> Vec<u8> {
    vec![4]
}

/// CFG thong so laptop: DS<cpu>|<ram>|<pin, -1 = khong co>|<sac>.
pub fn stats(cpu: i32, ram: i32, bat: i32, charging: bool) -> String {
    format!(
        "DS{}|{}|{}|{}",
        cpu.clamp(0, 100),
        ram.clamp(0, 100),
        if bat < 0 { -1 } else { bat.clamp(0, 100) },
        charging as u8
    )
}

/// CFG dong bo gio: AC<epoch giay>|<lech mui gio, phut>.
pub fn clock(epoch_sec: i64, offset_min: i32) -> String {
    format!("AC{epoch_sec}|{offset_min}")
}

/// MD5 dang hex chu thuong (header OTA).
pub fn md5_hex(b: &[u8]) -> String {
    use md5::{Digest, Md5};
    let h = Md5::digest(b);
    h.iter().map(|x| format!("{x:02x}")).collect()
}

/// Lenh CTRL tu ESP32: "NEXT", "VOLS:-2", "ACK:C:12:1", ...
pub fn parse_cmd(raw: &str) -> (String, String) {
    let c = raw.trim();
    match c.find(':') {
        Some(i) => (c[..i].to_string(), c[i + 1..].to_string()),
        None => (c.to_string(), String::new()),
    }
}
