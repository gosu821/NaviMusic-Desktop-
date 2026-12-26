"""Drives the app in Chromium with the keys of a remote, against test/fake.js.
   python3 test/ui.py [folder for screenshots]"""
import http.server
import pathlib
import subprocess
import sys
import tempfile
import threading
import time
import functools

from playwright.sync_api import sync_playwright

tv = pathlib.Path(__file__).resolve().parent.parent
shots = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp())
shots.mkdir(exist_ok=True)
song = shots / "song.mp4"
if not song.exists():
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "anoisesrc=d=180:a=0.05", "-c:a", "aac", "-b:a", "128k", "-frag_duration", "5000000", "-movflags", "+dash+global_sidx", str(song)], check=True)
service = subprocess.Popen(["node", "--no-deprecation", str(tv / "test/fake.js"), str(song)])
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(tv))
handler.log_message = lambda *a: None
web = http.server.ThreadingHTTPServer(("127.0.0.1", 8960), handler)
threading.Thread(target=web.serve_forever, daemon=True).start()
failed = []


def check(name, ok, got=""):
    print(("ok   " if ok else "FAIL ") + name, got)
    if not ok:
        failed.append(name)


try:
    with sync_playwright() as p:
        b = p.chromium.launch(args=["--autoplay-policy=no-user-gesture-required"])
        page = b.new_page(viewport={"width": 1920, "height": 1080})
        page.on("pageerror", lambda e: check("page error", False, e))
        page.goto("http://127.0.0.1:8960/index.html")
        js = page.evaluate

        def key(code, n=1, wait=0.25):
            for _ in range(n):
                js("c => { const e = new Event('keydown', {bubbles: true, cancelable: true}); e.keyCode = c; (document.activeElement || document).dispatchEvent(e); }", code)
                time.sleep(wait)

        L, U, R, D, OK, BACK = 37, 38, 39, 40, 13, 10009
        at = lambda: js("() => { const f = NM.test.focused(); return f.className + '|' + f.textContent.slice(0, 60); }")
        shot = lambda n: (time.sleep(0.9), page.screenshot(path=str(shots / (n + ".png"))))

        page.wait_for_selector(".card", timeout=15000)
        time.sleep(0.3)
        check("starts in Home's page", "pill" in at(), at())
        shot("1-home")
        key(D)
        check("down reaches songs", "line" in at(), at())
        key(R, 2)
        third = at()
        check("right moves along the row", "Có Chàng Trai" in third, third)
        key(D)
        key(U)
        check("the row is where it was left", at() == third, at())
        key(D, 3)
        check("rows below", "card round" in at(), at())
        shot("2-artists")
        key(D)
        check("more shelves loaded", "card" in at() and "round" not in at(), at())
        key(U, 6)
        key(R)
        key(L, 6)
        check("left returns to the rail", "tab" in at(), at())

        # a song from Home, its radio, lyrics
        key(R); key(D); key(OK)
        page.wait_for_function("NM.test.player.queue.length > 20 && NM.test.audio.currentTime > 1", timeout=20000)
        check("plays with the TV's player", js("NM.test.player.mode") == "file", js("NM.test.player.mode"))
        check("louder song turned down", abs(js("NM.test.audio.volume") - 0.501) < 0.01, js("NM.test.audio.volume"))
        time.sleep(2.5)
        shot("3-player")
        check("lyrics word by word", js("NM.test.song.synced && document.querySelectorAll('.now span').length") == 7, js("document.querySelectorAll('.now span').length"))
        js("NM.test.audio.currentTime = 24")
        time.sleep(1.2)
        shot("4-break")
        check("dots in a break", js("!!document.querySelector('.lyrics .pause.now')"))
        key(U)
        check("up reaches the seek bar", "bar" in at(), at())
        t0 = js("NM.test.audio.currentTime")
        key(R, 3, 0.1)
        time.sleep(1)
        t1 = js("NM.test.audio.currentTime")
        check("seeks 30 s", 29 < t1 - t0 < 33, f"{t0:.1f} -> {t1:.1f}")
        key(405)
        check("yellow opens the queue on the song", "playing" in at(), at())
        shot("5-queue")
        key(D); key(OK)
        time.sleep(1.5)
        check("a queued song plays", js("NM.test.player.index") == 1, js("NM.test.player.index"))
        key(BACK)
        key(19)
        check("pause", js("NM.test.audio.paused"))
        key(415)
        time.sleep(0.5)
        check("play", not js("NM.test.audio.paused"))
        key(403)
        check("red likes", js("JSON.parse(localStorage['nm.liked']).length") == 1)
        key(BACK)
        check("back leaves the player", not js("!!document.querySelector('.player.open')"), at())
        shot("6-mini")

        # fed piece by piece, and seeking in it
        js("localStorage['nm.mode'] = '\"mse\"'")
        key(10233)
        page.wait_for_function("NM.test.player.mode === 'mse' && NM.test.audio.currentTime > 0.5 && !NM.test.audio.paused", timeout=20000)
        js("NM.test.audio.currentTime = 120")
        time.sleep(2.5)
        check("plays piece by piece, seeks", 121 < js("NM.test.audio.currentTime") < 124, js("NM.test.audio.currentTime"))
        js("NM.test.audio.currentTime = 178.5")
        n = js("NM.test.player.index")
        time.sleep(4)
        check("the next song follows", js("NM.test.player.index") == n + 1, f"{n} -> {js('NM.test.player.index')}")
        # HLS has nothing here: the next way is tried by itself, and remembered
        js("localStorage['nm.mode'] = '\"hls\"'")
        key(10233)
        page.wait_for_function("NM.test.player.mode === 'file' && NM.test.audio.currentTime > 0.5", timeout=30000)
        check("another way to play is found", js("localStorage['nm.mode']") == '"file"', js("localStorage['nm.mode']"))

        # the other pages
        key(BACK); key(D); key(OK)
        page.wait_for_selector(".field")
        page.focus("input")
        page.keyboard.type("son tung")
        time.sleep(1)
        check("suggestions", js("document.querySelectorAll('.chips .pill').length") >= 2)
        key(65376)
        page.wait_for_selector(".results .line")
        time.sleep(0.4)
        check("results take the focus", "line" in at(), at())
        shot("7-search")
        key(BACK)
        check("back goes to the rail", "tab here" in at(), at())
        key(D); key(OK)
        page.wait_for_selector(".mood")
        time.sleep(0.4)
        check("a tab opens into its page", "card" in at(), at())
        shot("8-explore")
        key(OK)
        page.wait_for_selector("header")
        time.sleep(0.4)
        shot("8b-album")
        key(BACK)
        check("back returns to where it was opened", "card" in at(), at())
        key(BACK); key(U, 2); key(OK)
        page.wait_for_selector(".chips")
        time.sleep(0.6)
        key(D, 3)
        check("on a playlist's card", "Tuyển tập" in at(), at())
        key(OK)
        page.wait_for_selector("header")
        time.sleep(0.5)
        check("a playlist opens on Play", "primary" in at(), at())
        shot("9-playlist")
        key(D, 99, 0.02)
        time.sleep(1)
        check("a long list goes on", js("document.querySelectorAll('.pages .list .line').length") == 130, js("document.querySelectorAll('.pages .list .line').length"))
        key(D, 3)
        shot("10-list")
        js("NM.test.player.queue = []")
        key(BACK)
        check("back returns to the card", "card" in at(), at())
        key(BACK)
        check("back to the rail", "tab" in at(), at())
        key(D, 3); key(OK)
        page.wait_for_selector("text=Đã thích")
        shot("11-library")
        key(BACK); key(D); key(OK)
        page.wait_for_selector(".diag")
        shot("12-settings")
        print("notes:", js("NM.test.errors"))
        b.close()
finally:
    service.kill()
print(f"{len(failed)} failed" if failed else "all ok", shots)
sys.exit(bool(failed))
