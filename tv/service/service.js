// NaviMusic TV's background part: a small server on the TV itself (127.0.0.1 only) that the
// app's page talks to. It hands out the newest app.js, app.css and core.js: at start it asks
// the project's GitHub release for newer ones and keeps them in memory, so the app updates
// without being installed again. Without network, or if anything about them is wrong, the
// ones in the package are used.
// Plain ES5: 2018 TVs run Node.js 4.
'use strict';

var http = require('http');
var crypto = require('crypto');
var fs = require('fs');
var path = require('path');
var urls = require('url');

var PORT = 8931;
var RELEASE = 'https://github.com/gosu821/NaviMusic-Desktop-/releases/download/tv/';
var NAMES = { 'app.js': '../js/app.js', 'app.css': '../css/app.css', 'core.js': 'core.js' };

var bundled = read('../version.json') || '{"version":"0.0.0","shell":1}';
var shell = JSON.parse(bundled).shell; // what a downloaded part may expect of this file
var state = { version: JSON.parse(bundled).version, source: 'package', note: '' };
var files = {}; // downloaded texts, by name
var core = require('./core.js');
var updated = false;
var waiters = [];
var server = null;

function read(name) {
    try { return fs.readFileSync(path.join(__dirname, name), 'utf8'); } catch (e) { return ''; }
}

function newer(a, b) {
    var x = a.split('.').map(Number);
    var y = b.split('.').map(Number);
    for (var i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
    return false;
}

function settle(note) {
    if (updated) return;
    state.note = note;
    updated = true;
    waiters.forEach(function (f) { f(); });
    waiters = [];
}

function update() {
    setTimeout(function () { settle('Kiểm tra cập nhật quá lâu, dùng bản đã cài'); }, 9000);
    get('version.json', function (err, body) {
        if (err) return settle('Không kiểm tra được cập nhật: ' + err.message);
        var v;
        try { v = JSON.parse(body); } catch (e) { return settle('version.json hỏng'); }
        if (!newer(String(v.version), state.version)) return settle('Đang là bản mới nhất');
        if (v.shell !== shell) return settle('Có bản ' + v.version + ', cần cài lại app');
        var got = {};
        var left = Object.keys(NAMES);
        next();
        function next() {
            var name = left.shift();
            if (!name) return use(v.version, got);
            get(name, function (err, body) {
                if (err) return settle('Tải ' + name + ' lỗi: ' + err.message);
                if (crypto.createHash('sha256').update(body).digest('hex') !== v.sha256[name]) return settle('Tệp ' + name + ' không khớp, dùng bản đã cài');
                got[name] = body.toString('utf8');
                next();
            });
        }
    });
}

function use(version, got) {
    if (updated) return; // too late: the page is already running the other ones
    try {
        var m = { exports: {} };
        new Function('require', 'module', 'exports', got['core.js'])(require, m, m.exports);
        if (typeof m.exports.handle !== 'function') throw new Error('core.js thiếu handle');
        core = m.exports;
        files = got;
        state.version = version;
        state.source = 'GitHub';
        settle('Đã cập nhật lên ' + version);
    } catch (e) {
        settle('Bản mới lỗi, dùng bản đã cài: ' + e.message);
    }
}

function get(name, done) {
    core.request({ url: RELEASE + name, timeout: 8000 }, function (err, res) {
        if (!err && res.status !== 200) err = new Error('HTTP ' + res.status);
        done(err, err ? null : res.body);
    });
}

function answer(req, res) {
    var u = urls.parse(req.url);
    var name = u.pathname.slice(1);
    if (name === 'ping') {
        return send(res, 'application/json', JSON.stringify({ app: 'navimusic-tv', shell: shell, installed: JSON.parse(bundled).version, version: state.version, source: state.source, note: state.note, node: process.version }));
    }
    if (name === 'quit') { // the app was updated on the TV: let its own new service take the port
        send(res, 'text/plain', 'bye');
        return setTimeout(function () { server.close(); process.exit(0); }, 200);
    }
    if (NAMES[name]) {
        var give = function () { send(res, name === 'app.css' ? 'text/css' : 'application/javascript', files[name] || read(NAMES[name])); };
        return updated ? give() : waiters.push(give);
    }
    if (core.handle(req, res)) return;
    res.writeHead(404, { 'Access-Control-Allow-Origin': '*' });
    res.end();
}

function send(res, type, body) {
    res.writeHead(200, { 'Content-Type': type + '; charset=utf-8', 'Access-Control-Allow-Origin': '*', 'Cache-Control': 'no-store' });
    res.end(body);
}

function start() {
    if (server) return;
    server = http.createServer(function (req, res) {
        try { answer(req, res); } catch (e) {
            console.error(e.stack);
            try { res.writeHead(500, { 'Access-Control-Allow-Origin': '*' }); res.end(JSON.stringify({ error: e.message })); } catch (e2) { /* already answered */ }
        }
    });
    server.on('error', function (e) { console.error('server: ' + e.message); });
    server.listen(process.env.NM_PORT || PORT, '127.0.0.1');
    if (process.env.NM_NO_UPDATE) settle('Không kiểm tra cập nhật'); else update();
}

process.on('uncaughtException', function (e) { console.error(e.stack || e); });

// The TV calls these.
module.exports.onStart = start;
module.exports.onRequest = function () { start(); };
module.exports.onExit = function () { if (server) server.close(); };

if (require.main === module) start(); // on a computer: node service.js
