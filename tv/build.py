"""Pack NaviMusic TV: dist/NaviMusicTV.wgt, plus the files an installed app updates itself from
(version.json with their hashes, app.js, app.css, core.js). The .wgt is unsigned: a TV only
takes packages signed for it, which the installer (Apps2Samsung) does."""
import hashlib
import json
import pathlib
import shutil
import zipfile

here = pathlib.Path(__file__).parent
dist = here / "dist"
shutil.rmtree(dist, ignore_errors=True)
dist.mkdir()
version = json.loads((here / "version.json").read_text())
live = {"app.js": here / "js/app.js", "app.css": here / "css/app.css", "core.js": here / "service/core.js"}
for name, src in live.items():
    shutil.copy(src, dist / name)
version["sha256"] = {name: hashlib.sha256(src.read_bytes()).hexdigest() for name, src in live.items()}
(dist / "version.json").write_text(json.dumps(version))

files = ["index.html", "icon.png", "version.json", "js/app.js", "css/app.css", "service/service.js", "service/core.js"]
files += sorted(p.relative_to(here).as_posix() for p in (here / "fonts").iterdir())
with zipfile.ZipFile(dist / "NaviMusicTV.wgt", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("config.xml", (here / "config.xml").read_text(encoding="utf-8").replace("@VERSION@", version["version"]))
    for f in files:
        z.write(here / f, f)
    z.write(here.parent / "LICENSE", "LICENSE")
print("dist/NaviMusicTV.wgt", version["version"], (dist / "NaviMusicTV.wgt").stat().st_size // 1024, "KB")
