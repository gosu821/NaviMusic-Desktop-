//! Data shown in the music tab, independent of how YouTube Music encodes it.

use serde::{Deserialize, Serialize};

/// Where a click leads: play something or open a page.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Endpoint {
    Watch { video_id: String, playlist_id: Option<String>, params: Option<String> },
    WatchPlaylist { playlist_id: String, params: Option<String> },
    Browse { browse_id: String, params: Option<String>, page_type: String },
    Search { query: String, params: Option<String> },
}

impl Endpoint {
    pub fn browse(id: &str) -> Self {
        Endpoint::Browse { browse_id: id.into(), params: None, page_type: String::new() }
    }
    pub fn is_play(&self) -> bool {
        matches!(self, Endpoint::Watch { .. } | Endpoint::WatchPlaylist { .. })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artists: Vec<Link>,
    pub album: Option<Link>,
    pub duration_s: u32,
    pub thumb: String,
    /// MUSIC_VIDEO_TYPE_ATV (audio track), _OMV (official video), _UGC (user video)...
    pub video_type: String,
    /// Song came from autoplay (radio), not picked by the user.
    #[serde(default)]
    pub auto: bool,
}

impl Song {
    pub fn artist_text(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
    pub fn key(&self) -> String {
        format!("{}|{}", self.title, self.artist_text())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Song,
    Video,
    Album,
    Artist,
    Playlist,
    Mood,
    Episode,
    Podcast,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
    pub endpoint: Option<Endpoint>,
    pub song: Option<Song>,
    /// Stripe colour of a mood / genre button (0xAARRGGBB).
    pub color: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub title: String,
    pub strapline: String,
    pub items: Vec<Item>,
    /// "See all" page.
    pub more: Option<Endpoint>,
    /// "Play all" for the shelf.
    pub play_all: Option<Endpoint>,
    /// true = song rows, false = cards in a row.
    pub list: bool,
    /// true = buttons (moods and genres).
    pub grid: bool,
    /// Continuation token for more items of this shelf (playlists).
    pub continuation: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub title: String,
    pub subtitle: String,
    pub second: String,
    pub description: String,
    pub thumb: String,
    pub author: Option<Link>,
    pub play: Option<Endpoint>,
    pub shuffle: Option<Endpoint>,
    pub radio: Option<Endpoint>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub header: Option<Header>,
    pub shelves: Vec<Shelf>,
    /// Filter chips (search: Songs, Videos, Albums... ; home: moods).
    pub chips: Vec<(String, Endpoint)>,
    pub continuation: Option<String>,
}

impl Page {
    /// All songs of the page in order (for "play all" on album and playlist pages).
    pub fn songs(&self) -> Vec<Song> {
        self.shelves.iter().filter(|s| s.list).flat_map(|s| s.items.iter().filter_map(|i| i.song.clone())).collect()
    }
}

/// Up next list returned for a song (radio or playlist), plus the lyrics and related page ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WatchNext {
    pub songs: Vec<Song>,
    pub playlist_id: Option<String>,
    pub continuation: Option<String>,
    pub lyrics_id: Option<String>,
    pub related_id: Option<String>,
}

/// Search box suggestions: queries to search and quick results to open or play.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Suggest {
    pub queries: Vec<String>,
    pub items: Vec<Item>,
}
