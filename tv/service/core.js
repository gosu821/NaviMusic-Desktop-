// NaviMusic TV: YouTube Music without an account, on the TV's own Node.js.
// A port of the parts of ytm-rs (GPL-3.0) that fetch and read YouTube Music: src/ytmapi.rs,
// src/ytm.rs, src/innertube.rs, src/lyrics.rs. When YouTube changes, update them together.
// Plain ES5: 2018 TVs run Node.js 4.
'use strict';

var http = require('http');
var https = require('https');
var urls = require('url');
var zlib = require('zlib');

var MUSIC = 'https://music.youtube.com';
var UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36';
var ABOUT = 'NaviMusicTV (https://github.com/gosu821/NaviMusic-Desktop-)';
var FALLBACK_VERSION = '1.20260707.12.00';
var CONSENT = 'SOCS=CAISAiAD';
var CHUNK = 512 * 1024;

// src/innertube.rs: clients whose stream URLs need neither a signature nor a PO token.
var VISIONOS = {
    name: 'VISIONOS', id: '101', version: '1.02', model: 'RealityDevice17,1', os: 'visionOS', osVersion: '26.5.23O471',
    ua: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15'
};
var IOS_PRODUCER = {
    name: 'IOS_PRODUCER', id: '92', version: '0.147.945', model: 'iPhone16,2', os: 'iPhone', osVersion: '18.3.2.22D82',
    ua: 'com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)'
};

// Where YouTube is reached; the tests put a fake one here.
var hosts = { music: MUSIC, youtube: 'https://www.youtube.com', unison: 'https://unison.betterlyrics.org', lrclib: 'https://lrclib.net' };

// ------------------------------------------------------------------ HTTP

function Failure(message, status) {
    this.name = 'Failure';
    this.message = message;
    this.status = status || 0;
}
Failure.prototype = Object.create(Error.prototype);

// One request. done(err, {status, headers, body: Buffer}). Follows redirects of GETs.
function request(opts, done) {
    var over = false;
    var hops = 0;
    var timer = null;
    var current = null;
    function finish(err, res) {
        if (over) return;
        over = true;
        clearTimeout(timer);
        if (err && current) current.abort();
        done(err, res);
    }
    timer = setTimeout(function () { finish(new Failure('Quá thời gian chờ ' + urls.parse(opts.url).hostname)); }, opts.timeout || 15000);
    function go(url) {
        var u = urls.parse(url);
        var headers = {};
        var k;
        for (k in opts.headers) headers[k] = opts.headers[k];
        if (!headers['User-Agent']) headers['User-Agent'] = UA;
        if (!headers.Range) headers['Accept-Encoding'] = 'gzip';
        var body = opts.body === undefined ? null : new Buffer(JSON.stringify(opts.body), 'utf8');
        if (body) {
            headers['Content-Type'] = 'application/json';
            headers['Content-Length'] = body.length;
        }
        current = (u.protocol === 'http:' ? http : https).request({
            hostname: u.hostname, port: u.port, path: u.path, method: body ? 'POST' : 'GET', headers: headers
        }, function (res) {
            if (!body && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location && hops < 6) {
                hops++;
                res.resume();
                return go(urls.resolve(url, res.headers.location));
            }
            var parts = [];
            res.on('data', function (d) { parts.push(d); });
            res.on('error', finish);
            res.on('aborted', function () { finish(new Failure('Mất kết nối ' + u.hostname)); });
            res.on('end', function () {
                var buf = Buffer.concat(parts);
                var out = { status: res.statusCode, headers: res.headers, body: buf };
                if (res.headers['content-encoding'] !== 'gzip') return finish(null, out);
                zlib.gunzip(buf, function (err, plain) {
                    out.body = plain;
                    finish(err, out);
                });
            });
        });
        current.on('error', function (e) { finish(new Failure(u.hostname + ': ' + e.message)); });
        if (body) current.write(body);
        current.end();
    }
    go(opts.url);
}

function getJson(opts, done) {
    request(opts, function (err, res) {
        if (err) return done(err);
        var v = null;
        try { v = JSON.parse(res.body.toString('utf8')); } catch (e) { /* not JSON */ }
        if (res.status < 200 || res.status > 299) {
            var said = v && v.error && v.error.message ? ': ' + v.error.message : '';
            return done(new Failure('HTTP ' + res.status + said, res.status));
        }
        if (!v) return done(new Failure('Trả lời không đọc được'));
        done(null, v);
    });
}

// ------------------------------------------------------------------ YouTube Music's API

var web = null; // {version, visitor, at}
var waiting = null;

function between(s, a, b) {
    var i = s.indexOf(a);
    if (i < 0) return '';
    var j = s.indexOf(b, i + a.length);
    return j < 0 ? '' : s.slice(i + a.length, j);
}

// The site's client version and an anonymous visitor ID, read from its page once a day.
function session(done) {
    if (web && Date.now() - web.at < 24 * 3600 * 1000) return done(web);
    if (waiting) return waiting.push(done);
    waiting = [done];
    request({ url: hosts.music + '/', headers: { Cookie: CONSENT, 'Accept-Language': 'en' }, timeout: 12000 }, function (err, res) {
        var html = err ? '' : res.body.toString('utf8');
        var visitor = between(html, '"VISITOR_DATA":"', '"');
        try { visitor = JSON.parse('"' + visitor + '"'); } catch (e) { visitor = ''; }
        web = {
            version: between(html, '"INNERTUBE_CLIENT_VERSION":"', '"') || FALLBACK_VERSION,
            visitor: visitor,
            // Without the page, try it again in a minute.
            at: visitor ? Date.now() : Date.now() - 24 * 3600 * 1000 + 60000
        };
        var all = waiting;
        waiting = null;
        all.forEach(function (f) { f(web); });
    });
}

var locale = { hl: 'vi', gl: 'VN' };

function call(endpoint, body, done) {
    session(function (s) {
        var payload = {};
        var k;
        for (k in body) payload[k] = body[k];
        payload.context = {
            client: {
                clientName: 'WEB_REMIX', clientVersion: s.version, platform: 'DESKTOP', originalUrl: MUSIC,
                visitorData: s.visitor, hl: locale.hl, gl: locale.gl
            },
            request: { useSsl: true },
            user: { lockedSafetyMode: false }
        };
        var headers = {
            Origin: MUSIC, 'X-Origin': MUSIC, Referer: MUSIC, Cookie: CONSENT,
            'X-YouTube-Client-Name': '67', 'X-YouTube-Client-Version': s.version
        };
        if (s.visitor) headers['X-Goog-Visitor-Id'] = s.visitor;
        getJson({ url: hosts.music + '/youtubei/v1/' + endpoint + '?prettyPrint=false', headers: headers, body: payload }, function (err, v) {
            if (!err && !s.visitor) s.visitor = dig(v, 'responseContext.visitorData') || '';
            done(err, v);
        });
    });
}

// ------------------------------------------------------------------ reading answers

// dig(v, 'a.b.0.c'): undefined when anything on the way is missing.
function dig(v, path) {
    var keys = path.split('.');
    for (var i = 0; i < keys.length; i++) {
        if (v === null || v === undefined) return undefined;
        v = v[keys[i]];
    }
    return v === null ? undefined : v;
}

function arr(v) { return Array.isArray(v) ? v : []; }
function some(list, f) { // the first truthy f(item)
    for (var i = 0; i < list.length; i++) {
        var r = f(list[i], i);
        if (r) return r;
    }
    return null;
}
function runs(v) { return arr(v && v.runs); }
function text(v) {
    if (!v) return '';
    if (typeof v.simpleText === 'string') return v.simpleText;
    return runs(v).map(function (r) { return r.text || ''; }).join('');
}

function thumb(list) { // the largest one's address; the UI asks for the size it draws
    var best = null;
    arr(list).forEach(function (t) { if (t && t.url && (!best || (t.width || 0) >= (best.width || 0))) best = t; });
    return best ? best.url.replace(/^\/\//, 'https://') : '';
}
function musicThumb(r) { return thumb(dig(r, 'musicThumbnailRenderer.thumbnail.thumbnails')); }

function pageType(nav) {
    return dig(nav, 'browseEndpoint.browseEndpointContextSupportedConfigs.browseEndpointContextMusicConfig.pageType') || '';
}

function target(nav) { // {kind, id}
    var video = dig(nav, 'watchEndpoint.videoId');
    if (video) return { kind: 'song', id: video };
    var list = dig(nav, 'watchPlaylistEndpoint.playlistId');
    if (list) return { kind: 'playlist', id: list };
    var id = dig(nav, 'browseEndpoint.browseId');
    if (!id) return null;
    switch (pageType(nav)) {
        case 'MUSIC_PAGE_TYPE_ALBUM':
        case 'MUSIC_PAGE_TYPE_AUDIOBOOK': return { kind: 'album', id: id };
        case 'MUSIC_PAGE_TYPE_ARTIST':
        case 'MUSIC_PAGE_TYPE_USER_CHANNEL': return { kind: 'artist', id: id };
        case 'MUSIC_PAGE_TYPE_PLAYLIST': return { kind: 'playlist', id: id.replace(/^VL/, '') };
    }
    return null;
}

function seconds(s) {
    if (!/^\d+(:\d\d){1,2}$/.test(s || '')) return 0;
    return s.split(':').reduce(function (all, n) { return all * 60 + Number(n); }, 0);
}

// The artists in a line of runs: the linked ones, else the first part that's no kind,
// length or count ("Bài hát • Tên • 3:45").
function credits(line, skipKind) {
    var out = { artists: [], album: null, dur: 0 };
    runs(line).forEach(function (r) {
        var t = target(r.navigationEndpoint);
        if (t && t.kind === 'artist') out.artists.push({ name: r.text, id: t.id });
        else if (t && t.kind === 'album') out.album = { name: r.text, id: t.id };
        else if (seconds((r.text || '').trim())) out.dur = seconds(r.text.trim());
    });
    if (!out.artists.length) {
        var parts = text(line).split(' • ').filter(function (p) { return p && !seconds(p.trim()); });
        if (skipKind && parts.length > 1) parts.shift();
        if (parts[0]) out.artists.push({ name: parts[0], id: null });
    }
    return out;
}

function song(id, title, art, c, video) {
    return {
        kind: 'song', id: id, title: title, art: art, artists: c.artists,
        sub: c.artists.map(function (a) { return a.name; }).join(', '),
        album: c.album, dur: c.dur, video: !!video
    };
}

function musicVideo(nav) {
    var t = dig(nav, 'watchEndpoint.watchEndpointMusicSupportedConfigs.watchEndpointMusicConfig.musicVideoType');
    return !!t && t !== 'MUSIC_VIDEO_TYPE_ATV';
}

function twoRow(r) { // a square card
    var title = text(r && r.title);
    var t = target(r && r.navigationEndpoint);
    if (!title || !t) return null;
    var art = musicThumb(r.thumbnailRenderer);
    if (t.kind === 'song') return song(t.id, title, art, credits(r.subtitle), musicVideo(r.navigationEndpoint));
    return { kind: t.kind, id: t.id, title: title, sub: text(r.subtitle), art: art };
}

function column(r, i) { return dig(r, 'flexColumns.' + i + '.musicResponsiveListItemFlexColumnRenderer.text'); }

function row(r, inSearch) { // a list row: a song, or a page to open
    if (!r || r.musicItemRendererDisplayPolicy === 'MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT') return null;
    var title = text(column(r, 0));
    if (!title) return null;
    var art = musicThumb(r.thumbnail);
    var t = target(r.navigationEndpoint);
    if (t && t.kind !== 'song') return { kind: t.kind, id: t.id, title: title, sub: text(column(r, 1)), art: art };
    var nav = dig(column(r, 0), 'runs.0.navigationEndpoint');
    var play = dig(r, 'overlay.musicItemThumbnailOverlayRenderer.content.musicPlayButtonRenderer.playNavigationEndpoint');
    var id = dig(r, 'playlistItemData.videoId') || dig(nav, 'watchEndpoint.videoId') || dig(play, 'watchEndpoint.videoId') || (t && t.id);
    if (!id) return null;
    var c = credits(column(r, 1), inSearch);
    for (var i = 2; i < arr(r.flexColumns).length; i++) {
        if (!c.album) c.album = credits(column(r, i)).album;
    }
    var fixed = seconds(text(dig(r, 'fixedColumns.0.musicResponsiveListItemFixedColumnRenderer.text')).trim());
    if (fixed) c.dur = fixed;
    return song(id, title, art, c, musicVideo(nav) || musicVideo(play));
}

function lockup(r) { // the newer card
    var meta = dig(r, 'metadata.lockupMetadataViewModel');
    var title = dig(meta, 'title.content');
    var tap = dig(r, 'rendererContext.commandContext.onTap.innertubeCommand');
    var t = target(tap);
    if (!title || !t) return null;
    var parts = [];
    arr(dig(meta, 'metadata.contentMetadataViewModel.metadataRows')).forEach(function (m) {
        arr(m.metadataParts).forEach(function (p) { if (dig(p, 'text.content')) parts.push(p.text.content); });
    });
    var image = dig(r, 'contentImage.thumbnailViewModel') || dig(r, 'contentImage.collectionThumbnailViewModel.primaryThumbnail.thumbnailViewModel');
    var art = thumb(dig(image, 'image.sources'));
    if (t.kind === 'song') return song(t.id, title, art, { artists: parts.length ? [{ name: parts[0], id: null }] : [], album: null, dur: 0 }, musicVideo(tap));
    return { kind: t.kind, id: t.id, title: title, sub: parts.join(' • '), art: art };
}

function item(i, inSearch) {
    if (i.musicTwoRowItemRenderer) return twoRow(i.musicTwoRowItemRenderer);
    if (i.musicResponsiveListItemRenderer) return row(i.musicResponsiveListItemRenderer, inSearch);
    if (i.lockupViewModel) return lockup(i.lockupViewModel);
    return null;
}

function present(list) { return list.filter(function (x) { return !!x; }); }

function shelves(contents) {
    return present(arr(contents).map(function (s) {
        var c = s.musicCarouselShelfRenderer;
        var g = s.musicGridCarouselShelfViewModel;
        var title, items;
        if (c) {
            title = text(dig(c, 'header.musicCarouselShelfBasicHeaderRenderer.title'));
            items = arr(c.contents);
        } else if (g) {
            title = dig(g, 'header.sectionHeaderViewModel.headline.content');
            items = arr(g.contents);
        } else if (s.gridRenderer) {
            title = text(dig(s.gridRenderer, 'header.gridHeaderRenderer.title'));
            items = arr(s.gridRenderer.items);
        } else return null;
        var list = present(items.map(function (i) { return item(i); }));
        if (!list.length) return null;
        // Rows of songs are drawn as a grid of lines, cards as cards.
        return { title: title || '', rows: !!(items[0] && items[0].musicResponsiveListItemRenderer), items: list };
    }));
}

function continuation(sec) { return dig(sec, 'continuations.0.nextContinuationData.continuation') || ''; }
function itemToken(items) {
    var last = items[items.length - 1];
    return dig(last, 'continuationItemRenderer.continuationEndpoint.continuationCommand.token') || '';
}
function sections(v) { return dig(v, 'contents.singleColumnBrowseResultsRenderer.tabs.0.tabRenderer.content.sectionListRenderer'); }

function parseHome(v) {
    var more = dig(v, 'continuationContents.sectionListContinuation');
    var sec = more || sections(v);
    var chips = more ? [] : present(arr(dig(sec, 'header.chipCloudRenderer.chips')).map(function (c) {
        c = c.chipCloudChipRenderer;
        var params = dig(c, 'navigationEndpoint.browseEndpoint.params');
        return params && text(c.text) ? { title: text(c.text), params: params } : null;
    }));
    return { chips: chips, shelves: shelves(sec && sec.contents), more: continuation(sec) };
}

function parseMoods(v) {
    return present(arr(dig(sections(v), 'contents')).map(function (s) {
        var moods = present(arr(dig(s, 'gridRenderer.items')).map(function (i) {
            var b = i.musicNavigationButtonRenderer;
            var params = dig(b, 'clickCommand.browseEndpoint.params');
            if (!params) return null;
            var color = Number(dig(b, 'solid.leftStripeColor') || 0) & 0xffffff;
            return { kind: 'mood', id: params, title: text(b.buttonText), color: '#' + ('000000' + color.toString(16)).slice(-6) };
        }));
        return moods.length ? { title: text(dig(s, 'gridRenderer.header.gridHeaderRenderer.title')), moods: moods } : null;
    }));
}

function parseSearchAll(v) { // the unfiltered search: its top result, artists, albums, playlists
    var out = { top: null, songs: [], artists: [], albums: [], playlists: [] };
    var tabs = arr(dig(v, 'contents.tabbedSearchResultsRenderer.tabs'));
    var tab = some(tabs, function (t) { return dig(t, 'tabRenderer.selected') ? t : null; }) || tabs[0];
    arr(dig(tab, 'tabRenderer.content.sectionListRenderer.contents')).forEach(function (s) {
        var card = s.musicCardShelfRenderer;
        if (card && !out.top) {
            var nav = dig(card, 'title.runs.0.navigationEndpoint') || card.onTap;
            var t = target(nav);
            if (t && t.kind === 'song') out.top = song(t.id, text(card.title), musicThumb(card.thumbnail), credits(card.subtitle, true), musicVideo(nav));
            else if (t) out.top = { kind: t.kind, id: t.id, title: text(card.title), sub: text(card.subtitle), art: musicThumb(card.thumbnail) };
        }
        var lines = arr(dig(s, 'itemSectionRenderer.contents')).concat(arr(dig(s, 'musicShelfRenderer.contents')), arr(card && card.contents));
        lines.forEach(function (i) {
            var r = item(i, true);
            if (r) out[r.kind + 's'].push(r);
        });
    });
    return out;
}

function parseSearchRows(v) {
    var out = [];
    arr(dig(v, 'contents.tabbedSearchResultsRenderer.tabs.0.tabRenderer.content.sectionListRenderer.contents')).forEach(function (s) {
        arr(dig(s, 'musicShelfRenderer.contents')).forEach(function (i) { out.push(item(i, true)); });
    });
    return present(out);
}

function parseSuggest(v) {
    var out = [];
    arr(v.contents).forEach(function (s) {
        arr(dig(s, 'searchSuggestionsSectionRenderer.contents')).forEach(function (i) {
            var t = text(dig(i, 'searchSuggestionRenderer.suggestion'));
            if (t) out.push(t);
        });
    });
    return out;
}

function pageHeader(two) {
    var c = dig(two, 'tabs.0.tabRenderer.content.sectionListRenderer.contents.0');
    return dig(c, 'musicResponsiveHeaderRenderer') || dig(c, 'musicEditablePlaylistDetailHeaderRenderer.header.musicResponsiveHeaderRenderer');
}

function tracks(items) { return present(arr(items).map(function (i) { return item(i); })).filter(function (i) { return i.kind === 'song'; }); }

function parseAlbum(v, id) {
    var two = dig(v, 'contents.twoColumnBrowseResultsRenderer');
    var h = pageHeader(two);
    if (!h) throw new Failure('Không đọc được album');
    var art = musicThumb(h.thumbnail);
    var by = credits(h.straplineTextOne).artists;
    var title = text(h.title);
    var list = [];
    arr(dig(two, 'secondaryContents.sectionListRenderer.contents')).forEach(function (s) { list = list.concat(tracks(dig(s, 'musicShelfRenderer.contents'))); });
    list.forEach(function (t) { // the header already says these
        t.art = art;
        t.album = { name: title, id: id };
        // The rows' second column is empty or a play count when the artist is the album's.
        if (!t.artists.length || !t.artists[0].id) t.artists = by;
        t.sub = t.artists.map(function (a) { return a.name; }).join(', ');
    });
    var names = by.map(function (a) { return a.name; }).join(', ');
    return { kind: 'album', id: id, title: title, sub: [names, text(h.subtitle)].filter(Boolean).join(' • '), art: art, artists: by, songs: list, more: '' };
}

function parsePlaylist(v, id) {
    var two = dig(v, 'contents.twoColumnBrowseResultsRenderer');
    var h = pageHeader(two);
    if (!h) throw new Failure('Không đọc được danh sách phát (riêng tư hoặc đã xóa)');
    var first = dig(two, 'secondaryContents.sectionListRenderer.contents.0') || {};
    var shelf = first.musicPlaylistShelfRenderer || first.musicShelfRenderer || {};
    var owner = dig(h, 'facepile.avatarStackViewModel.text.content') || text(h.straplineTextOne);
    return {
        kind: 'playlist', id: id, title: text(h.title), sub: [owner, text(h.secondSubtitle)].filter(Boolean).join(' • '),
        art: musicThumb(h.thumbnail) || thumb(dig(h, 'thumbnail.croppedSquareThumbnailRenderer.thumbnail.thumbnails')),
        artists: [], songs: tracks(shelf.contents), more: itemToken(arr(shelf.contents)) || continuation(shelf)
    };
}

function parsePlaylistMore(v) {
    var items = dig(v, 'onResponseReceivedActions.0.appendContinuationItemsAction.continuationItems');
    if (items) return { songs: tracks(items), more: itemToken(items) };
    var c = dig(v, 'continuationContents') || {};
    var shelf = c.musicPlaylistShelfContinuation || c.musicShelfContinuation || {};
    return { songs: tracks(shelf.contents), more: itemToken(arr(shelf.contents)) || continuation(shelf) };
}

function parseArtist(v, id) {
    var h = dig(v, 'header.musicImmersiveHeaderRenderer') || dig(v, 'header.musicVisualHeaderRenderer');
    if (!h) throw new Failure('Không đọc được trang nghệ sĩ');
    var contents = arr(dig(sections(v), 'contents'));
    var top = some(contents, function (s) { return s.musicShelfRenderer; });
    var audience = text(h.monthlyListenerCount) || text(dig(h, 'subscriptionButton.subscribeButtonRenderer.subscriberCountText'));
    var ep = dig(top, 'bottomEndpoint') || dig(top, 'title.runs.0.navigationEndpoint');
    var all = dig(ep, 'browseEndpoint.browseId') || '';
    return {
        kind: 'artist', id: id, title: text(h.title), sub: audience, art: musicThumb(h.thumbnail), songs: tracks(top && top.contents),
        allSongs: /^VL/.test(all) ? all.slice(2) : '', mix: dig(h, 'startRadioButton.buttonRenderer.navigationEndpoint.watchEndpoint.playlistId') || '',
        shelves: shelves(contents)
    };
}

function parsePanel(panel) {
    var list = present(arr(panel && panel.contents).map(function (i) {
        var r = dig(i, 'playlistPanelVideoWrapperRenderer.primaryRenderer.playlistPanelVideoRenderer') || i.playlistPanelVideoRenderer;
        if (!r || !r.videoId) return null;
        var c = credits(r.longBylineText);
        c.dur = seconds(text(r.lengthText).trim());
        return song(r.videoId, text(r.title), thumb(dig(r, 'thumbnail.thumbnails')), c, musicVideo(r.navigationEndpoint));
    }));
    // A radio's songs without its videos, unless it's all videos.
    var songs = list.filter(function (t) { return !t.video; });
    return { songs: songs.length ? songs : list, more: dig(panel, 'continuations.0.nextRadioContinuationData.continuation') || continuation(panel) };
}

// ------------------------------------------------------------------ streams

var streams = {}; // by video id

function ask(client, id, done) {
    session(function (s) {
        getJson({
            url: hosts.youtube + '/youtubei/v1/player?prettyPrint=false',
            headers: {
                'User-Agent': client.ua, 'X-YouTube-Client-Name': client.id, 'X-YouTube-Client-Version': client.version,
                'X-Goog-Visitor-Id': s.visitor, Origin: 'https://www.youtube.com'
            },
            timeout: 10000,
            body: {
                context: {
                    client: {
                        clientName: client.name, clientVersion: client.version, deviceMake: 'Apple', deviceModel: client.model, userAgent: client.ua,
                        osName: client.os, osVersion: client.osVersion, hl: 'en', gl: 'US', visitorData: s.visitor
                    }
                },
                videoId: id, contentCheckOk: true, racyCheckOk: true
            }
        }, function (err, v) {
            if (err) return done(err);
            var st = v.playabilityStatus || {};
            if (st.status !== 'OK') return done(new Failure(st.reason || st.status || 'Không phát được'));
            var f = pickAudio(arr(dig(v, 'streamingData.adaptiveFormats')));
            if (!f) return done(new Failure('Không có luồng âm thanh'));
            var db = Number(f.loudnessDb);
            if (isNaN(db)) db = Number(dig(v, 'playerConfig.audioConfig.perceptualLoudnessDb') || -14) + 14;
            done(null, {
                url: f.url, ua: client.ua, size: Number(f.contentLength), itag: f.itag, mime: String(f.mimeType || 'audio/mp4').split(';')[0],
                codecs: between(String(f.mimeType), 'codecs="', '"') || 'mp4a.40.2', dur: Number(f.approxDurationMs || 0) / 1000,
                // Louder songs are turned down to YouTube's level; quieter ones stay.
                gain: db > 0 ? Math.pow(10, -db / 20) : 1, track: dig(f, 'audioTrack.id') || '',
                hls: dig(v, 'streamingData.hlsManifestUrl') || '', cut: false,
                until: Math.min(Number(dig(urls.parse(f.url, true), 'query.expire') || 0) * 1000 - 600000, Date.now() + 5 * 3600 * 1000)
            });
        });
    });
}

// xtags: base64 of key/value pairs, with acont=original for a video's original audio.
function original(xtags) {
    return !!xtags && new Buffer(String(xtags).replace(/-/g, '+').replace(/_/g, '/'), 'base64').toString('binary').indexOf('\x05acont\x12\x08original') >= 0;
}

// AAC only: every Samsung TV plays it. The song's own language where it has dubs.
function pickAudio(formats) {
    return some([140, 139], function (itag) {
        var same = formats.filter(function (f) { return f.itag === itag && f.url && f.contentLength; });
        return some(same, function (f) { return original(f.xtags) ? f : null; }) ||
            some(same, function (f) { return dig(f, 'audioTrack.audioIsDefault') ? f : null; }) || same[0];
    });
}

function stream(id, fresh, done) {
    var had = streams[id];
    if (had && !fresh && had.until > Date.now()) return done(null, had);
    ask(VISIONOS, id, function (err, s) {
        if (!err) return checked(s);
        ask(IOS_PRODUCER, id, function (err2, s2) { // Made for Kids songs
            if (err2) return done(err);
            checked(s2);
        });
    });
    // Some networks get files that end after 1 MiB: ask for the last byte, once.
    function checked(s) {
        request({ url: s.url, headers: { 'User-Agent': s.ua, Range: 'bytes=' + (s.size - 1) + '-' + (s.size - 1) }, timeout: 4000 }, function (err, res) {
            s.cut = !err && res.status >= 400 && !!s.hls;
            var ids = Object.keys(streams);
            if (ids.length > 60) delete streams[ids[0]];
            streams[id] = s;
            done(null, s);
        });
    }
}

// The song's file for the player, in pieces, with a fresh address when one stops working.
function sendAudio(id, req, res) {
    stream(id, false, function (err, s) {
        if (err) return fail(res, err);
        var m = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '');
        var from = m ? Number(m[1]) : 0;
        var to = m && m[2] ? Math.min(Number(m[2]), s.size - 1) : s.size - 1;
        if (from > to) {
            res.writeHead(416, { 'Content-Range': 'bytes */' + s.size, 'Access-Control-Allow-Origin': '*' });
            return res.end();
        }
        var head = { 'Content-Type': s.mime, 'Content-Length': to - from + 1, 'Accept-Ranges': 'bytes', 'Access-Control-Allow-Origin': '*', 'Cache-Control': 'no-store' };
        if (m) head['Content-Range'] = 'bytes ' + from + '-' + to + '/' + s.size;
        var gone = false;
        var started = false;
        var tries = 0;
        res.on('close', function () { gone = true; });
        next();
        function next() {
            if (gone) return;
            if (from > to) return res.end();
            var last = Math.min(from + CHUNK - 1, to);
            request({ url: s.url, headers: { 'User-Agent': s.ua, Range: 'bytes=' + from + '-' + last }, timeout: 20000 }, function (err, part) {
                if (gone) return;
                if (err || part.status !== 206 || !part.body.length) {
                    if (++tries > 3) return started ? res.destroy() : fail(res, err || new Failure('YouTube từ chối tệp (HTTP ' + part.status + ')', 502));
                    return setTimeout(function () {
                        stream(id, tries > 1 || (part && part.status === 403), function (err, again) {
                            if (!err && again.size === s.size) s = again;
                            next();
                        });
                    }, 400 * tries);
                }
                tries = 0;
                if (!started) res.writeHead(m ? 206 : 200, head);
                started = true;
                from += part.body.length;
                if (res.write(part.body)) next();
                else res.once('drain', next);
            });
        }
    });
}

// The song as an HLS playlist whose pieces come through here too.
function sendHls(id, base, res) {
    stream(id, false, function (err, s) {
        if (err || !s.hls) return fail(res, err || new Failure('Không có HLS'));
        get(s.hls, function (err, master) {
            if (err) return fail(res, err);
            var found = master.split('\n').filter(function (l) { return /^#EXT-X-MEDIA:/.test(l) && /TYPE=AUDIO/.test(l) && /URI="/.test(l); });
            var line = some(['234', '233'], function (g) {
                var group = found.filter(function (l) { return l.indexOf('GROUP-ID="' + g + '"') >= 0; });
                return some(group, function (l) { return s.track && l.indexOf('YT-EXT-AUDIO-CONTENT-ID="' + s.track + '"') >= 0 ? l : null; }) || group[0];
            });
            if (!line) return fail(res, new Failure('Không có âm thanh HLS'));
            var uri = urls.resolve(s.hls, between(line, 'URI="', '"'));
            get(uri, function (err, media) {
                if (err) return fail(res, err);
                var out = media.split('\n').map(function (l) {
                    l = l.trim();
                    return l && l[0] !== '#' ? base + '/seg?u=' + encodeURIComponent(urls.resolve(uri, l)) : l;
                }).join('\n');
                res.writeHead(200, { 'Content-Type': 'application/vnd.apple.mpegurl', 'Access-Control-Allow-Origin': '*' });
                res.end(out);
            });
        });
        function get(url, done) {
            request({ url: url, headers: { 'User-Agent': s.ua }, timeout: 10000 }, function (err, r) {
                if (!err && r.status !== 200) err = new Failure('HLS HTTP ' + r.status);
                done(err, err ? '' : r.body.toString('utf8'));
            });
        }
    });
}

function sendSegment(url, res) {
    var u = urls.parse(url || '');
    // Only YouTube's own media servers: this isn't a proxy for anything else.
    if (u.protocol !== 'https:' || !/(^|\.)googlevideo\.com$/.test(u.hostname || '')) return fail(res, new Failure('Địa chỉ không hợp lệ', 400));
    request({ url: url, headers: { 'User-Agent': VISIONOS.ua }, timeout: 20000 }, function (err, r) {
        if (err || r.status >= 400) return fail(res, err || new Failure('HTTP ' + r.status));
        res.writeHead(200, { 'Content-Type': r.headers['content-type'] || 'application/octet-stream', 'Content-Length': r.body.length, 'Access-Control-Allow-Origin': '*' });
        res.end(r.body);
    });
}

// ------------------------------------------------------------------ lyrics

function query(o) {
    return Object.keys(o).filter(function (k) { return o[k]; }).map(function (k) { return k + '=' + encodeURIComponent(o[k]); }).join('&');
}

// Title without "(feat. …)", "(Official Video)" and the like, for LRCLIB's search.
function bare(title) { return title.replace(/\s*[(\[][^)\]]*(feat|ft\.|official|video|audio|lyric|mv|remaster|live)[^)\]]*[)\]]/gi, '').replace(/\s+(feat\.|ft\.).*$/i, '').trim() || title; }

// {format: ttml|lrc|plain, text, source}: Unison (often word by word), then LRCLIB.
function lyrics(q, done) {
    var dur = Math.round(Number(q.dur) || 0);
    var ask = hosts.unison + '/lyrics?' + query({ v: q.id, song: q.title, artist: q.artist, duration: dur, album: q.album });
    getJson({ url: ask, headers: { 'User-Agent': ABOUT }, timeout: 8000 }, function (err, v) {
        var d = v && v.data;
        var by = dig(d, 'submitter.displayName');
        var word = d && d.lyrics ? { format: d.format, text: d.lyrics, source: 'Unison' + (by ? ' (' + by + ')' : '') } : null;
        if (word && word.format !== 'plain') return done(null, word);
        var artist = String(q.artist || '').split(',')[0].trim();
        getJson({ url: hosts.lrclib + '/api/search?' + query({ track_name: bare(q.title || ''), artist_name: artist }), headers: { 'User-Agent': ABOUT }, timeout: 8000 }, function (err2, hits) {
            hits = arr(hits).filter(function (h) { return !dur || Math.abs(h.duration - dur) <= 3; });
            hits.sort(function (a, b) { return (b.syncedLyrics ? 1 : 0) - (a.syncedLyrics ? 1 : 0) || Math.abs(a.duration - dur) - Math.abs(b.duration - dur); });
            var h = hits[0];
            if (h && h.syncedLyrics) return done(null, { format: 'lrc', text: h.syncedLyrics, source: 'LRCLIB' });
            if (word) return done(null, word);
            if (h && h.plainLyrics) return done(null, { format: 'plain', text: h.plainLyrics, source: 'LRCLIB' });
            // Neither service answered: the app may ask LRCLIB itself.
            done(null, { format: '', text: '', source: '', unreached: !!(err2 && !err2.status) });
        });
    });
}

// ------------------------------------------------------------------ what the app asks

var SONGS = 'EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D'; // src/ytm.rs, Filter::params
var ALBUMS = 'EgWKAQIYAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D';
var ARTISTS = 'EgWKAQIgAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D';
var PLAYLISTS = 'EgeKAQQoAEABahIQAxAEEAkQDhAKEAUQERAQEBU%3D';

function through(parse, done, id) {
    return function (err, v) {
        if (err) return done(err);
        var out;
        try { out = parse(v, id); } catch (e) { return done(e); }
        done(null, out);
    };
}

// Several at once; one that fails is empty, all failing is an error.
function together(jobs, done) {
    var names = Object.keys(jobs);
    var left = names.length;
    var out = {};
    var failed = null;
    var ok = 0;
    names.forEach(function (n) {
        jobs[n](function (err, v) {
            if (err) failed = err; else { out[n] = v; ok++; }
            if (--left === 0) done(ok ? null : failed, out);
        });
    });
}

var ops = {
    home: function (q, done) {
        call('browse', q.more ? { continuation: q.more } : q.params ? { browseId: 'FEmusic_home', params: q.params } : { browseId: 'FEmusic_home' }, through(parseHome, done));
    },
    explore: function (q, done) {
        together({
            charts: function (d) {
                call('browse', { browseId: 'FEmusic_charts', params: 'sgYPRkVtdXNpY19leHBsb3Jl', formData: { selectedValues: [locale.gl] } }, through(function (v) { return shelves(dig(sections(v), 'contents')); }, d));
            },
            albums: function (d) { call('browse', { browseId: 'FEmusic_new_releases_albums' }, through(function (v) { return shelves(dig(sections(v), 'contents')); }, d)); },
            moods: function (d) { call('browse', { browseId: 'FEmusic_moods_and_genres' }, through(parseMoods, d)); }
        }, function (err, r) {
            if (err) return done(err);
            var fresh = r.albums || [];
            fresh.forEach(function (s) { if (!s.title) s.title = 'Album và đĩa đơn mới'; });
            done(null, { shelves: fresh.concat(r.charts || []), moods: r.moods || [] });
        });
    },
    mood: function (q, done) {
        call('browse', { browseId: 'FEmusic_moods_and_genres_category', params: q.id }, through(function (v) {
            return { title: text(dig(v, 'header.musicHeaderRenderer.title')), shelves: shelves(dig(sections(v), 'contents')) };
        }, done));
    },
    suggest: function (q, done) { call('music/get_search_suggestions', { input: q.q }, through(parseSuggest, done)); },
    search: function (q, done) {
        function only(params) { return function (d) { call('search', { query: q.q, params: params }, through(parseSearchRows, d)); }; }
        together({
            all: function (d) { call('search', { query: q.q }, through(parseSearchAll, d)); },
            songs: only(SONGS), albums: only(ALBUMS), artists: only(ARTISTS), playlists: only(PLAYLISTS)
        }, function (err, r) {
            if (err) return done(err);
            var all = r.all || {};
            function list(kind, one) {
                return (r[kind] && r[kind].length ? r[kind] : all[kind] || []).filter(function (i) { return i.kind === one; });
            }
            done(null, { top: all.top || null, songs: list('songs', 'song'), albums: list('albums', 'album'), artists: list('artists', 'artist'), playlists: list('playlists', 'playlist') });
        });
    },
    album: function (q, done) { call('browse', { browseId: q.id }, through(parseAlbum, done, q.id)); },
    playlist: function (q, done) {
        if (q.more) return call('browse', { continuation: q.more }, through(parsePlaylistMore, done));
        call('browse', { browseId: 'VL' + q.id }, through(parsePlaylist, done, q.id));
    },
    artist: function (q, done) { call('browse', { browseId: q.id }, through(parseArtist, done, q.id)); },
    radio: function (q, done) {
        var body = q.more ? { continuation: q.more }
            : q.list ? { playlistId: q.list, params: 'wAEB' }
                : { playlistId: 'RDAMVM' + q.id, params: 'wAEB8gECeAE%3D', tunerSettingValue: 'AUTOMIX_SETTING_NORMAL' };
        body.enablePersistentPlaylistPanel = true;
        body.isAudioOnly = true;
        call('next', body, through(function (v) {
            var at = 'contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs.0.tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer';
            return parsePanel(q.more ? dig(v, 'continuationContents.playlistPanelContinuation') : dig(v, at));
        }, done));
    },
    stream: function (q, done) {
        stream(q.id, q.fresh === '1', function (err, s) {
            if (err) return done(err);
            done(null, { size: s.size, mime: s.mime, codecs: s.codecs, dur: s.dur, gain: s.gain, cut: s.cut, hls: !!s.hls });
        });
    },
    lyrics: lyrics
};

function fail(res, err) {
    if (res.headersSent) return res.destroy();
    var body = new Buffer(JSON.stringify({ error: err.message || String(err) }), 'utf8');
    res.writeHead(err.status >= 400 ? err.status : 502, { 'Content-Type': 'application/json; charset=utf-8', 'Content-Length': body.length, 'Access-Control-Allow-Origin': '*' });
    res.end(body);
}

// Whether this file answers `req`.
function handle(req, res) {
    var u = urls.parse(req.url, true);
    var q = u.query;
    if (u.pathname === '/audio') { sendAudio(String(q.id), req, res); return true; }
    if (u.pathname === '/hls') { sendHls(String(q.id), 'http://' + req.headers.host, res); return true; }
    if (u.pathname === '/seg') { sendSegment(q.u, res); return true; }
    var m = /^\/api\/([a-z]+)$/.exec(u.pathname);
    if (!m || !Object.prototype.hasOwnProperty.call(ops, m[1])) return false;
    ops[m[1]](q, function (err, v) {
        if (err) return fail(res, err);
        var body = new Buffer(JSON.stringify(v), 'utf8');
        res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8', 'Content-Length': body.length, 'Access-Control-Allow-Origin': '*' });
        res.end(body);
    });
    return true;
}

module.exports = {
    handle: handle, request: request, hosts: hosts,
    _: { home: parseHome, all: parseSearchAll, rows: parseSearchRows, album: parseAlbum, playlist: parsePlaylist, artist: parseArtist, panel: parsePanel, pickAudio: pickAudio, seconds: seconds, bare: bare }
};
