//! Play queue: order, current song, shuffle and repeat. No I/O, fully tested.

use crate::ytm::model::Song;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub uid: u64,
    pub song: Song,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Queue {
    pub items: Vec<Entry>,
    pub cur: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// uids in the order before shuffling, to restore it.
    orig: Vec<u64>,
    next_uid: u64,
    /// Autoplay source: radio playlist and its continuation token.
    pub radio_pl: Option<String>,
    pub radio_cont: Option<String>,
}

impl Queue {
    fn mk(&mut self, s: Song) -> Entry {
        self.next_uid += 1;
        Entry { uid: self.next_uid, song: s }
    }

    pub fn current(&self) -> Option<&Song> {
        self.cur.and_then(|i| self.items.get(i)).map(|e| &e.song)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Replace the queue with `songs`, starting at `start`.
    pub fn set(&mut self, songs: Vec<Song>, start: usize) {
        self.items = songs.into_iter().map(|s| self.mk(s)).collect::<Vec<_>>();
        self.cur = if self.items.is_empty() { None } else { Some(start.min(self.items.len() - 1)) };
        self.radio_pl = None;
        self.radio_cont = None;
        self.orig.clear();
        if self.shuffle {
            self.shuffle_rest();
        }
    }

    fn shuffle_rest(&mut self) {
        self.orig = self.items.iter().map(|e| e.uid).collect();
        let from = self.cur.map_or(0, |c| c + 1);
        if from < self.items.len() {
            fastrand::shuffle(&mut self.items[from..]);
        }
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            self.shuffle_rest();
        } else {
            // restore the original order; songs added while shuffled keep their place at the end
            let cur_uid = self.cur.map(|c| self.items[c].uid);
            let pos = |uid: u64, orig: &[u64]| orig.iter().position(|&x| x == uid).unwrap_or(usize::MAX);
            let orig = std::mem::take(&mut self.orig);
            self.items.sort_by_key(|e| pos(e.uid, &orig));
            self.cur = cur_uid.and_then(|u| self.items.iter().position(|e| e.uid == u));
        }
    }

    /// Insert right after the current song.
    pub fn add_next(&mut self, songs: Vec<Song>) {
        let at = self.cur.map_or(self.items.len(), |c| c + 1);
        let es: Vec<Entry> = songs.into_iter().map(|s| self.mk(s)).collect();
        for (k, e) in es.into_iter().enumerate() {
            self.items.insert(at + k, e);
        }
        if self.cur.is_none() && !self.items.is_empty() {
            self.cur = Some(0);
        }
    }

    pub fn add_end(&mut self, songs: Vec<Song>) {
        for s in songs {
            let e = self.mk(s);
            self.items.push(e);
        }
        if self.cur.is_none() && !self.items.is_empty() {
            self.cur = Some(0);
        }
    }

    pub fn remove(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        self.items.remove(i);
        self.cur = match self.cur {
            _ if self.items.is_empty() => None,
            Some(c) if i < c => Some(c - 1),
            Some(c) => Some(c.min(self.items.len() - 1)),
            None => None,
        };
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return;
        }
        let cur_uid = self.cur.map(|c| self.items[c].uid);
        let e = self.items.remove(from);
        self.items.insert(to, e);
        self.cur = cur_uid.and_then(|u| self.items.iter().position(|e| e.uid == u));
    }

    pub fn jump(&mut self, i: usize) -> Option<&Song> {
        if i < self.items.len() {
            self.cur = Some(i);
        }
        self.current()
    }

    /// Index after the current one for the "next" button (repeat One is ignored, like the app).
    pub fn peek_next(&self) -> Option<usize> {
        let c = self.cur?;
        if c + 1 < self.items.len() {
            Some(c + 1)
        } else if self.repeat == Repeat::All && !self.items.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    /// Song that plays after the current one ends (for the ESP32 "next" line).
    pub fn upcoming(&self) -> Option<&Song> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.peek_next().map(|i| &self.items[i].song)
    }

    pub fn go_next(&mut self) -> Option<&Song> {
        let n = self.peek_next()?;
        self.cur = Some(n);
        self.current()
    }

    /// The current song ended by itself.
    pub fn ended(&mut self) -> Option<&Song> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.go_next()
    }

    pub fn prev(&mut self) -> Option<&Song> {
        let c = self.cur?;
        self.cur = Some(if c > 0 {
            c - 1
        } else if self.repeat == Repeat::All {
            self.items.len() - 1
        } else {
            0
        });
        self.current()
    }

    /// Songs left after the current one.
    pub fn remaining(&self) -> usize {
        self.cur.map_or(0, |c| self.items.len() - c - 1)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.cur = None;
        self.orig.clear();
        self.radio_cont = None;
        self.radio_pl = None;
    }

    /// Drop the songs after the current one (keep history).
    pub fn clear_upcoming(&mut self) {
        if let Some(c) = self.cur {
            self.items.truncate(c + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> Song {
        Song { id: id.into(), title: id.into(), ..Default::default() }
    }
    fn ids(q: &Queue) -> String {
        q.items.iter().map(|e| e.song.id.as_str()).collect::<Vec<_>>().join("")
    }

    #[test]
    fn basic_order() {
        let mut q = Queue::default();
        assert!(q.go_next().is_none() && q.current().is_none());
        q.set(vec![s("a"), s("b"), s("c")], 1);
        assert_eq!(q.current().unwrap().id, "b");
        assert_eq!(q.upcoming().unwrap().id, "c");
        assert_eq!(q.go_next().unwrap().id, "c");
        assert!(q.go_next().is_none());
        assert_eq!(q.current().unwrap().id, "c");
        assert!(q.upcoming().is_none());
        q.repeat = Repeat::All;
        assert_eq!(q.upcoming().unwrap().id, "a");
        assert_eq!(q.go_next().unwrap().id, "a");
        assert_eq!(q.prev().unwrap().id, "c");
        q.repeat = Repeat::One;
        assert_eq!(q.ended().unwrap().id, "c");
        assert_eq!(q.upcoming().unwrap().id, "c");
        q.repeat = Repeat::Off;
        q.jump(0);
        assert_eq!(q.prev().unwrap().id, "a");
        assert_eq!(q.remaining(), 2);
    }

    #[test]
    fn add_remove_move() {
        let mut q = Queue::default();
        q.add_end(vec![s("a")]);
        assert_eq!(q.cur, Some(0));
        q.add_end(vec![s("c")]);
        q.add_next(vec![s("b")]);
        assert_eq!(ids(&q), "abc");
        q.jump(1);
        q.remove(0);
        assert_eq!((ids(&q).as_str(), q.current().unwrap().id.as_str()), ("bc", "b"));
        q.remove(0);
        assert_eq!(q.current().unwrap().id, "c");
        q.add_end(vec![s("d"), s("e")]);
        q.move_item(2, 0);
        assert_eq!(ids(&q), "ecd");
        assert_eq!(q.current().unwrap().id, "c");
        q.clear_upcoming();
        assert_eq!(ids(&q), "ec");
        q.remove(5);
        q.remove(1);
        q.remove(0);
        assert!(q.current().is_none() && q.is_empty());
    }

    #[test]
    fn shuffle_keeps_current_and_restores() {
        let mut q = Queue::default();
        let all: Vec<Song> = "abcdefghijklmnop".chars().map(|c| s(&c.to_string())).collect();
        q.set(all, 3);
        q.set_shuffle(true);
        assert_eq!(&ids(&q)[..4], "abcd");
        assert_eq!(q.current().unwrap().id, "d");
        let mut sorted: Vec<char> = ids(&q).chars().collect();
        sorted.sort();
        assert_eq!(sorted.into_iter().collect::<String>(), "abcdefghijklmnop");
        q.go_next();
        let cur = q.current().unwrap().id.clone();
        q.add_end(vec![s("z")]);
        q.set_shuffle(false);
        assert_eq!(ids(&q), "abcdefghijklmnopz");
        assert_eq!(q.current().unwrap().id, cur);
    }
}
