// NaviMusic TV: the screens. Runs on 2018 TVs (Chromium 56): no `?.`, no object spread.
// The look follows ytm-rs (dark, the cover blurred behind, word-by-word lyrics); the layout
// follows YouTube Music on a TV. The songs come from service/core.js.
(function () {
'use strict';

const BASE = window.NM.base;
const TV = window.NM.tv;
const KEY = {
    LEFT: 37, UP: 38, RIGHT: 39, DOWN: 40, ENTER: 13, BACK: 10009, ESC: 27, PLAY: 415, PAUSE: 19, PLAYPAUSE: 10252, STOP: 413,
    FF: 417, RW: 412, NEXT: 10233, PREV: 10232, RED: 403, GREEN: 404, YELLOW: 405, BLUE: 406, IME_DONE: 65376, IME_CANCEL: 65385
};

// ---------------------------------------------------------------- small helpers

function el(tag, cls, kids) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    (Array.isArray(kids) ? kids : kids === undefined || kids === null ? [] : [kids]).forEach(function (k) {
        if (k) e.appendChild(typeof k === 'string' ? document.createTextNode(k) : k);
    });
    return e;
}
function clear(e) { while (e.firstChild) e.removeChild(e.firstChild); return e; }
function clamp(v, a, b) { return Math.max(a, Math.min(b, v)); }
function time(s) {
    s = Math.max(0, Math.floor(s || 0));
    const m = Math.floor(s / 60);
    const two = function (n) { return (n < 10 ? '0' : '') + n; };
    return m >= 60 ? Math.floor(m / 60) + ':' + two(m % 60) + ':' + two(s % 60) : m + ':' + two(s % 60);
}

// The address of a cover at the size it's drawn.
function sized(url, px) {
    if (!url) return '';
    if (/=w\d+-h\d+/.test(url)) return url.replace(/=w\d+-h\d+[^?]*/, '=w' + px + '-h' + px + '-l90-rj');
    if (/=s\d+/.test(url)) return url.replace(/=s\d+[^?]*/, '=s' + px);
    return url;
}
function cover(url, px, cls) {
    const box = el('div', 'cover ' + (cls || ''));
    if (url) {
        const img = el('img');
        img.onload = function () { img.className = 'on'; };
        img.onerror = function () { if (img.parentNode) img.parentNode.removeChild(img); };
        img.src = sized(url, px);
        box.appendChild(img);
    }
    return box;
}

const ICONS = { // Material Icons' outlines (Apache 2.0), 24-unit box
    home: 'M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z',
    search: 'M15.5 14h-.79l-.28-.27A6.47 6.47 0 0 0 16 9.5 6.5 6.5 0 1 0 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19zm-6 0a4.5 4.5 0 1 1 0-9 4.5 4.5 0 0 1 0 9z',
    explore: 'M12 10.9a1.1 1.1 0 1 0 0 2.2 1.1 1.1 0 0 0 0-2.2zM12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm2.19 12.19L6 18l3.81-8.19L18 6z',
    library: 'M20 2H8a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2zm-2 5h-3v5.5a2.5 2.5 0 1 1-2.5-2.5c.57 0 1.08.19 1.5.51V5h4zM4 6H2v14a2 2 0 0 0 2 2h14v-2H4z',
    settings: 'M19.14 12.94a7.1 7.1 0 0 0 0-1.88l2.03-1.58a.5.5 0 0 0 .12-.61l-1.92-3.32a.5.5 0 0 0-.59-.22l-2.39.96a7 7 0 0 0-1.62-.94l-.36-2.54a.48.48 0 0 0-.48-.41h-3.84a.47.47 0 0 0-.47.41l-.36 2.54a7.3 7.3 0 0 0-1.62.94l-2.39-.96a.47.47 0 0 0-.59.22L2.74 8.87a.47.47 0 0 0 .12.61l2.03 1.58a7.6 7.6 0 0 0 0 1.88l-2.03 1.58a.5.5 0 0 0-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54a7 7 0 0 0 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32a.47.47 0 0 0-.12-.61zM12 15.6a3.6 3.6 0 1 1 0-7.2 3.6 3.6 0 0 1 0 7.2z',
    play: 'M8 5v14l11-7z', pause: 'M6 19h4V5H6zm8-14v14h4V5z', next: 'M6 18l8.5-6L6 6zM16 6v12h2V6z', prev: 'M6 6h2v12H6zm3.5 6l8.5 6V6z',
    shuffle: 'M10.59 9.17L5.41 4 4 5.41l5.17 5.17zM14.5 4l2.04 2.04L4 18.59 5.41 20 17.96 7.46 20 9.5V4zm.33 9.41l-1.41 1.41 3.13 3.13L14.5 20H20v-5.5l-2.04 2.04z',
    repeat: 'M7 7h10v3l4-4-4-4v3H5v6h2zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2z', repeat1: 'M7 7h10v3l4-4-4-4v3H5v6h2zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2zm-4-2V9h-1l-2 1v1h1.5v4z',
    like: 'M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54z',
    unlike: 'M16.5 3c-1.74 0-3.41.81-4.5 2.09C10.91 3.81 9.24 3 7.5 3 4.42 3 2 5.42 2 8.5c0 3.78 3.4 6.86 8.55 11.54L12 21.35l1.45-1.32C18.6 15.36 22 12.28 22 8.5 22 5.42 19.58 3 16.5 3zm-4.4 15.55l-.1.1-.1-.1C7.14 14.24 4 11.39 4 8.5 4 6.5 5.5 5 7.5 5c1.54 0 3.04.99 3.57 2.36h1.87C13.46 5.99 14.96 5 16.5 5c2 0 3.5 1.5 3.5 3.5 0 2.89-3.14 5.74-7.9 10.05z',
    queue: 'M15 6H3v2h12zm0 4H3v2h12zM3 16h8v-2H3zM17 6v8.18A3 3 0 1 0 19 17V8h3V6z', radio: 'M3.24 6.15A2 2 0 0 0 2 8v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2H8.3l8.26-3.34L15.88 1zM7 20a3 3 0 1 1 0-6 3 3 0 0 1 0 6zm13-8h-2v-2h-2v2H4V8h16z',
    lyrics: 'M4 4h16v12H5.17L4 17.17zm0-2a2 2 0 0 0-2 2v18l4-4h14a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2zm2 10h8v2H6zm0-3h12v2H6zm0-3h12v2H6z',
    save: 'M17 3H7a2 2 0 0 0-2 2v16l7-3 7 3V5a2 2 0 0 0-2-2zm0 15l-5-2.18L7 18V5h10z', saved: 'M17 3H7a2 2 0 0 0-2 2v16l7-3 7 3V5a2 2 0 0 0-2-2z'
};
function icon(name) {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '0 0 24 24');
    const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', ICONS[name]);
    s.appendChild(p);
    return s;
}

// What's kept on the TV.
function keep(name, value) { try { localStorage.setItem('nm.' + name, JSON.stringify(value)); } catch (e) { /* full or off */ } }
function kept(name, or) { try { const v = JSON.parse(localStorage.getItem('nm.' + name)); return v === null ? or : v; } catch (e) { return or; } }

const errors = []; // the last few, for Cài đặt › Chẩn đoán
function note(what) {
    errors.push(new Date().toTimeString().slice(0, 8) + ' ' + what);
    if (errors.length > 12) errors.shift();
    console.log('[nm] ' + what);
}
window.onerror = function (m, src, line) { note(m + ' @' + line); };

function api(op, params) {
    const q = Object.keys(params || {}).filter(function (k) { return params[k] !== undefined && params[k] !== null; })
        .map(function (k) { return k + '=' + encodeURIComponent(params[k]); }).join('&');
    return new Promise(function (ok, no) {
        const x = new XMLHttpRequest();
        x.open('GET', BASE + '/api/' + op + (q ? '?' + q : ''));
        x.timeout = 40000;
        x.onload = function () {
            let v = null;
            try { v = JSON.parse(x.responseText); } catch (e) { /* below */ }
            if (x.status === 200 && v) ok(v);
            else no(new Error(v && v.error || 'HTTP ' + x.status));
        };
        x.onerror = function () { no(new Error('Dịch vụ nền trên TV không trả lời')); };
        x.ontimeout = function () { no(new Error('YouTube Music trả lời quá lâu')); };
        x.send();
    }).catch(function (e) { note(op + ': ' + e.message); throw e; });
}

let toastTimer = 0;
function toast(t) {
    ui.toast.textContent = t;
    ui.toast.classList.add('on');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { ui.toast.classList.remove('on'); }, 3200);
}

// ---------------------------------------------------------------- moving with the remote
//
// Whatever can be chosen has the class `f`; its `act` runs on Enter. An arrow goes to the
// nearest one that way, staying in the same row (`data-row`) or column where it can.

let focused = null;

function layer() { return !ui.player.classList.contains('open') ? ui.main : ui.player.classList.contains('queue') ? ui.queue : ui.player; }
function visible(e) { return e.offsetParent !== null; }

function focus(e, quiet) {
    if (!e) return;
    if (focused) focused.classList.remove('focus');
    focused = e;
    e.classList.add('focus');
    const row = e.parentNode && e.parentNode.classList.contains('row') ? e.parentNode : null;
    if (row) row.last = e;
    if (!quiet) reveal(e);
}

// Scroll what's around `e` so it's in view: sideways in its row, up and down in its page.
function reveal(e) {
    const row = e.parentNode;
    if (row.classList.contains('row')) {
        const left = e.offsetLeft - 90;
        const right = e.offsetLeft + e.offsetWidth + 90 - row.clientWidth;
        if (row.scrollLeft > left) row.scrollLeft = left;
        else if (row.scrollLeft < right) row.scrollLeft = right;
    }
    let page = e.parentNode;
    while (page && page !== document && !page.classList.contains('page')) page = page.parentNode;
    if (!page || page === document) return;
    const at = e.getBoundingClientRect();
    const box = page.getBoundingClientRect();
    const top = page.scrollTop + at.top - box.top;
    // The first things on a page bring its head back into view.
    if (top < 560) { page.scrollTop = 0; if (at.height + top <= box.height) return; }
    page.scrollTop = Math.max(0, top + at.height / 2 - box.height / 2);
}

function move(dir) {
    const root = layer();
    if (!focused || !root.contains(focused) || !visible(focused)) return focus(first(root));
    const from = focused.getBoundingClientRect();
    const level = dir === KEY.LEFT || dir === KEY.RIGHT;
    const fx = (from.left + from.right) / 2;
    const fy = (from.top + from.bottom) / 2;
    let best = null;
    let score = Infinity;
    const all = root.querySelectorAll('.f');
    const inRow = focused.parentNode.classList.contains('row') ? focused.parentNode : null;
    for (let i = 0; i < all.length; i++) {
        const e = all[i];
        if (e === focused || !visible(e)) continue;
        const r = e.getBoundingClientRect();
        let along, across;
        if (level) {
            // Sideways stays on the same line; a row's own neighbours may be off screen.
            along = dir === KEY.RIGHT ? r.left - from.right : from.left - r.right;
            across = Math.max(0, r.top - from.bottom + 8, from.top - r.bottom + 8);
            if (across > 0 && !(e.dataset.rail || focused.dataset.rail)) continue;
            if (inRow && e.parentNode !== inRow && !e.dataset.rail) continue;
            if (!inRow && e.parentNode.classList.contains('row') && focused.dataset.rail === undefined) continue;
            if (across > 0) across = Math.abs((r.top + r.bottom) / 2 - fy);
        } else {
            along = dir === KEY.DOWN ? r.top - from.bottom : from.top - r.bottom;
            // The rail and the page are two columns.
            if ((e.dataset.rail === undefined) !== (focused.dataset.rail === undefined)) continue;
            across = Math.max(0, r.left - from.right, from.left - r.right) + Math.abs((r.left + r.right) / 2 - fx) * 0.1;
            if (inRow && e.parentNode === inRow) continue;
        }
        if (along < -10) continue;
        const s = Math.max(0, along) + across * (level ? 2 : 1.2);
        if (s < score) { score = s; best = e; }
    }
    if (!best) {
        if (dir === KEY.DOWN && root === ui.main && player.now() && focused !== ui.mini) focus(ui.mini);
        return;
    }
    // Into another row: where it was left, unless that's out of the way.
    const into = best.parentNode;
    if (!level && into.classList.contains('row') && into !== inRow && into.last && into.contains(into.last)) best = into.last;
    // Into the rail: the page that's open.
    if (dir === KEY.LEFT && best.dataset.rail && !focused.dataset.rail) best = ui.rail.querySelector('.here') || best;
    focus(best);
}
function first(root) {
    const all = root.querySelectorAll('.f');
    for (let i = 0; i < all.length; i++) if (visible(all[i]) && !all[i].dataset.rail) return all[i];
    return all[0];
}
function button(cls, kids, act) {
    const b = el('div', 'f ' + cls, kids);
    b.act = act;
    b.onclick = function () { focus(b, true); act(); };
    return b;
}

// ---------------------------------------------------------------- playing

const audio = document.createElement('audio');
audio.preload = 'auto';

const player = {
    queue: [], index: -1, more: null, radioOf: null, repeat: kept('repeat', 0), shuffled: false, want: false, info: null, mode: '', failures: 0, ticket: 0, loading: false,
    now: function () { return this.queue[this.index] || null; }
};

// `radio`: carry on with songs like it when the queue ends.
function playList(songs, at, more) {
    if (!songs.length) return toast('Không có bài nào để phát');
    player.queue = songs.slice();
    player.shuffled = false;
    player.more = more || null;
    player.failures = 0;
    playAt(at || 0);
}
function playSong(s) { // a song on its own starts its radio
    playList([s], 0);
    addRadio();
}
function playRadio(list, title) {
    toast('Đang mở ' + (title || 'đài phát') + '…');
    api('radio', { list: list }).then(function (r) { playList(r.songs, 0, { op: 'radio', more: r.more }); }).catch(function (e) { toast(e.message); });
}

function playAt(i) {
    if (!player.queue[i]) return;
    player.index = i;
    player.want = true;
    const s = player.now();
    remember(s);
    drawNow();
    load(s, 0, kept('mode', 'file'));
    if (player.queue.length - i < 4) addMore();
}

function addMore() {
    const m = player.more;
    if (m && m.more) {
        player.more = null;
        api(m.op, m.op === 'playlist' ? { id: m.id, more: m.more } : { more: m.more }).then(function (r) {
            append(r.songs);
            player.more = { op: m.op, id: m.id, more: r.more };
        }).catch(function () { player.more = m; });
    } else if (player.index >= player.queue.length - 1 && player.repeat === 0) addRadio();
}
function addRadio() {
    const s = player.queue[player.queue.length - 1];
    if (!s || player.radioOf === s.id) return;
    player.radioOf = s.id;
    const queue = player.queue;
    api('radio', { id: s.id }).then(function (r) {
        if (player.queue !== queue) return; // something else plays now
        append(r.songs);
        player.more = { op: 'radio', more: r.more };
    }).catch(function () { player.radioOf = null; });
}
function append(songs) {
    const had = {};
    player.queue.forEach(function (s) { had[s.id] = true; });
    songs.forEach(function (s) { if (!had[s.id]) { had[s.id] = true; player.queue.push(s); } });
    drawQueue();
}

// Three ways to play a song's file, the next one when one doesn't work on this TV or
// network: `file` (the TV's own player on the whole file), `mse` (fed piece by piece, as
// YouTube's own page does) and `hls`.
const MODES = ['file', 'mse', 'hls'];
let watchdog = 0;

function load(s, at, mode, tried) {
    const ticket = ++player.ticket;
    tried = tried || [];
    unload();
    player.loading = true;
    player.info = null;
    drawState();
    api('stream', { id: s.id }).then(function (info) {
        if (ticket !== player.ticket) return;
        player.info = info;
        if (info.dur && !s.dur) s.dur = info.dur;
        if (info.cut && info.hls) mode = 'hls';
        else if (mode === 'hls' && !info.hls) mode = 'file';
        player.mode = mode;
        audio.volume = clamp(info.gain || 1, 0.05, 1);
        const failed = function (why) {
            if (ticket !== player.ticket) return;
            clearTimeout(watchdog);
            note(s.title + ' (' + mode + '): ' + why);
            const again = MODES.filter(function (m) { return m !== mode && tried.indexOf(m) < 0 && (m !== 'hls' || info.hls) && (m !== 'mse' || window.MediaSource); });
            if (again.length) return load(s, audio.currentTime || at, again[0], tried.concat(mode));
            cannotPlay(s, why);
        };
        audio.onerror = function () { failed('lỗi ' + (audio.error ? audio.error.code + ' ' + (audio.error.message || '') : '?')); };
        audio.onplaying = function () {
            clearTimeout(watchdog);
            player.loading = false;
            player.failures = 0;
            if (!info.cut && kept('mode', 'file') !== mode) keep('mode', mode); // start with what works
            drawState();
        };
        // Pausing or a slow network isn't a failure; not having started at all is.
        clearTimeout(watchdog);
        watchdog = setTimeout(function check() {
            if (ticket !== player.ticket) return;
            if (!player.want) { watchdog = setTimeout(check, 5000); return; }
            if (audio.readyState < 3) failed('không bắt đầu phát sau 15 giây');
        }, 15000);
        if (mode === 'mse') feed(s, info, at, ticket, failed);
        else {
            audio.src = BASE + '/' + (mode === 'hls' ? 'hls' : 'audio') + '?id=' + encodeURIComponent(s.id);
            if (at > 1) audio.addEventListener('loadedmetadata', function go() { audio.removeEventListener('loadedmetadata', go); audio.currentTime = at; });
        }
        if (player.want) start();
    }).catch(function (e) { if (ticket === player.ticket) cannotPlay(s, e.message); });
}

function cannotPlay(s, why) {
    player.loading = false;
    drawState();
    toast('Không phát được "' + s.title + '": ' + why);
    if (++player.failures >= 4) { player.want = false; return drawState(); }
    const ticket = player.ticket;
    setTimeout(function () { if (ticket === player.ticket && player.want) next(true); }, 1500);
}

function start() {
    const p = audio.play();
    if (p && p.catch) p.catch(function (e) { if (e.name === 'NotAllowedError') { player.want = false; drawState(); } });
}
function unload() {
    audio.onerror = audio.onplaying = null;
    clearTimeout(watchdog);
    feeding = null;
    if (audio.src) { audio.pause(); audio.removeAttribute('src'); audio.load(); }
}

// Media Source: the file's head and index say which bytes hold which second.
let feeding = null;
function bytes(id, from, to) {
    return new Promise(function (ok, no) {
        const x = new XMLHttpRequest();
        x.open('GET', BASE + '/audio?id=' + encodeURIComponent(id));
        x.setRequestHeader('Range', 'bytes=' + from + '-' + to);
        x.responseType = 'arraybuffer';
        x.timeout = 40000;
        x.onload = function () { if (x.status === 206) ok(x.response); else no(new Error('HTTP ' + x.status)); };
        x.onerror = x.ontimeout = function () { no(new Error('không tải được')); };
        x.send();
    });
}
function index(buf) { // the sidx box: [{at, dur, from, to}]
    const v = new DataView(buf);
    let p = 0;
    while (p + 8 <= buf.byteLength) {
        const size = v.getUint32(p);
        if (v.getUint32(p + 4) === 0x73696478) {
            const wide = v.getUint8(p + 8) > 0;
            const scale = v.getUint32(p + 16);
            let q = p + 20;
            let at = wide ? v.getUint32(q) * 4294967296 + v.getUint32(q + 4) : v.getUint32(q);
            let from = p + size + (wide ? v.getUint32(q + 12) : v.getUint32(q + 4));
            q += wide ? 16 : 8;
            const n = v.getUint16(q + 2);
            q += 4;
            const out = [];
            for (let i = 0; i < n; i++, q += 12) {
                const len = v.getUint32(q) & 0x7fffffff;
                const dur = v.getUint32(q + 4);
                out.push({ at: at / scale, dur: dur / scale, from: from, to: from + len - 1 });
                at += dur;
                from += len;
            }
            return { head: p, parts: out };
        }
        if (size < 8) break;
        p += size;
    }
    throw new Error('tệp không có mục lục');
}
function feed(s, info, at, ticket, failed) {
    const ms = new MediaSource();
    const me = feeding = {};
    const alive = function () { return feeding === me && ticket === player.ticket; };
    audio.src = URL.createObjectURL(ms);
    ms.addEventListener('sourceopen', function () {
        URL.revokeObjectURL(audio.src);
        let sb;
        try { sb = ms.addSourceBuffer(info.mime + '; codecs="' + info.codecs + '"'); } catch (e) { return failed('MSE: ' + e.message); }
        const put = function (data) {
            return new Promise(function (ok, no) {
                sb.onupdateend = ok;
                sb.onerror = function () { no(new Error('dữ liệu bị từ chối')); };
                sb.appendBuffer(data);
            });
        };
        bytes(s.id, 0, Math.min(65535, info.size - 1)).then(function (head) {
            const ix = index(head);
            ms.duration = info.dur || ix.parts.reduce(function (t, p) { return t + p.dur; }, 0);
            const done = {};
            let busy = false;
            const step = function () {
                if (!alive() || busy || ms.readyState === 'closed') return;
                const t = audio.currentTime;
                let i = ix.parts.length - 1;
                while (i > 0 && ix.parts[i].at > t) i--;
                while (i < ix.parts.length && done[i]) i++;
                if (i >= ix.parts.length) { if (ms.readyState === 'open' && !sb.updating) ms.endOfStream(); return; }
                if (ix.parts[i].at > t + 60) return;
                let last = i;
                while (last + 1 < ix.parts.length && !done[last + 1] && ix.parts[last + 1].at < ix.parts[i].at + 20) last++;
                busy = true;
                bytes(s.id, ix.parts[i].from, ix.parts[last].to).then(function (d) { return alive() ? put(d) : null; }).then(function () {
                    for (let k = i; k <= last; k++) done[k] = true;
                    busy = false;
                    step();
                }).catch(function (e) { busy = false; if (alive()) failed('MSE: ' + e.message); });
            };
            return put(head.slice(0, ix.head)).then(function () {
                if (!alive()) return;
                if (at > 1) audio.currentTime = at;
                step();
                const every = setInterval(function () { if (alive()) step(); else clearInterval(every); }, 1000);
                audio.onseeking = step;
            });
        }).catch(function (e) { if (alive()) failed('MSE: ' + e.message); });
    });
}

audio.addEventListener('ended', function () {
    if (player.repeat === 2) { audio.currentTime = 0; return start(); }
    next(true);
});
audio.addEventListener('pause', function () { drawState(); });
audio.addEventListener('waiting', function () { if (player.want) { player.loading = true; drawState(); } });
audio.addEventListener('playing', function () { player.loading = false; drawState(); });

function toggle() {
    if (!player.now()) return;
    if (player.want && !audio.paused) { player.want = false; audio.pause(); }
    else {
        player.want = true;
        if (audio.src) start(); else load(player.now(), 0, kept('mode', 'file'));
    }
    drawState();
}
function pause() { if (player.want) toggle(); }
function resume() { if (!player.want) toggle(); }
function next(auto) {
    if (player.index + 1 < player.queue.length) return playAt(player.index + 1);
    if (player.repeat === 1) return playAt(0);
    if (auto) { player.want = false; drawState(); } else toast('Đang là bài cuối');
}
function prev() {
    if (audio.currentTime > 4 || player.index === 0) return seek(0);
    playAt(player.index - 1);
}
function duration() { const s = player.now(); return (isFinite(audio.duration) && audio.duration) || player.info && player.info.dur || s && s.dur || 0; }
let seekTo = null;
let seekTimer = 0;
function seek(t) { audio.currentTime = clamp(t, 0, Math.max(0, duration() - 1)); drawTime(); }
function seekBy(d) { // several presses make one jump
    seekTo = clamp((seekTo === null ? audio.currentTime : seekTo) + d, 0, Math.max(0, duration() - 1));
    drawTime();
    clearTimeout(seekTimer);
    seekTimer = setTimeout(function () { const t = seekTo; seekTo = null; seek(t); }, 450);
}
function shuffle() {
    const rest = player.queue.splice(player.index + 1);
    for (let i = rest.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        const t = rest[i]; rest[i] = rest[j]; rest[j] = t;
    }
    player.queue = player.queue.concat(rest);
    player.shuffled = true;
    toast('Đã trộn ' + rest.length + ' bài tiếp theo');
    drawState();
    drawQueue();
}
function cycleRepeat() {
    player.repeat = (player.repeat + 1) % 3;
    keep('repeat', player.repeat);
    toast(['Không lặp lại', 'Lặp lại danh sách', 'Lặp lại một bài'][player.repeat]);
    drawState();
}
function enqueue(s) {
    if (!player.now()) return playSong(s);
    player.queue.splice(player.index + 1, 0, s);
    toast('Phát tiếp theo: ' + s.title);
    drawQueue();
}

// ---------------------------------------------------------------- what's kept of the listener's

function slim(i) { return { kind: i.kind, id: i.id, title: i.title, sub: i.sub, art: i.art, artists: i.artists, album: i.album, dur: i.dur }; }
function same(i) { return function (o) { return o.id !== i.id; }; }
function liked(s) { return kept('liked', []).some(function (o) { return o.id === s.id; }); }
function like(s) {
    if (!s || s.kind !== 'song') return;
    const had = liked(s);
    const rest = kept('liked', []).filter(same(s));
    keep('liked', had ? rest : [slim(s)].concat(rest).slice(0, 1000));
    toast(had ? 'Đã bỏ thích' : 'Đã thích: ' + s.title);
    drawState();
}
function isSaved(i) { return kept('saved', []).some(function (o) { return o.id === i.id; }); }
function save(i) {
    const had = isSaved(i);
    const rest = kept('saved', []).filter(same(i));
    keep('saved', had ? rest : [slim(i)].concat(rest).slice(0, 200));
    toast(had ? 'Đã bỏ khỏi thư viện' : 'Đã lưu vào thư viện');
}
function remember(s) { keep('recent', [slim(s)].concat(kept('recent', []).filter(same(s))).slice(0, 60)); }

// ---------------------------------------------------------------- pages

const stack = []; // [{open, el, focus}]
let current = null;

function open(i) { // what an item opens
    if (i.kind === 'song') { showPlayer(); return playSong(i); }
    if (i.kind === 'playlist' && /^RD/.test(i.id)) { showPlayer(); return playRadio(i.id, i.title); }
    if (i.kind === 'mood') return go(function (p) { return moodPage(p, i); });
    if (i.kind === 'artist') return go(function (p) { return artistPage(p, i.id); });
    go(function (p) { return listPage(p, i); });
}

// `tab`: the rail's button that opened it, which starts the way back anew.
function go(build, tab) {
    if (tab) { while (stack.length) ui.pages.removeChild(stack.pop().el); if (current) ui.pages.removeChild(current.el); current = null; }
    if (current) { current.focus = focused; current.el.style.display = 'none'; stack.push(current); }
    const page = el('div', 'page');
    current = { el: page, focus: null };
    ui.pages.appendChild(page);
    const me = current;
    // Into the page once it's there, unless the listener has gone elsewhere meanwhile.
    const arrive = function () {
        if (current !== me || layer() !== ui.main || (focused && page.contains(focused))) return;
        if (!focused || focused === tab || !focused.dataset.rail) focus(first(page));
    };
    const draw = function () {
        clear(page).appendChild(el('div', 'loading', el('i')));
        build(page).then(function () {
            const l = page.querySelector('.loading');
            if (l) page.removeChild(l);
            arrive();
        }).catch(function (e) {
            clear(page).appendChild(el('div', 'empty', [el('h2', '', 'Không tải được'), el('p', '', e.message), button('pill', 'Thử lại', draw)]));
            arrive();
        });
    };
    draw();
}
function back() {
    if (ui.player.classList.contains('queue')) { ui.player.classList.remove('queue'); return focus(ui.controls.queue); }
    if (ui.player.classList.contains('open')) return hidePlayer();
    if (stack.length) {
        ui.pages.removeChild(current.el);
        current = stack.pop();
        current.el.style.display = '';
        return focus(current.focus && current.el.contains(current.focus) ? current.focus : first(current.el));
    }
    if (focused && !focused.dataset.rail) return focus(ui.rail.querySelector('.here'));
    askExit();
}
let exitAt = 0;
function askExit() {
    if (Date.now() - exitAt < 3000) { if (TV) tizen.application.getCurrentApplication().exit(); return; }
    exitAt = Date.now();
    toast('Nhấn Quay lại lần nữa để thoát');
}

const KINDS = { album: 'Album', playlist: 'Danh sách phát', artist: 'Nghệ sĩ' };
function card(i) {
    const c = button('card' + (i.kind === 'artist' ? ' round' : ''), [
        cover(i.art, 320), el('b', '', i.title), el('span', '', i.sub || KINDS[i.kind] || '')
    ], function () { open(i); });
    c.item = i;
    return c;
}
function line(s, act, n) { // a song in a list
    const l = button('line', [
        n ? el('em', '', String(n)) : null, cover(s.art, 120), el('div', 'names', [el('b', '', s.title), el('span', '', s.sub || '')]),
        el('time', '', s.dur ? time(s.dur) : '')
    ], act);
    l.item = s;
    return l;
}
function shelf(title, items, rows, act) {
    const row = el('div', 'row' + (rows ? ' lines' : ''));
    items.forEach(function (i, n) {
        if (rows && i.kind === 'song') {
            // Four songs a column, each column a stop of its own is more than a remote needs:
            // songs go sideways one by one, two lines deep.
            row.appendChild(line(i, function () { if (act) act(n); else open(i); }));
        } else row.appendChild(card(i));
    });
    return el('section', '', [el('h2', '', title), row]);
}
function addShelves(page, list) { list.forEach(function (s) { page.appendChild(shelf(s.title, s.items, s.rows)); }); }

function homePage(page) {
    const recent = kept('recent', []);
    return api('home').then(function (h) {
        const chips = el('div', 'row chips');
        h.chips.forEach(function (c) { chips.appendChild(button('pill', c.title, function () { go(function (p) { return chipPage(p, c); }); })); });
        page.appendChild(chips);
        if (recent.length) page.appendChild(shelf('Nghe lại', recent.slice(0, 20)));
        addShelves(page, h.shelves);
        endless(page, h.more);
    });
}
function chipPage(page, chip) {
    return api('home', { params: chip.params }).then(function (h) {
        page.appendChild(el('h1', '', chip.title));
        addShelves(page, h.shelves);
        endless(page, h.more);
    });
}
function endless(page, token) { // more shelves as the end comes near
    let busy = false;
    page.more = function () {
        if (!token || busy) return;
        busy = true;
        api('home', { more: token }).then(function (h) { addShelves(page, h.shelves); token = h.more; busy = false; }).catch(function () { busy = false; });
    };
    page.addEventListener('scroll', function () { if (page.scrollTop + page.clientHeight * 2 > page.scrollHeight) page.more(); });
    page.more();
}

function explorePage(page) {
    return api('explore').then(function (x) {
        page.appendChild(el('h1', '', 'Khám phá'));
        addShelves(page, x.shelves);
        x.moods.forEach(function (g) {
            const row = el('div', 'grid moods');
            g.moods.forEach(function (m) {
                const b = button('mood', m.title, function () { open(m); });
                b.style.borderLeftColor = m.color;
                row.appendChild(b);
            });
            page.appendChild(el('section', '', [el('h2', '', g.title), row]));
        });
    });
}
function moodPage(page, m) {
    return api('mood', { id: m.id }).then(function (x) { page.appendChild(el('h1', '', x.title || m.title)); addShelves(page, x.shelves); });
}

function artistPage(page, id) {
    return api('artist', { id: id }).then(function (a) {
        const songs = a.songs;
        page.appendChild(header(a, [
            songs.length ? button('pill primary', [icon('play'), 'Phát'], function () {
                showPlayer();
                if (a.allSongs) api('playlist', { id: a.allSongs }).then(function (p) { playList(p.songs, 0, { op: 'playlist', id: p.id, more: p.more }); }).catch(function () { playList(songs, 0); });
                else playList(songs, 0);
            }) : null,
            a.mix ? button('pill', [icon('radio'), 'Đài phát'], function () { showPlayer(); playRadio(a.mix, a.title); }) : null,
            saveButton(a)
        ], true));
        if (songs.length) page.appendChild(shelf('Bài hát hàng đầu', songs, true, function (n) { showPlayer(); playList(songs, n); }));
        addShelves(page, a.shelves);
    });
}
function saveButton(i) {
    const b = button('pill', [icon(isSaved(i) ? 'saved' : 'save'), 'Lưu'], function () {
        save(i);
        clear(b);
        b.appendChild(icon(isSaved(i) ? 'saved' : 'save'));
        b.appendChild(document.createTextNode('Lưu'));
    });
    return b;
}
function header(i, buttons, round) {
    return el('header', round ? 'round' : '', [
        cover(i.art, 480, 'big'), el('div', 'about', [el('h1', '', i.title), el('p', '', i.sub || ''), el('div', 'row buttons', buttons)])
    ]);
}
function listPage(page, i) {
    return api(i.kind, { id: i.id }).then(function (c) {
        const songs = c.songs;
        const more = function () { return { op: 'playlist', id: c.id, more: c.more }; };
        page.appendChild(header(c, [
            button('pill primary', [icon('play'), 'Phát'], function () { showPlayer(); playList(songs, 0, more()); }),
            button('pill', [icon('shuffle'), 'Trộn bài'], function () {
                const at = Math.floor(Math.random() * songs.length);
                showPlayer();
                playList([songs[at]].concat(songs.slice(0, at), songs.slice(at + 1)), 0, more());
                shuffle();
            }),
            saveButton(c)
        ]));
        const list = el('div', 'list');
        let n = 0;
        const add = function (some) {
            some.forEach(function (s) {
                const at = n++;
                list.appendChild(line(s, function () { showPlayer(); playList(songs, at, more()); }, at + 1));
            });
        };
        add(songs);
        page.appendChild(list);
        if (!songs.length) page.appendChild(el('p', 'hint', 'Danh sách này chưa có bài nào phát được.'));
        let busy = false;
        const fetchMore = function () {
            if (!c.more || busy) return;
            busy = true;
            api('playlist', { id: c.id, more: c.more }).then(function (m) {
                add(m.songs);
                m.songs.forEach(function (s) { songs.push(s); });
                c.more = m.more;
                busy = false;
            }).catch(function () { busy = false; });
        };
        page.addEventListener('scroll', function () { if (page.scrollTop + page.clientHeight * 2 > page.scrollHeight) fetchMore(); });
    });
}

function searchPage(page) {
    const input = el('input');
    input.type = 'text';
    input.placeholder = 'Tìm bài hát, nghệ sĩ, album';
    const box = button('field', [icon('search'), input], function () { input.focus(); });
    const hints = el('div', 'row chips');
    const results = el('div', 'results');
    let ticket = 0;
    const suggest = function (list) {
        clear(hints);
        list.slice(0, 10).forEach(function (t) { hints.appendChild(button('pill', t, function () { input.value = t; run(); })); });
    };
    const run = function () {
        const q = input.value.trim();
        input.blur();
        if (!q) return;
        const mine = ++ticket;
        keep('searches', [q].concat(kept('searches', []).filter(function (o) { return o !== q; })).slice(0, 10));
        clear(results).appendChild(el('div', 'loading', el('i')));
        focus(box, true);
        api('search', { q: q }).then(function (r) {
            if (mine !== ticket) return;
            clear(results);
            if (r.top) results.appendChild(shelf('Kết quả hàng đầu', [r.top]));
            if (r.songs.length) results.appendChild(shelf('Bài hát', r.songs, true));
            [['Nghệ sĩ', r.artists], ['Album', r.albums], ['Danh sách phát', r.playlists]].forEach(function (g) { if (g[1].length) results.appendChild(shelf(g[0], g[1])); });
            if (!results.firstChild) results.appendChild(el('p', 'hint', 'Không tìm thấy gì cho "' + q + '".'));
            else if (current && current.el === page && layer() === ui.main) focus(first(results));
        }).catch(function (e) { if (mine === ticket) clear(results).appendChild(el('p', 'hint', e.message)); });
    };
    let typing = 0;
    input.oninput = function () {
        clearTimeout(typing);
        typing = setTimeout(function () {
            const q = input.value.trim();
            if (!q) return suggest(kept('searches', []));
            api('suggest', { q: q }).then(function (l) { if (input.value.trim() === q) suggest(l); }).catch(function () {});
        }, 250);
    };
    input.run = run;
    [box, hints, results].forEach(function (e) { page.appendChild(e); });
    suggest(kept('searches', []));
    return Promise.resolve();
}

function libraryPage(page) {
    const likes = kept('liked', []);
    const saved = kept('saved', []);
    const recent = kept('recent', []);
    page.appendChild(el('h1', '', 'Thư viện'));
    const input = el('input');
    input.type = 'text';
    input.placeholder = 'Dán hoặc nhập link / mã danh sách phát YouTube';
    input.run = function () {
        input.blur();
        const t = input.value.trim();
        const m = /[?&]list=([\w-]+)/.exec(t) || /^((?:PL|OL|RD|VL)[\w-]+)$/.exec(t);
        if (!m) return toast('Không thấy mã danh sách phát trong đó');
        open({ kind: 'playlist', id: m[1].replace(/^VL/, ''), title: 'danh sách' });
    };
    page.appendChild(button('field', [icon('queue'), input], function () { input.focus(); }));
    if (likes.length) {
        page.appendChild(shelf('Đã thích (' + likes.length + ')', likes, true, function (n) { showPlayer(); playList(likes, n); }));
    }
    if (saved.length) page.appendChild(shelf('Đã lưu', saved));
    if (recent.length) page.appendChild(shelf('Nghe gần đây', recent));
    if (!likes.length && !saved.length && !recent.length) {
        page.appendChild(el('p', 'hint', 'Bài bạn thích, album và danh sách bạn lưu sẽ nằm ở đây. Khi đang chọn một bài, nhấn nút đỏ trên remote để thích.'));
    }
    return Promise.resolve();
}

function settingsPage(page) {
    return new Promise(function (ok) {
        const x = new XMLHttpRequest();
        x.open('GET', BASE + '/ping');
        x.onload = function () { ok(JSON.parse(x.responseText)); };
        x.onerror = function () { ok({}); };
        x.send();
    }).then(function (v) {
        page.appendChild(el('h1', '', 'Cài đặt'));
        const how = { file: 'Trình phát của TV', mse: 'Từng đoạn (MSE)', hls: 'HLS' };
        const mode = button('pill wide', '', function () {
            const m = MODES[(MODES.indexOf(kept('mode', 'file')) + 1) % MODES.length];
            keep('mode', m);
            label();
        });
        const label = function () { mode.textContent = 'Cách phát: ' + how[kept('mode', 'file')]; };
        label();
        page.appendChild(mode);
        page.appendChild(button('pill wide', 'Xóa lịch sử nghe và tìm kiếm', function () { keep('recent', []); keep('searches', []); toast('Đã xóa'); }));
        let tizenVersion = 'không phải TV';
        if (TV) try { tizenVersion = tizen.systeminfo.getCapability('http://tizen.org/feature/platform.version') + ' / ' + tizen.systeminfo.getCapability('http://tizen.org/system/model_name'); } catch (e) { tizenVersion = e.message; }
        const lines = [
            'NaviMusic TV ' + v.version + ' (' + (v.source === 'GitHub' ? 'tự cập nhật, bản cài ' + v.installed : 'bản đã cài') + ')', String(v.note),
            'Tizen ' + tizenVersion + ', Node ' + v.node, navigator.userAgent, 'Đang phát bằng: ' + (how[player.mode] || 'chưa phát')
        ].concat(errors.length ? errors.slice().reverse() : ['Chưa có lỗi nào']);
        page.appendChild(el('section', 'diag', [el('h2', '', 'Chẩn đoán (chụp phần này khi báo lỗi)')].concat(lines.map(function (l) { return el('p', '', l); }))));
        page.appendChild(el('p', 'hint', 'Lõi viết theo ytm-rs (GPL-3.0). Lời bài hát: Unison (betterlyrics.org), LRCLIB. Phông chữ Inter.'));
    });
}

// ---------------------------------------------------------------- the player's screen

function showPlayer() {
    if (ui.player.classList.contains('open')) return;
    ui.back = focused;
    ui.player.classList.add('open');
    focus(ui.controls.play);
}
function hidePlayer() {
    ui.player.classList.remove('open');
    focus(ui.back && document.contains(ui.back) && visible(ui.back) ? ui.back : first(current.el));
}
function showQueue() {
    ui.player.classList.add('queue');
    drawQueue();
    focus(ui.queue.querySelector('.playing') || first(ui.queue));
}

function drawNow() {
    const s = player.now();
    if (!s) return;
    clear(ui.big).appendChild(cover(s.art, 720));
    ui.title.textContent = s.title;
    ui.by.textContent = s.sub + (s.album ? ' • ' + s.album.name : '');
    clear(ui.backdrop);
    if (s.art) {
        const img = el('img');
        img.onload = function () { img.className = 'on'; };
        img.src = sized(s.art, 60);
        ui.backdrop.appendChild(img);
    }
    clear(ui.mini);
    ui.mini.appendChild(cover(s.art, 120));
    ui.mini.appendChild(el('div', 'names', [el('b', '', s.title), el('span', '', s.sub)]));
    ui.mini.appendChild(ui.miniState = el('i'));
    ui.main.classList.add('playing');
    drawState();
    drawQueue();
    drawTime();
    findLyrics(s);
}
function setIcon(b, name, on) {
    if (b.icon !== name) { clear(b).appendChild(icon(name)); b.icon = name; }
    b.classList.toggle('on', !!on);
}
function drawState() {
    const s = player.now();
    const c = ui.controls;
    setIcon(c.play, player.want ? 'pause' : 'play');
    c.play.classList.toggle('busy', player.loading && player.want);
    setIcon(c.shuffle, 'shuffle', player.shuffled);
    setIcon(c.repeat, player.repeat === 2 ? 'repeat1' : 'repeat', player.repeat > 0);
    setIcon(c.like, s && liked(s) ? 'like' : 'unlike', s && liked(s));
    if (ui.miniState) { clear(ui.miniState).appendChild(icon(player.want ? 'pause' : 'play')); }
    screenOn(player.want);
}
function drawTime() {
    const d = duration();
    const t = seekTo === null ? audio.currentTime : seekTo;
    ui.fill.style.width = (d ? clamp(t / d * 100, 0, 100) : 0) + '%';
    ui.at.textContent = time(t);
    ui.len.textContent = time(d);
}
function drawQueue() {
    if (!ui.player.classList.contains('queue')) return;
    const had = focused && ui.queue.contains(focused) ? focused.item : null;
    clear(ui.queue).appendChild(el('h2', '', 'Tiếp theo'));
    const list = el('div', 'list');
    let keepOn = null;
    // Only the part around the song: a long queue is slow to draw.
    const from = Math.max(0, player.index - 10);
    player.queue.slice(from, from + 90).forEach(function (s, k) {
        const l = line(s, function () { playAt(from + k); });
        if (from + k === player.index) l.classList.add('playing');
        list.appendChild(l);
        if (had && had === s) keepOn = l;
    });
    ui.queue.appendChild(list);
    if (had) focus(keepOn || ui.queue.querySelector('.playing'));
}

let saver = null;
function screenOn(on) { // no screen saver while music plays
    if (!TV || saver === on || typeof webapis === 'undefined') return;
    saver = on;
    try {
        const S = webapis.appcommon.AppCommonScreenSaverState;
        webapis.appcommon.setScreenSaver(on ? S.SCREEN_SAVER_OFF : S.SCREEN_SAVER_ON);
    } catch (e) { note('màn hình chờ: ' + e.message); }
}

// ---------------------------------------------------------------- lyrics

const song = { id: null, lines: [], nodes: [], active: -1, synced: false };

function clock(t) { // "1:02.345", "62.3s"
    if (!t) return NaN;
    return t.replace(/s$/, '').split(':').reduce(function (all, n) { return all * 60 + Number(n); }, 0);
}
function parseLrc(src) {
    const out = [];
    src.split('\n').forEach(function (l) {
        const stamps = l.match(/\[\d+:\d+(?:[.:]\d+)?\]/g);
        if (!stamps) return;
        const rest = l.replace(/\[[^\]]*\]/g, '').trim();
        const words = [];
        const re = /<(\d+:\d+(?:\.\d+)?)>([^<]*)/g;
        let m;
        while ((m = re.exec(rest))) if (m[2]) words.push({ t: clock(m[1]), text: m[2] });
        words.forEach(function (w, i) { w.end = words[i + 1] ? words[i + 1].t : w.t + 0.6; });
        stamps.forEach(function (st) { out.push({ t: clock(st.slice(1, -1).replace(/^(\d+:\d+):/, '$1.')), text: rest.replace(/<[^>]*>/g, '').trim(), words: words }); });
    });
    out.sort(function (a, b) { return a.t - b.t; });
    out.forEach(function (l, i) { l.end = out[i + 1] ? out[i + 1].t : l.t + 8; });
    return out;
}
function parseTtml(src) {
    const doc = new DOMParser().parseFromString(src, 'text/xml');
    const out = [];
    const ps = doc.getElementsByTagNameNS('*', 'p');
    for (let i = 0; i < ps.length; i++) {
        const p = ps[i];
        const words = [];
        const walk = function (n, background) {
            for (let k = n.firstChild; k; k = k.nextSibling) {
                if (k.nodeType === 3) { // the space between two words
                    if (/^\s+$/.test(k.nodeValue) && words.length && !/\s$/.test(words[words.length - 1].text)) words[words.length - 1].text += ' ';
                } else if (k.nodeType === 1) {
                    const role = k.getAttribute('ttm:role') || '';
                    if (/x-(translation|roman)/.test(role)) continue;
                    if (k.getElementsByTagNameNS('*', 'span').length) walk(k, background || role === 'x-bg');
                    else if (k.getAttribute('begin')) words.push({ t: clock(k.getAttribute('begin')), end: clock(k.getAttribute('end')), text: k.textContent });
                }
            }
        };
        walk(p, false);
        const text = words.length ? words.map(function (w) { return w.text; }).join('') : p.textContent.trim();
        const t = clock(p.getAttribute('begin'));
        if (text && !isNaN(t)) out.push({ t: t, end: clock(p.getAttribute('end')) || t + 8, text: text, words: words });
    }
    return out.sort(function (a, b) { return a.t - b.t; });
}

function findLyrics(s) {
    song.id = s.id;
    song.lines = [];
    song.nodes = [];
    song.active = -1;
    clear(ui.lyrics);
    ui.lyrics.scrollTop = 0;
    ui.player.classList.remove('sung');
    const q = { id: s.id, title: s.title, artist: s.sub, album: s.album && s.album.name, dur: s.dur };
    api('lyrics', q).then(function (l) {
        if (!l.unreached) return l;
        // 2018 TVs' Node.js may not know the site's certificate; the page's browser does.
        return new Promise(function (ok) {
            const x = new XMLHttpRequest();
            x.open('GET', 'https://lrclib.net/api/search?track_name=' + encodeURIComponent(s.title) + '&artist_name=' + encodeURIComponent((s.sub || '').split(',')[0]));
            x.timeout = 8000;
            x.onload = function () {
                let hits = [];
                try { hits = JSON.parse(x.responseText); } catch (e) { /* none */ }
                const h = hits.filter(function (o) { return o.syncedLyrics && (!s.dur || Math.abs(o.duration - s.dur) <= 3); })[0];
                ok(h ? { format: 'lrc', text: h.syncedLyrics, source: 'LRCLIB' } : l);
            };
            x.onerror = x.ontimeout = function () { ok(l); };
            x.send();
        });
    }).then(function (l) {
        if (song.id !== s.id || !l.text) return;
        const lines = l.format === 'ttml' ? parseTtml(l.text) : l.format === 'lrc' ? parseLrc(l.text) : [];
        song.synced = lines.length > 0;
        song.lines = song.synced ? withBreaks(lines) : l.text.split('\n').map(function (t) { return { text: t, words: [] }; });
        const box = document.createDocumentFragment();
        song.nodes = song.lines.map(function (line) {
            const p = el('p', line.pause ? 'pause' : '');
            if (line.pause) [0, 1, 2].forEach(function () { p.appendChild(el('u')); });
            else if (line.words.length) line.words.forEach(function (w) { p.appendChild(w.node = el('span', '', w.text)); });
            else p.textContent = line.text || ' ';
            box.appendChild(p);
            return p;
        });
        box.appendChild(el('small', '', 'Lời: ' + l.source));
        ui.lyrics.className = 'lyrics' + (song.synced ? ' synced' : '');
        ui.lyrics.appendChild(box);
        ui.player.classList.add('sung');
    }).catch(function () { /* the screen stays without lyrics */ });
}
function withBreaks(lines) { // three dots for long stretches without singing
    const out = [];
    let at = 0;
    lines.forEach(function (l) {
        if (!l.text) return;
        if (l.t - at > 6) out.push({ t: at, end: l.t, pause: true, words: [], text: '' });
        out.push(l);
        at = Math.max(at, l.end);
    });
    return out;
}

function drawLyrics() {
    if (!song.synced || !ui.player.classList.contains('open')) return;
    const t = audio.currentTime + 0.12; // ahead a little, as ytm-rs does
    let i = song.lines.length - 1;
    while (i >= 0 && song.lines[i].t > t) i--;
    if (i !== song.active) {
        if (song.nodes[song.active]) {
            song.nodes[song.active].classList.remove('now');
            song.lines[song.active].words.forEach(function (w) { w.node.style.backgroundPosition = ''; w.node.className = ''; });
        }
        song.active = i;
        const n = song.nodes[Math.max(0, i)];
        if (i >= 0) n.classList.add('now');
        glide(ui.lyrics, n.offsetTop - ui.lyrics.clientHeight * 0.37);
    }
    const l = song.lines[i];
    if (!l) return;
    l.words.forEach(function (w) {
        const p = clamp((t - w.t) / Math.max(0.08, w.end - w.t), 0, 1);
        const step = Math.round(p * 40);
        if (w.step === step && w.node.style.backgroundPosition) return;
        w.step = step;
        w.node.style.backgroundPosition = (100 - step * 2.5) + '% 0';
        w.node.className = p > 0 ? 'sung' : '';
    });
    if (l.pause) {
        const k = song.nodes[i].children;
        for (let n = 0; n < 3; n++) k[n].style.opacity = 0.25 + 0.75 * clamp((t - l.t) / (l.end - l.t) * 3 - n, 0, 1);
    }
}
let gliding = 0;
function glide(box, to) { // ytm-rs's scroll: quick, then settling
    const from = box.scrollTop;
    const id = ++gliding;
    const began = performance.now();
    to = Math.max(0, to);
    (function step(now) {
        if (id !== gliding) return;
        const p = clamp((now - began) / 750, 0, 1);
        box.scrollTop = from + (to - from) * (1 - Math.pow(1 - p, 4));
        if (p < 1) requestAnimationFrame(step);
    })(began);
}

function frame() {
    drawLyrics();
    requestAnimationFrame(frame);
}
setInterval(function () { if (player.want) drawTime(); }, 250);
// Nothing stays on the very same pixels for hours.
let drift = 0;
setInterval(function () {
    drift = (drift + 1) % 4;
    ui.shift.style.transform = 'translate(' + [0, 10, 10, 0][drift] + 'px,' + [0, 0, 8, 8][drift] + 'px)';
}, 60000);

// ---------------------------------------------------------------- the remote's keys

document.addEventListener('keydown', function (e) {
    const k = e.keyCode;
    const field = document.activeElement && document.activeElement.tagName === 'INPUT' ? document.activeElement : null;
    if (field) {
        if (k === KEY.ENTER || k === KEY.IME_DONE) { e.preventDefault(); return field.run(); }
        if (k === KEY.IME_CANCEL || k === KEY.BACK || k === KEY.ESC || k === KEY.UP || k === KEY.DOWN) {
            e.preventDefault();
            field.blur();
            if (k === KEY.UP || k === KEY.DOWN) move(k);
        }
        return;
    }
    const full = ui.player.classList.contains('open') && !ui.player.classList.contains('queue');
    switch (k) {
        case KEY.LEFT: case KEY.RIGHT:
            if (full && focused === ui.bar) { seekBy(k === KEY.LEFT ? -10 : 10); break; }
            move(k); break;
        case KEY.UP: case KEY.DOWN: move(k); break;
        case KEY.ENTER: if (focused && focused.act) focused.act(); break;
        case KEY.BACK: case KEY.ESC: back(); break;
        case KEY.PLAY: resume(); break;
        case KEY.PAUSE: pause(); break;
        case KEY.PLAYPAUSE: case 32: toggle(); break;
        case KEY.STOP: pause(); seek(0); break;
        case KEY.NEXT: next(); break;
        case KEY.PREV: prev(); break;
        case KEY.FF: seekBy(10); break;
        case KEY.RW: seekBy(-10); break;
        case KEY.RED: like(focused && focused.item && layer() !== ui.player ? focused.item : player.now()); break;
        case KEY.GREEN: if (focused && focused.item && focused.item.kind === 'song') enqueue(focused.item); break;
        case KEY.YELLOW: if (player.now()) { showPlayer(); if (ui.player.classList.contains('queue')) back(); else showQueue(); } break;
        case KEY.BLUE: if (player.now()) { if (ui.player.classList.contains('open')) { ui.player.classList.remove('queue'); hidePlayer(); } else showPlayer(); } break;
        default: return;
    }
    e.preventDefault();
});

// ---------------------------------------------------------------- the frame around it all

const ui = {};
function build() {
    const app = document.getElementById('app');
    const tabs = [['home', 'Trang chủ', homePage], ['search', 'Tìm kiếm', searchPage], ['explore', 'Khám phá', explorePage], ['library', 'Thư viện', libraryPage], ['settings', 'Cài đặt', settingsPage]];
    ui.rail = el('nav', 'rail', [el('strong', '', 'NaviMusic')]);
    tabs.forEach(function (t) {
        const b = button('tab', [icon(t[0]), t[1]], function () {
            const old = ui.rail.querySelector('.here');
            if (old) old.classList.remove('here');
            b.classList.add('here');
            go(t[2], b);
        });
        b.dataset.rail = '1';
        ui.rail.appendChild(b);
        if (!ui.start) ui.start = b;
    });
    ui.pages = el('div', 'pages');
    ui.mini = button('mini', [], showPlayer);
    ui.main = el('div', 'main', [ui.rail, ui.pages, ui.mini, el('div', 'legend', [
        el('div', '', [el('s', 'r'), 'Thích']), el('div', '', [el('s', 'g'), 'Phát tiếp theo']),
        el('div', '', [el('s', 'y'), 'Danh sách chờ']), el('div', '', [el('s', 'b'), 'Đang phát'])
    ])]);

    ui.backdrop = el('div', 'backdrop');
    ui.big = el('div', 'bigcover');
    ui.title = el('h1');
    ui.by = el('p');
    ui.lyrics = el('div', 'lyrics');
    ui.queue = el('div', 'queuepane page');
    ui.at = el('time');
    ui.len = el('time');
    ui.fill = el('i');
    ui.bar = button('bar', ui.fill, toggle);
    const c = ui.controls = {
        shuffle: button('ctl', [], shuffle), prev: button('ctl', [], prev), play: button('ctl play', [], toggle), next: button('ctl', [], function () { next(); }),
        repeat: button('ctl', [], cycleRepeat), like: button('ctl', [], function () { like(player.now()); }), queue: button('ctl', [], showQueue)
    };
    setIcon(c.prev, 'prev'); setIcon(c.next, 'next'); setIcon(c.queue, 'queue');
    ui.shift = el('div', 'shift', [
        el('div', 'left', [ui.big, ui.title, ui.by]), ui.lyrics, ui.queue,
        el('div', 'foot', [
            el('div', 'progress', [ui.at, ui.bar, ui.len]),
            el('div', 'row controls', [c.like, c.shuffle, c.prev, c.play, c.next, c.repeat, c.queue])
        ])
    ]);
    ui.player = el('div', 'player', [ui.backdrop, ui.shift]);
    ui.toast = el('div', 'toast');
    [ui.main, ui.player, ui.toast].forEach(function (e) { app.appendChild(e); });
    drawState();
    focus(ui.start);
    ui.start.act();

    if (TV) {
        ['MediaPlay', 'MediaPause', 'MediaPlayPause', 'MediaStop', 'MediaFastForward', 'MediaRewind', 'MediaTrackNext', 'MediaTrackPrevious',
            'ColorF0Red', 'ColorF1Green', 'ColorF2Yellow', 'ColorF3Blue'].forEach(function (k) {
            try { tizen.tvinputdevice.registerKey(k); } catch (e) { note('phím ' + k + ': ' + e.message); }
        });
    }
    // Back from another app: the TV stopped the sound itself.
    document.addEventListener('visibilitychange', function () { if (!document.hidden && player.want && audio.paused && audio.src) start(); });
    requestAnimationFrame(frame);
    window.NM.ready();
    window.NM.test = { player: player, audio: audio, song: song, parseTtml: parseTtml, parseLrc: parseLrc, index: index, focused: function () { return focused; }, errors: errors };
}

if (!window.NM.started) { window.NM.started = true; build(); }
})();
