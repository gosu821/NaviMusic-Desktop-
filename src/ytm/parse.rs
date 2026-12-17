//! Reads YouTube Music (InnerTube WEB_REMIX) JSON into [`Page`], [`WatchNext`] and lyrics.
//! One generic walker handles home, explore, charts, moods, search, album, artist and playlist pages.

use super::model::*;
use serde_json::Value;
use std::sync::LazyLock;

static NULL: Value = Value::Null;

/// `get(v, "a.b.0.c")`: object keys and array indexes, `Null` when missing.
pub fn get<'a>(v: &'a Value, path: &str) -> &'a Value {
    let mut cur = v;
    for p in path.split('.') {
        cur = match p.parse::<usize>() {
            Ok(i) => cur.get(i),
            Err(_) => cur.get(p),
        }
        .unwrap_or(&NULL);
    }
    cur
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// Text of a `{runs:[{text}]}` or `{simpleText}` value.
pub fn text(v: &Value) -> String {
    if let Some(t) = v.get("simpleText").and_then(|x| x.as_str()) {
        return t.to_string();
    }
    match v.get("runs").and_then(|r| r.as_array()) {
        Some(runs) => runs.iter().map(|r| r.get("text").and_then(|t| t.as_str()).unwrap_or("")).collect(),
        None => String::new(),
    }
}

fn runs(v: &Value) -> &[Value] {
    v.get("runs").and_then(|r| r.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

/// Largest thumbnail url found under `v`.
pub fn thumb(v: &Value) -> String {
    fn find(v: &Value, depth: u32) -> Option<&Vec<Value>> {
        if depth > 6 {
            return None;
        }
        match v {
            Value::Object(m) => {
                if let Some(Value::Array(a)) = m.get("thumbnails")
                    && !a.is_empty()
                {
                    return Some(a);
                }
                m.values().find_map(|x| find(x, depth + 1))
            }
            _ => None,
        }
    }
    let url = find(v, 0).and_then(|a| a.last()).map(|t| s(get(t, "url"))).unwrap_or_default();
    if url.starts_with("//") { format!("https:{url}") } else { url }
}

static DUR: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^\d{1,2}(:\d{2}){1,2}$").unwrap());

/// "3:22" -> 202, "1:02:03" -> 3723, anything else -> 0.
pub fn parse_duration(t: &str) -> u32 {
    let t = t.trim();
    if !DUR.is_match(t) {
        return 0;
    }
    t.split(':').fold(0, |a, p| a * 60 + p.parse::<u32>().unwrap_or(0))
}

fn opt(v: &Value) -> Option<String> {
    v.as_str().filter(|x| !x.is_empty()).map(|x| x.to_string())
}

/// Endpoint inside a navigationEndpoint / onTap / command object.
pub fn endpoint(v: &Value) -> Option<Endpoint> {
    if v.is_null() {
        return None;
    }
    let w = get(v, "watchEndpoint");
    if let Some(id) = opt(get(w, "videoId")) {
        return Some(Endpoint::Watch { video_id: id, playlist_id: opt(get(w, "playlistId")), params: opt(get(w, "params")) });
    }
    let wp = get(v, "watchPlaylistEndpoint");
    if let Some(id) = opt(get(wp, "playlistId")) {
        return Some(Endpoint::WatchPlaylist { playlist_id: id, params: opt(get(wp, "params")) });
    }
    let b = get(v, "browseEndpoint");
    if let Some(id) = opt(get(b, "browseId")) {
        return Some(Endpoint::Browse {
            browse_id: id,
            params: opt(get(b, "params")),
            page_type: s(get(b, "browseEndpointContextSupportedConfigs.browseEndpointContextMusicConfig.pageType")),
        });
    }
    let q = get(v, "searchEndpoint");
    if let Some(query) = opt(get(q, "query")) {
        return Some(Endpoint::Search { query, params: opt(get(q, "params")) });
    }
    None
}

fn page_type(e: &Option<Endpoint>) -> &str {
    match e {
        Some(Endpoint::Browse { page_type, .. }) => page_type,
        _ => "",
    }
}

fn kind_of_page(pt: &str) -> Kind {
    match pt {
        "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => Kind::Album,
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" | "MUSIC_PAGE_TYPE_LIBRARY_ARTIST" => Kind::Artist,
        "MUSIC_PAGE_TYPE_PLAYLIST" => Kind::Playlist,
        "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE" => Kind::Podcast,
        "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE" => Kind::Episode,
        _ => Kind::Other,
    }
}

fn kind_of_video(vt: &str) -> Kind {
    match vt {
        "MUSIC_VIDEO_TYPE_UGC" | "MUSIC_VIDEO_TYPE_OMV" => Kind::Video,
        "MUSIC_VIDEO_TYPE_PODCAST_EPISODE" => Kind::Episode,
        _ => Kind::Song,
    }
}

const TYPE_WORDS: &[&str] = &[
    "Bài hát", "Song", "Video", "Đĩa đơn", "Single", "Album", "Nghệ sĩ", "Artist", "Danh sách phát", "Playlist", "EP", "Tập", "Episode",
    "Podcast", "Hồ sơ", "Profile", "Đĩa nhạc",
];

fn is_meta(t: &str) -> bool {
    let l = t.to_lowercase();
    parse_duration(t) > 0
        || l.contains("lượt")
        || l.contains("views")
        || l.contains("plays")
        || l.contains("người nghe")
        || l.contains("listeners")
        || l.contains("người đăng ký")
        || l.contains("subscribers")
        || (t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()))
}

/// Song details from a run list "Artist & Artist • Album • 3:22" (artists linked or plain text).
fn byline(rs: &[Value], song: &mut Song) {
    let mut artists = vec![];
    for r in rs {
        let t = s(get(r, "text"));
        let e = endpoint(get(r, "navigationEndpoint"));
        match kind_of_page(page_type(&e)) {
            Kind::Artist => {
                let id = match &e {
                    Some(Endpoint::Browse { browse_id, .. }) => Some(browse_id.clone()),
                    _ => None,
                };
                artists.push(Link { name: t, id });
            }
            Kind::Album => {
                let id = match &e {
                    Some(Endpoint::Browse { browse_id, .. }) => Some(browse_id.clone()),
                    _ => None,
                };
                song.album = Some(Link { name: t, id });
            }
            _ => {
                let d = parse_duration(&t);
                if d > 0 {
                    song.duration_s = d;
                }
            }
        }
    }
    if artists.is_empty() {
        // plain text: segments split by " • ", first one that is not a type word or a count
        let all: String = rs.iter().map(|r| s(get(r, "text"))).collect();
        for seg in all.split(" • ") {
            let seg = seg.trim();
            if seg.is_empty() || TYPE_WORDS.contains(&seg) || is_meta(seg) {
                continue;
            }
            if song.album.as_ref().is_some_and(|a| a.name == seg) {
                continue;
            }
            artists.push(Link { name: seg.to_string(), id: None });
            break;
        }
    }
    if song.artists.is_empty() {
        song.artists = artists;
    }
}

fn watch_of(e: &Option<Endpoint>) -> Option<String> {
    match e {
        Some(Endpoint::Watch { video_id, .. }) => Some(video_id.clone()),
        _ => None,
    }
}

fn video_type(v: &Value) -> String {
    fn find(v: &Value, depth: u32) -> Option<String> {
        if depth > 8 {
            return None;
        }
        match v {
            Value::Object(m) => {
                if let Some(Value::String(t)) = m.get("musicVideoType") {
                    return Some(t.clone());
                }
                m.values().find_map(|x| find(x, depth + 1))
            }
            Value::Array(a) => a.iter().find_map(|x| find(x, depth + 1)),
            _ => None,
        }
    }
    find(v, 0).unwrap_or_default()
}

/// musicResponsiveListItemRenderer: a row (song, or album / artist / playlist in search and charts).
pub fn responsive(r: &Value) -> Option<Item> {
    let cols: Vec<&Value> = get(r, "flexColumns")
        .as_array()
        .map(|a| a.iter().map(|c| get(c, "musicResponsiveListItemFlexColumnRenderer.text")).collect())
        .unwrap_or_default();
    let c0 = cols.first().copied().unwrap_or(&NULL);
    let title = text(c0);
    if title.is_empty() {
        return None;
    }
    let first = runs(c0).first().unwrap_or(&NULL);
    let mut id = s(get(r, "playlistItemData.videoId"));
    let title_ep = endpoint(get(first, "navigationEndpoint"));
    if id.is_empty() {
        id = watch_of(&title_ep).unwrap_or_default();
    }
    if id.is_empty() {
        id = watch_of(&endpoint(get(r, "overlay.musicItemThumbnailOverlayRenderer.content.musicPlayButtonRenderer.playNavigationEndpoint")))
            .unwrap_or_default();
    }
    let sub_parts: Vec<String> = cols.iter().skip(1).map(|c| text(c)).filter(|t| !t.is_empty()).collect();
    let mut subtitle = sub_parts.join(" • ");
    let fixed = get(r, "fixedColumns.0.musicResponsiveListItemFixedColumnRenderer.text");
    let th = thumb(get(r, "thumbnail"));
    let nav = endpoint(get(r, "navigationEndpoint"));
    if !id.is_empty() {
        let vt = video_type(r);
        let mut song = Song { id: id.clone(), title: title.clone(), thumb: th.clone(), video_type: vt.clone(), ..Default::default() };
        for c in cols.iter().skip(1) {
            byline(runs(c), &mut song);
        }
        let d = parse_duration(&text(fixed));
        if d > 0 {
            song.duration_s = d;
            if subtitle.is_empty() {
                subtitle = text(fixed);
            }
        }
        let mut kind = kind_of_video(&vt);
        let sub0 = sub_parts.first().map(|x| x.split(" • ").next().unwrap_or("").trim().to_string()).unwrap_or_default();
        if sub0 == "Bài hát" || sub0 == "Song" {
            kind = Kind::Song;
        } else if sub0 == "Tập" || sub0 == "Episode" {
            kind = Kind::Episode;
        }
        let ep = Endpoint::Watch {
            video_id: id,
            playlist_id: match &title_ep {
                Some(Endpoint::Watch { playlist_id, .. }) => playlist_id.clone(),
                _ => None,
            },
            params: None,
        };
        return Some(Item { kind, title, subtitle, thumb: th, endpoint: Some(ep), song: Some(song), color: 0 });
    }
    let ep = nav.or(title_ep);
    let kind = kind_of_page(page_type(&ep));
    Some(Item { kind, title, subtitle, thumb: th, endpoint: ep, song: None, color: 0 })
}

/// musicTwoRowItemRenderer: a card (album, playlist, artist, video).
pub fn two_row(r: &Value) -> Option<Item> {
    let title = text(get(r, "title"));
    if title.is_empty() {
        return None;
    }
    let ep = endpoint(get(r, "navigationEndpoint")).or_else(|| endpoint(get(r, "title.runs.0.navigationEndpoint")));
    let subtitle = text(get(r, "subtitle"));
    let th = thumb(get(r, "thumbnailRenderer"));
    if let Some(Endpoint::Watch { video_id, .. }) = &ep {
        let vt = video_type(r);
        let mut song = Song { id: video_id.clone(), title: title.clone(), thumb: th.clone(), video_type: vt.clone(), ..Default::default() };
        byline(runs(get(r, "subtitle")), &mut song);
        return Some(Item { kind: kind_of_video(&vt), title, subtitle, thumb: th, endpoint: ep, song: Some(song), color: 0 });
    }
    let kind = kind_of_page(page_type(&ep));
    Some(Item { kind, title, subtitle, thumb: th, endpoint: ep, song: None, color: 0 })
}

/// musicMultiRowListItemRenderer: podcast episode.
fn multi_row(r: &Value) -> Option<Item> {
    let title = text(get(r, "title"));
    let ep = endpoint(get(r, "onTap")).or_else(|| endpoint(get(r, "title.runs.0.navigationEndpoint")));
    let th = thumb(get(r, "thumbnail"));
    let id = watch_of(&ep)?;
    let song = Song { id, title: title.clone(), thumb: th.clone(), video_type: "MUSIC_VIDEO_TYPE_PODCAST_EPISODE".into(), ..Default::default() };
    Some(Item { kind: Kind::Episode, title, subtitle: text(get(r, "subtitle")), thumb: th, endpoint: ep, song: Some(song), color: 0 })
}

/// musicNavigationButtonRenderer: mood / genre button.
fn nav_button(r: &Value) -> Option<Item> {
    let title = text(get(r, "buttonText"));
    let ep = endpoint(get(r, "clickCommand"));
    let color = get(r, "solid.leftStripeColor").as_u64().unwrap_or(0) as u32;
    (!title.is_empty()).then(|| Item { kind: Kind::Mood, title, subtitle: String::new(), thumb: String::new(), endpoint: ep, song: None, color })
}

/// playlistPanelVideoRenderer: an up next row.
pub fn panel_song(r: &Value) -> Option<Song> {
    let r = if r.get("playlistPanelVideoWrapperRenderer").is_some() {
        get(r, "playlistPanelVideoWrapperRenderer.primaryRenderer")
    } else {
        r
    };
    let p = get(r, "playlistPanelVideoRenderer");
    let id = s(get(p, "videoId"));
    let id = if id.is_empty() { watch_of(&endpoint(get(p, "navigationEndpoint"))).unwrap_or_default() } else { id };
    if id.is_empty() {
        return None;
    }
    let mut song = Song { id, title: text(get(p, "title")), thumb: thumb(get(p, "thumbnail")), video_type: video_type(get(p, "navigationEndpoint")), ..Default::default() };
    // longBylineText: "Artist • Album • 2024", plain artists before the first " • "
    let rs = runs(get(p, "longBylineText"));
    byline(rs, &mut song);
    let d = parse_duration(&text(get(p, "lengthText")));
    if d > 0 {
        song.duration_s = d;
    }
    Some(song)
}

fn item(v: &Value) -> Option<Item> {
    let (k, r) = v.as_object()?.iter().next()?;
    match k.as_str() {
        "musicResponsiveListItemRenderer" => responsive(r),
        "musicTwoRowItemRenderer" => two_row(r),
        "musicMultiRowListItemRenderer" => multi_row(r),
        "musicNavigationButtonRenderer" => nav_button(r),
        "playlistPanelVideoRenderer" | "playlistPanelVideoWrapperRenderer" => panel_song(v).map(|song| Item {
            kind: Kind::Song,
            title: song.title.clone(),
            subtitle: song.artist_text(),
            thumb: song.thumb.clone(),
            endpoint: Some(Endpoint::Watch { video_id: song.id.clone(), playlist_id: None, params: None }),
            song: Some(song),
            color: 0,
        }),
        _ => None,
    }
}

fn items(arr: &Value) -> Vec<Item> {
    arr.as_array().map(|a| a.iter().filter_map(item).collect()).unwrap_or_default()
}

fn continuation(r: &Value) -> Option<String> {
    let c = get(r, "continuations.0");
    opt(get(c, "nextContinuationData.continuation"))
        .or_else(|| opt(get(c, "nextRadioContinuationData.continuation")))
        .or_else(|| {
            // newer style: last item is a continuationItemRenderer
            r.get("contents")
                .and_then(|a| a.as_array())
                .and_then(|a| a.last())
                .and_then(|l| opt(get(l, "continuationItemRenderer.continuationEndpoint.continuationCommand.token")))
        })
}

fn carousel(r: &Value) -> Shelf {
    let h = get(r, "header.musicCarouselShelfBasicHeaderRenderer");
    let its = items(get(r, "contents"));
    let list = its.iter().any(|i| i.song.is_some()) && get(r, "contents.0.musicResponsiveListItemRenderer").is_object();
    let grid = its.iter().all(|i| i.kind == Kind::Mood) && !its.is_empty();
    Shelf {
        title: text(get(h, "title")),
        strapline: text(get(h, "strapline")),
        more: endpoint(get(h, "moreContentButton.buttonRenderer.navigationEndpoint")).filter(|e| !e.is_play()),
        play_all: endpoint(get(h, "moreContentButton.buttonRenderer.navigationEndpoint")).filter(|e| e.is_play()),
        items: its,
        list,
        grid,
        continuation: None,
    }
}

fn list_shelf(r: &Value) -> Shelf {
    let its = items(get(r, "contents"));
    Shelf {
        title: text(get(r, "title")),
        strapline: String::new(),
        more: endpoint(get(r, "bottomEndpoint")).or_else(|| endpoint(get(r, "title.runs.0.navigationEndpoint"))),
        play_all: None,
        list: !its.iter().all(|i| i.kind == Kind::Mood),
        grid: false,
        continuation: continuation(r),
        items: its,
    }
}

fn grid(r: &Value) -> Shelf {
    let its = items(get(r, "items"));
    let moods = !its.is_empty() && its.iter().all(|i| i.kind == Kind::Mood);
    Shelf {
        title: text(get(r, "header.gridHeaderRenderer.title")),
        list: false,
        grid: moods,
        continuation: continuation(r),
        items: its,
        ..Default::default()
    }
}

fn card_shelf(r: &Value) -> Shelf {
    let ep = endpoint(get(r, "title.runs.0.navigationEndpoint")).or_else(|| endpoint(get(r, "onTap")));
    let title = text(get(r, "title"));
    let th = thumb(get(r, "thumbnail"));
    let sub = text(get(r, "subtitle"));
    let top = match &ep {
        Some(Endpoint::Watch { video_id, .. }) => {
            let mut song = Song { id: video_id.clone(), title: title.clone(), thumb: th.clone(), video_type: video_type(r), ..Default::default() };
            byline(runs(get(r, "subtitle")), &mut song);
            Item { kind: kind_of_video(&song.video_type), title, subtitle: sub, thumb: th, endpoint: ep.clone(), song: Some(song), color: 0 }
        }
        _ => Item { kind: kind_of_page(page_type(&ep)), title, subtitle: sub, thumb: th, endpoint: ep.clone(), song: None, color: 0 },
    };
    let artist = (top.kind == Kind::Artist).then(|| {
        let id = match &top.endpoint {
            Some(Endpoint::Browse { browse_id, .. }) => Some(browse_id.clone()),
            _ => None,
        };
        Link { name: top.title.clone(), id }
    });
    let mut its = vec![top];
    for mut it in items(get(r, "contents")) {
        if let (Some(a), Some(song)) = (&artist, it.song.as_mut())
            && song.artists.is_empty()
        {
            song.artists.push(a.clone());
        }
        its.push(it);
    }
    let head = text(get(r, "header.musicCardShelfHeaderBasicRenderer.title"));
    Shelf { title: if head.is_empty() { "Kết quả hàng đầu".into() } else { head }, list: true, items: its, ..Default::default() }
}

fn header(k: &str, r: &Value) -> Header {
    let mut h = Header {
        title: text(get(r, "title")),
        subtitle: text(get(r, "subtitle")),
        second: text(get(r, "secondSubtitle")),
        thumb: thumb(get(r, "thumbnail")),
        ..Default::default()
    };
    if h.thumb.is_empty() {
        h.thumb = thumb(get(r, "foregroundThumbnail"));
    }
    let d = get(r, "description");
    h.description = if d.get("musicDescriptionShelfRenderer").is_some() { text(get(d, "musicDescriptionShelfRenderer.description")) } else { text(d) };
    if let Some(a) = runs(get(r, "straplineTextOne")).first() {
        let e = endpoint(get(a, "navigationEndpoint"));
        h.author = Some(Link {
            name: s(get(a, "text")),
            id: match e {
                Some(Endpoint::Browse { browse_id, .. }) => Some(browse_id),
                _ => None,
            },
        });
    }
    if k == "musicImmersiveHeaderRenderer" || k == "musicVisualHeaderRenderer" {
        let subs = text(get(r, "subscriptionButton.subscribeButtonRenderer.longSubscriberCountText"));
        if h.subtitle.is_empty() {
            h.subtitle = subs;
        }
        h.play = endpoint(get(r, "playButton.buttonRenderer.navigationEndpoint"));
        h.radio = endpoint(get(r, "startRadioButton.buttonRenderer.navigationEndpoint"));
    }
    // play button of album / playlist headers
    fn find_play(v: &Value, depth: u32) -> Option<Endpoint> {
        if depth > 10 {
            return None;
        }
        match v {
            Value::Object(m) => {
                if let Some(p) = m.get("playNavigationEndpoint")
                    && let Some(e) = endpoint(p)
                {
                    return Some(e);
                }
                m.values().find_map(|x| find_play(x, depth + 1))
            }
            Value::Array(a) => a.iter().find_map(|x| find_play(x, depth + 1)),
            _ => None,
        }
    }
    if h.play.is_none() {
        h.play = find_play(get(r, "buttons"), 0);
    }
    h
}

const SKIP: &[&str] = &["responseContext", "frameworkUpdates", "trackingParams", "menu", "microformat", "background", "onResponseReceivedActions_"];
const HEADERS: &[&str] = &[
    "musicResponsiveHeaderRenderer",
    "musicImmersiveHeaderRenderer",
    "musicVisualHeaderRenderer",
    "musicDetailHeaderRenderer",
    "musicEditablePlaylistDetailHeaderRenderer",
];

fn push_list(page: &mut Page, its: Vec<Item>) {
    if its.is_empty() {
        return;
    }
    if let Some(last) = page.shelves.last_mut()
        && last.list
        && last.title.is_empty()
        && last.more.is_none()
    {
        last.items.extend(its);
        return;
    }
    page.shelves.push(Shelf { list: true, items: its, ..Default::default() });
}

fn walk(v: &Value, page: &mut Page, depth: u32) {
    if depth > 30 {
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|x| walk(x, page, depth + 1)),
        Value::Object(m) => {
            for (k, r) in m {
                let k = k.as_str();
                if SKIP.contains(&k) {
                    continue;
                }
                match k {
                    "musicCarouselShelfRenderer" => {
                        let sh = carousel(r);
                        if !sh.items.is_empty() {
                            page.shelves.push(sh);
                        }
                    }
                    "musicShelfRenderer" | "musicPlaylistShelfRenderer" => {
                        let sh = list_shelf(r);
                        if !sh.items.is_empty() {
                            page.shelves.push(sh);
                        }
                    }
                    "gridRenderer" => {
                        let sh = grid(r);
                        if !sh.items.is_empty() {
                            page.shelves.push(sh);
                        }
                    }
                    "musicCardShelfRenderer" => page.shelves.push(card_shelf(r)),
                    "itemSectionRenderer" => {
                        let its = items(get(r, "contents"));
                        if its.is_empty() {
                            walk(get(r, "contents"), page, depth + 1);
                        } else {
                            push_list(page, its);
                        }
                    }
                    "musicDescriptionShelfRenderer" => {
                        let d = text(get(r, "description"));
                        if let Some(h) = page.header.as_mut()
                            && h.description.is_empty()
                        {
                            h.description = d;
                        }
                    }
                    "chipCloudRenderer" => {
                        if page.chips.is_empty() {
                            for c in get(r, "chips").as_array().into_iter().flatten() {
                                let c = get(c, "chipCloudChipRenderer");
                                if let Some(e) = endpoint(get(c, "navigationEndpoint")) {
                                    page.chips.push((text(get(c, "text")), e));
                                }
                            }
                        }
                    }
                    "sectionListRenderer" | "sectionListContinuation" => {
                        walk(get(r, "contents"), page, depth + 1);
                        walk(get(r, "header"), page, depth + 1);
                        if page.continuation.is_none() {
                            page.continuation = continuation(r);
                        }
                    }
                    "musicPlaylistShelfContinuation" | "musicShelfContinuation" | "gridContinuation" => {
                        let mut its = items(get(r, "contents"));
                        if its.is_empty() {
                            its = items(get(r, "items"));
                        }
                        page.continuation = continuation(r);
                        page.shelves.push(Shelf { list: true, items: its, ..Default::default() });
                    }
                    "appendContinuationItemsAction" => {
                        let its = items(get(r, "continuationItems"));
                        page.continuation = get(r, "continuationItems")
                            .as_array()
                            .and_then(|a| a.last())
                            .and_then(|l| opt(get(l, "continuationItemRenderer.continuationEndpoint.continuationCommand.token")));
                        page.shelves.push(Shelf { list: true, items: its, ..Default::default() });
                    }
                    k if HEADERS.contains(&k) => {
                        if page.header.is_none() {
                            page.header = Some(header(k, r));
                        }
                    }
                    _ => walk(r, page, depth + 1),
                }
            }
        }
        _ => {}
    }
}

/// Any browse or search response.
pub fn page(v: &Value) -> Page {
    let mut p = Page::default();
    // header first (artist pages keep it at the top level, after contents)
    if let Some(h) = v.get("header") {
        walk(h, &mut p, 0);
    }
    for k in ["contents", "continuationContents", "onResponseReceivedActions"] {
        if let Some(c) = v.get(k) {
            walk(c, &mut p, 0);
        }
    }
    // album rows have no thumbnail or artist: take them from the header
    if let Some(h) = &p.header {
        for sh in &mut p.shelves {
            for it in &mut sh.items {
                if let Some(song) = it.song.as_mut() {
                    if song.thumb.is_empty() {
                        song.thumb = h.thumb.clone();
                        it.thumb = h.thumb.clone();
                    }
                    if song.artists.is_empty()
                        && let Some(a) = &h.author
                    {
                        song.artists.push(a.clone());
                        if it.subtitle.is_empty() {
                            it.subtitle = a.name.clone();
                        }
                    }
                }
            }
        }
    }
    p
}

/// `next` response: the queue for a song or playlist.
pub fn watch_next(v: &Value) -> WatchNext {
    let mut w = WatchNext::default();
    let tabs = get(v, "contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs");
    let panel = get(tabs, "0.tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer");
    let cont = get(v, "continuationContents.playlistPanelContinuation");
    let p = if panel.is_object() { panel } else { cont };
    w.songs = get(p, "contents").as_array().map(|a| a.iter().filter_map(panel_song).collect()).unwrap_or_default();
    w.playlist_id = opt(get(p, "playlistId"));
    w.continuation = continuation(p);
    for t in tabs.as_array().into_iter().flatten() {
        if let Some(Endpoint::Browse { browse_id, .. }) = endpoint(get(t, "tabRenderer.endpoint")) {
            if browse_id.starts_with("MPLY") {
                w.lyrics_id = Some(browse_id);
            } else if browse_id.starts_with("MPTR") {
                w.related_id = Some(browse_id);
            }
        }
    }
    w
}

/// Lyrics page: (text, source line).
pub fn lyrics(v: &Value) -> Option<(String, String)> {
    fn find(v: &Value, depth: u32) -> Option<&Value> {
        if depth > 12 {
            return None;
        }
        match v {
            Value::Object(m) => m.get("musicDescriptionShelfRenderer").or_else(|| m.values().find_map(|x| find(x, depth + 1))),
            Value::Array(a) => a.iter().find_map(|x| find(x, depth + 1)),
            _ => None,
        }
    }
    let r = find(get(v, "contents"), 0)?;
    let t = text(get(r, "description"));
    (!t.trim().is_empty()).then(|| (t, text(get(r, "footer"))))
}

/// get_search_suggestions response: suggested queries and quick results (songs, artists, albums).
pub fn suggestions(v: &Value) -> Suggest {
    let mut o = Suggest::default();
    for sec in get(v, "contents").as_array().into_iter().flatten() {
        for c in get(sec, "searchSuggestionsSectionRenderer.contents").as_array().into_iter().flatten() {
            let t = text(get(c, "searchSuggestionRenderer.suggestion"));
            if !t.is_empty() {
                o.queries.push(t);
            } else if let Some(it) = get(c, "musicResponsiveListItemRenderer").as_object().and_then(|_| responsive(get(c, "musicResponsiveListItemRenderer"))) {
                o.items.push(it);
            }
        }
    }
    o
}

/// account/account_menu: (name, @handle, picture).
pub fn account(v: &Value) -> Option<(String, String, String)> {
    let h = get(v, "actions.0.openPopupAction.popup.multiPageMenuRenderer.header.activeAccountHeaderRenderer");
    let name = text(get(h, "accountName"));
    (!name.is_empty()).then(|| (name, text(get(h, "channelHandle")), thumb(get(h, "accountPhoto"))))
}

/// likeStatus of the playing song in a `next` response.
pub fn like_status(v: &Value) -> Option<bool> {
    fn find(v: &Value, d: u32) -> Option<bool> {
        if d > 14 {
            return None;
        }
        match v {
            Value::Object(m) => {
                if let Some(st) = m.get("likeButtonRenderer").and_then(|l| l.get("likeStatus")).and_then(|x| x.as_str()) {
                    return Some(st == "LIKE");
                }
                m.values().find_map(|x| find(x, d + 1))
            }
            Value::Array(a) => a.iter().find_map(|x| find(x, d + 1)),
            _ => None,
        }
    }
    find(v, 0)
}

/// Client version from the music.youtube.com page.
pub fn client_version(html: &str) -> Option<String> {
    let i = html.find("\"INNERTUBE_CLIENT_VERSION\":\"")? + 28;
    let j = html[i..].find('"')? + i;
    Some(html[i..j].to_string())
}
