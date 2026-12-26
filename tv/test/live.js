// Asks the real YouTube Music for everything the TV app does and says what came back.
'use strict';
process.env.NM_NO_UPDATE = '1';
process.env.NM_PORT = '8941';
require('../service/service.js').onStart();
const get = (p, h) => fetch('http://127.0.0.1:8941' + p, { headers: h || {} });
const api = async (op, q) => {
    const r = await get('/api/' + op + '?' + new URLSearchParams(q || {}));
    const v = await r.json();
    if (v.error) throw new Error(v.error);
    return v;
};
const brief = (i) => i && `${i.kind} ${i.id} "${i.title}" / ${i.sub} / ${i.dur || ''} / ${i.art ? 'art' : 'NO ART'}`;
let bad = 0;
async function step(name, f) {
    try { console.log('ok   ' + name + ': ' + (await f())); } catch (e) { bad++; console.log('FAIL ' + name + ': ' + e.message); }
}
function need(ok, what) { if (!ok) throw new Error('thiếu ' + what); }
(async () => {
    let song, album, artist, playlist;
    await step('home', async () => { const h = await api('home'); need(h.shelves.length, 'shelves'); h.shelves.slice(0, 5).forEach((s) => console.log('   ' + s.title + (s.rows ? ' [rows] ' : ' ') + s.items.length + ' ' + brief(s.items[0]))); const m = h.more ? await api('home', { more: h.more }) : { shelves: [] }; return `${h.shelves.length} shelves, ${h.chips.length} chips, more ${m.shelves.length}`; });
    await step('explore', async () => { const x = await api('explore'); x.shelves.forEach((s) => console.log('   ' + s.title + ' ' + s.items.length + ' ' + brief(s.items[0]))); need(x.moods.length, 'moods'); const m = await api('mood', { id: x.moods[0].moods[0].id }); need(m.shelves.length, 'mood shelves'); return `${x.shelves.length} shelves, moods ${x.moods.map((g) => g.title + ':' + g.moods.length)}, mood page ${m.shelves.length}`; });
    await step('suggest', async () => (await api('suggest', { q: 'son tung' })).join(' | '));
    await step('search', async () => { const r = await api('search', { q: 'Sơn Tùng M-TP' }); console.log('   top ' + brief(r.top)); song = r.songs[0]; album = r.albums[0]; artist = r.artists[0]; playlist = r.playlists[0]; [song, album, artist, playlist].forEach((i) => console.log('   ' + brief(i))); need(song && album && artist && playlist, 'a kind'); return [r.songs.length, r.albums.length, r.artists.length, r.playlists.length].join('/'); });
    await step('album', async () => { const a = await api('album', { id: album.id }); need(a.songs.length, 'songs'); return `${a.title} / ${a.sub} / ${a.songs.length} ${brief(a.songs[0])}`; });
    await step('playlist', async () => { const a = await api('playlist', { id: playlist.id }); need(a.songs.length, 'songs'); const m = a.more ? await api('playlist', { id: a.id, more: a.more }) : { songs: [] }; return `${a.title} / ${a.sub} / ${a.songs.length}+${m.songs.length} ${brief(a.songs[0])}`; });
    await step('artist', async () => { const a = await api('artist', { id: artist.id }); need(a.songs.length, 'songs'); return `${a.title} / ${a.sub} / ${a.songs.length} songs, shelves ${a.shelves.map((s) => s.title)}, all ${a.allSongs}, mix ${a.mix}`; });
    await step('radio', async () => { const r = await api('radio', { id: song.id }); need(r.songs.length > 5, 'songs'); const m = await api('radio', { more: r.more }); return `${r.songs.length}+${m.songs.length} ${brief(r.songs[1])}`; });
    await step('lyrics', async () => { const l = await api('lyrics', { id: song.id, title: song.title, artist: song.sub, dur: song.dur }); return `${l.source} ${l.format} ${l.text.length} chars`; });
    await step('stream', async () => { const s = await api('stream', { id: song.id }); return JSON.stringify(s); });
    await step('audio', async () => { const r = await get('/audio?id=' + song.id, { Range: 'bytes=0-1999999' }); const b = await r.arrayBuffer(); need(r.status === 206 && b.byteLength > 1100000, `bytes (HTTP ${r.status}, ${b.byteLength})`); return `${b.byteLength} bytes, ${r.headers.get('content-range')}`; });
    await step('hls', async () => { const r = await get('/hls?id=' + song.id); const t = await r.text(); const seg = t.split('\n').find((l) => l.startsWith('http')); need(seg, 'segments: ' + t.slice(0, 200)); const b = await (await fetch(seg)).arrayBuffer(); return `${t.split('\n').filter((l) => l.startsWith('http')).length} segments, first ${b.byteLength} bytes`; });
    console.log(bad ? bad + ' failed' : 'all ok');
    process.exit(bad ? 1 : 0);
})();
