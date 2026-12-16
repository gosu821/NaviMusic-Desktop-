//! Phan tich LRC, cham diem do khop, so sanh ten (giong app Android va ban C#).

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Debug, PartialEq)]
pub struct LrcLine {
    pub t: i64,
    pub text: String,
}

impl LrcLine {
    pub fn new(t: i64, text: impl Into<String>) -> Self {
        Self {
            t,
            text: text.into(),
        }
    }
}

/// Loi co thoi gian tu mot nguon + thoi luong bai ma nguon do bao (de cham diem).
#[derive(Clone, Debug)]
pub struct LrcCand {
    pub lines: Vec<LrcLine>,
    pub src: String,
    pub rep_dur_ms: i64,
}

static TS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]").unwrap());
static ENH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\d+:\d+(?:[.:]\d+)?>").unwrap());
static META: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(作词|作曲|编曲|制作人?|混音|母带|录音|监制|词|曲|lyrics?|music|composed?|arranged|produced|written)\s*(by)?\s*[:：]").unwrap()
});
static WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static TITLE_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*[\(\[][^\)\]]*(official|video|audio|lyric|lyrics|mv|m/v|hd|4k|remaster|visualizer|live)[^\)\]]*[\)\]]").unwrap()
});
static FEAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*(feat\.?|ft\.?)\s.*$").unwrap());
static TOPIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*-\s*Topic$").unwrap());

pub fn parse(text: &str) -> Vec<LrcLine> {
    let mut o = Vec::new();
    for raw in text.replace('\r', "").split('\n') {
        let ms: Vec<_> = TS.captures_iter(raw).collect();
        let Some(last) = ms.last() else { continue };
        let end = last.get(0).unwrap().end();
        let body = ENH.replace_all(&raw[end..], "").trim().to_string();
        if body.is_empty() {
            continue;
        }
        for m in &ms {
            let mm: i64 = m[1].parse().unwrap_or(0);
            let ss: i64 = m[2].parse().unwrap_or(0);
            let f = m.get(3).map_or("", |x| x.as_str());
            let frac: i64 = match f.len() {
                0 => 0,
                1 => f.parse::<i64>().unwrap_or(0) * 100,
                2 => f.parse::<i64>().unwrap_or(0) * 10,
                _ => f[..3].parse().unwrap_or(0),
            };
            o.push(LrcLine::new(mm * 60000 + ss * 1000 + frac, body.clone()));
        }
    }
    o.sort_by_key(|x| x.t);
    o
}

/// Loi co thoi gian hop le (>= 3 dong, bo dong "tac gia / sang tac").
pub fn cand(text: &str, src: &str, rep_dur_ms: i64) -> Option<LrcCand> {
    let l: Vec<_> = parse(text)
        .into_iter()
        .filter(|x| !META.is_match(&x.text))
        .collect();
    (l.len() >= 3).then(|| LrcCand {
        lines: l,
        src: src.into(),
        rep_dur_ms,
    })
}

/// Diem 0..100: loi nay co khop bai dang phat (thoi luong) khong.
pub fn score(c: &LrcCand, dur_ms: i64) -> i32 {
    let mut s = 100;
    let first = c.lines[0].t;
    let last = c.lines[c.lines.len() - 1].t;
    if c.lines.len() < 8 {
        s -= 25;
    }
    if dur_ms > 0 {
        if c.rep_dur_ms > 0 {
            let d = (c.rep_dur_ms - dur_ms).abs() / 1000;
            s -= if d <= 2 {
                0
            } else if d <= 5 {
                10
            } else if d <= 10 {
                35
            } else {
                60
            };
        }
        let cov = last as f64 / dur_ms as f64;
        s -= if cov > 1.03 {
            60
        } else if cov >= 0.80 {
            0
        } else if cov >= 0.60 {
            15
        } else {
            40
        };
        if first as f64 > dur_ms as f64 * 0.3 {
            s -= 30;
        }
    } else {
        s -= 10;
    }
    s.clamp(0, 100)
}

pub fn norm(s: &str) -> String {
    let mut o = String::new();
    for ch in s.to_lowercase().nfd() {
        if is_combining_mark(ch) {
            continue;
        }
        let c = if ch == 'đ' { 'd' } else { ch };
        o.push(
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ' {
                c
            } else {
                ' '
            },
        );
    }
    WS.replace_all(&o, " ").trim().to_string()
}

/// Do giong 2 chuoi (Dice theo cap ky tu), 0..1.
pub fn sim(a0: &str, b0: &str) -> f64 {
    let a: Vec<char> = norm(a0).chars().filter(|c| *c != ' ').collect();
    let b: Vec<char> = norm(b0).chars().filter(|c| *c != ' ').collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return 0.0;
    }
    let mut m: HashMap<(char, char), i32> = HashMap::new();
    for w in a.windows(2) {
        *m.entry((w[0], w[1])).or_default() += 1;
    }
    let mut hit = 0;
    for w in b.windows(2) {
        if let Some(v) = m.get_mut(&(w[0], w[1])) {
            if *v > 0 {
                hit += 1;
                *v -= 1;
            }
        }
    }
    2.0 * hit as f64 / (a.len() - 1 + b.len() - 1) as f64
}

pub fn clean_title(t: &str) -> String {
    let s = TITLE_TAG.replace_all(t, "");
    FEAT.replace(&s, "").trim().to_string()
}

pub fn clean_artist(a: &str) -> String {
    let mut s = TOPIC.replace(a, "").to_string();
    if let Some(i) = s.find(" & ") {
        s.truncate(i);
    }
    if let Some(i) = s.find(", ") {
        s.truncate(i);
    }
    s.trim().to_string()
}

/// Dong dang hat tai vi tri pos_ms (-1 = chua toi dong dau).
pub fn index_at(l: &[LrcLine], pos_ms: i64) -> i32 {
    let mut r = -1;
    for (i, x) in l.iter().enumerate() {
        if x.t <= pos_ms {
            r = i as i32;
        } else {
            break;
        }
    }
    r
}
