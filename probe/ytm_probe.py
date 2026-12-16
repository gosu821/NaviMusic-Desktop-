# Dumps YouTube Music InnerTube responses for parser fixtures. Run in CI only.
import json, os, re, sys, urllib.request

OUT = sys.argv[1] if len(sys.argv) > 1 else "out"
os.makedirs(OUT, exist_ok=True)
UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36"

def get(url):
    r = urllib.request.Request(url, headers={"User-Agent": UA, "Accept-Language": "vi"})
    return urllib.request.urlopen(r, timeout=30).read().decode("utf-8", "replace")

page = get("https://music.youtube.com/")
m = re.search(r'"INNERTUBE_CLIENT_VERSION":"([^"]+)"', page)
ver = m.group(1) if m else "1.20261006.10.00"
k = re.search(r'"INNERTUBE_API_KEY":"([^"]+)"', page)
open(f"{OUT}/meta.txt", "w").write(f"clientVersion={ver}\napiKey={'yes' if k else 'no'}\n")
print("clientVersion", ver)

def post(ep, body, name):
    body = dict(body)
    body["context"] = {"client": {"clientName": "WEB_REMIX", "clientVersion": ver, "hl": "vi", "gl": "VN"}}
    r = urllib.request.Request(f"https://music.youtube.com/youtubei/v1/{ep}?prettyPrint=false",
        data=json.dumps(body).encode(), headers={"User-Agent": UA, "Content-Type": "application/json",
        "Origin": "https://music.youtube.com", "Referer": "https://music.youtube.com/"})
    try:
        txt = urllib.request.urlopen(r, timeout=30).read().decode("utf-8")
    except Exception as e:
        print("FAIL", name, e); return {}
    open(f"{OUT}/{name}.json", "w", encoding="utf-8").write(txt)
    print("ok", name, len(txt))
    return json.loads(txt)

def walk(o, key):
    if isinstance(o, dict):
        for kk, v in o.items():
            if kk == key: yield v
            yield from walk(v, key)
    elif isinstance(o, list):
        for v in o: yield from walk(v, key)

home = post("browse", {"browseId": "FEmusic_home"}, "home")
for c in list(walk(home, "continuation"))[:1]:
    post("browse", {"continuation": c}, "home_cont")
explore = post("browse", {"browseId": "FEmusic_explore"}, "explore")
post("browse", {"browseId": "FEmusic_charts"}, "charts")
post("browse", {"browseId": "FEmusic_new_releases"}, "new_releases")
post("browse", {"browseId": "FEmusic_moods_and_genres"}, "moods")
post("music/get_search_suggestions", {"input": "son tung"}, "suggest")
s = post("search", {"query": "Son Tung MTP"}, "search_all")
post("search", {"query": "Paris in the Rain", "params": "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D"}, "search_songs")
# filtered searches via the "show all" params found in the unfiltered result
pars = {}
for be in walk(s, "searchEndpoint"):
    if isinstance(be, dict) and be.get("params"): pars[be["params"]] = 1
for i, p in enumerate(list(pars)[:6]):
    post("search", {"query": "Son Tung MTP", "params": p}, f"search_f{i}")
ids = {"album": None, "artist": None, "playlist": None}
for be in walk(s, "browseEndpoint"):
    if not isinstance(be, dict): continue
    pt = json.dumps(be)
    bid = be.get("browseId", "")
    if "MUSIC_PAGE_TYPE_ALBUM" in pt and not ids["album"]: ids["album"] = bid
    if "MUSIC_PAGE_TYPE_ARTIST" in pt and not ids["artist"]: ids["artist"] = bid
    if "MUSIC_PAGE_TYPE_PLAYLIST" in pt and not ids["playlist"]: ids["playlist"] = bid
print(ids)
for kk, v in ids.items():
    if v: post("browse", {"browseId": v}, kk)
vid = None
for we in walk(s, "watchEndpoint"):
    if isinstance(we, dict) and we.get("videoId"): vid = we["videoId"]; break
print("vid", vid)
nx = post("next", {"videoId": vid, "isAudioOnly": True}, "next")
post("next", {"videoId": vid, "playlistId": "RDAMVM" + vid, "isAudioOnly": True}, "next_radio")
for be in walk(nx, "browseEndpoint"):
    if isinstance(be, dict) and str(be.get("browseId", "")).startswith("MPLYt"):
        post("browse", {"browseId": be["browseId"]}, "lyrics"); break
for be in walk(nx, "browseEndpoint"):
    if isinstance(be, dict) and str(be.get("browseId", "")).startswith("MPTRt"):
        post("browse", {"browseId": be["browseId"]}, "related"); break
# first mood/genre page
for be in walk(post("browse", {"browseId": "FEmusic_moods_and_genres"}, "moods2"), "browseEndpoint"):
    if isinstance(be, dict) and be.get("params"):
        post("browse", {"browseId": be["browseId"], "params": be["params"]}, "mood_page"); break
open(f"{OUT}/vid.txt", "w").write(vid or "")
