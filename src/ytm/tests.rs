//! Parser tests on real responses saved by the probe workflow (tests/fixtures, Vietnamese locale).
use super::model::*;
use super::parse;
use std::io::Read;

fn fx(name: &str) -> serde_json::Value {
    let p = format!("{}/tests/fixtures/{name}.json.gz", env!("CARGO_MANIFEST_DIR"));
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(&p).unwrap()).read_to_string(&mut s).unwrap();
    serde_json::from_str(&s).unwrap()
}

fn dump(p: &Page) {
    if let Some(h) = &p.header {
        println!("HEADER {:?} | {} | {} | thumb={} play={:?} author={:?}", h.title, h.subtitle, h.second, !h.thumb.is_empty(), h.play, h.author);
    }
    for s in &p.shelves {
        println!("SHELF {:?} list={} grid={} n={} more={:?}", s.title, s.list, s.grid, s.items.len(), s.more.is_some());
        for i in s.items.iter().take(3) {
            println!("   {:?} {:?} | {} | thumb={} | song={:?}", i.kind, i.title, i.subtitle, !i.thumb.is_empty(),
                i.song.as_ref().map(|x| (x.id.clone(), x.artist_text(), x.album.as_ref().map(|a| a.name.clone()), x.duration_s)));
        }
    }
    println!("CHIPS {:?}", p.chips.iter().map(|c| c.0.clone()).collect::<Vec<_>>());
    println!("CONT {}", p.continuation.is_some());
}

#[test]
#[ignore]
fn dump_all() {
    for f in ["home", "explore", "charts", "new_releases", "moods", "mood_page", "search_all", "search_songs", "search_f1", "album", "artist", "playlist", "related"] {
        println!("===== {f}");
        dump(&parse::page(&fx(f)));
    }
    let w = parse::watch_next(&fx("next_radio"));
    println!("NEXT {} songs, cont={} lyr={:?} rel={:?}", w.songs.len(), w.continuation.is_some(), w.lyrics_id, w.related_id);
    for s in w.songs.iter().take(4) { println!("  {:?}", (s.id.clone(), s.title.clone(), s.artist_text(), s.album.clone(), s.duration_s, s.thumb.len())); }
    println!("LYR {:?}", parse::lyrics(&fx("lyrics")).map(|l| (l.0.len(), l.1)));
    println!("SUG {:?}", parse::suggestions(&fx("suggest")));
}

fn all_songs(p: &Page) -> Vec<Song> {
    p.shelves.iter().flat_map(|s| s.items.iter()).filter_map(|i| i.song.clone()).collect()
}

#[test]
fn home_page() {
    let p = parse::page(&fx("home"));
    assert!(p.shelves.len() >= 2);
    assert!(p.shelves.iter().any(|s| s.list && s.items.iter().all(|i| i.song.as_ref().is_some_and(|x| x.id.len() == 11))));
    assert!(p.chips.len() > 5 && p.continuation.is_some());
    assert!(p.shelves.iter().all(|s| !s.items.is_empty()));
}

#[test]
fn search_songs() {
    let p = parse::page(&fx("search_songs"));
    let s = &all_songs(&p)[0];
    assert_eq!((s.id.as_str(), s.title.as_str(), s.artist_text().as_str()), ("GwGfHjOnwsI", "Paris in the Rain", "Lauv"));
    assert_eq!(s.album.as_ref().unwrap().name, "I met you when I was 18. (the playlist)");
    assert_eq!(s.duration_s, 205);
    assert!(s.thumb.starts_with("https://"));
    let all = parse::page(&fx("search_all"));
    assert_eq!(all.shelves[0].items[0].kind, Kind::Artist);
    assert_eq!(all.shelves[0].items[1].song.as_ref().unwrap().artist_text(), "Sơn Tùng M-TP");
    assert!(all.chips.iter().any(|c| c.0 == "Bài hát" && matches!(c.1, Endpoint::Search { .. })));
}

#[test]
fn album_artist_playlist() {
    let a = parse::page(&fx("album"));
    let h = a.header.as_ref().unwrap();
    assert_eq!(h.title, "SUPERCAR");
    assert_eq!(h.author.as_ref().unwrap().name, "Sơn Tùng M-TP");
    let songs = a.songs();
    assert_eq!(songs.len(), 1);
    assert_eq!((songs[0].duration_s, songs[0].thumb.is_empty()), (155, false));
    let ar = parse::page(&fx("artist"));
    assert_eq!(ar.header.as_ref().unwrap().title, "Sơn Tùng M-TP");
    assert!(ar.header.as_ref().unwrap().play.is_some());
    assert!(ar.shelves.len() >= 5);
    assert_eq!(ar.shelves[0].items.len(), 5);
    assert!(!ar.header.as_ref().unwrap().description.is_empty());
    let pl = parse::page(&fx("playlist"));
    assert_eq!(pl.songs().len(), 28);
    assert!(pl.continuation.is_some());
}

#[test]
fn queue_and_lyrics() {
    let w = parse::watch_next(&fx("next_radio"));
    assert_eq!(w.songs.len(), 50);
    assert!(w.continuation.is_some() && w.lyrics_id.is_some() && w.related_id.is_some());
    assert_eq!(w.songs[0].duration_s, 155);
    assert_eq!(w.songs[1].artist_text(), "Sơn Tùng M-TP, Tyga");
    assert!(w.songs.iter().all(|s| s.id.len() == 11 && !s.title.is_empty()));
    let (t, src) = parse::lyrics(&fx("lyrics")).unwrap();
    assert!(t.len() > 500 && src.contains("Musixmatch"));
    let sg = parse::suggestions(&fx("suggest"));
    println!("suggest items: {:?}", sg.items.iter().map(|i| (&i.title, i.kind)).collect::<Vec<_>>());
    assert_eq!(sg.queries.len(), 6);
    let m = parse::page(&fx("moods"));
    assert_eq!(m.shelves.iter().filter(|s| s.grid).count(), 2);
    assert!(m.shelves[0].items.iter().all(|i| matches!(i.endpoint, Some(Endpoint::Browse { .. }))));
}

#[test]
fn durations() {
    assert_eq!(parse::parse_duration("3:22"), 202);
    assert_eq!(parse::parse_duration("1:02:03"), 3723);
    assert_eq!(parse::parse_duration("Lauv"), 0);
    assert_eq!(parse::client_version(r#"x"INNERTUBE_CLIENT_VERSION":"1.2.3","y"#).as_deref(), Some("1.2.3"));
}
