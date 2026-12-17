"""Resolve merge conflicts in Cargo.toml where the only clash is the package version line:
NaviMusic keeps its own version. Exits 1 (leaves the file) if any other hunk conflicts."""
import re
import sys

path = sys.argv[1]
text = open(path, encoding="utf-8").read()
pat = re.compile(r"<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", re.S)
ok = True


def pick(m):
    global ok
    ours, theirs = m.group(1), m.group(2)
    only_version = all(re.fullmatch(r'version = "[^"]*"', l.strip()) for l in (ours + theirs).splitlines() if l.strip())
    if only_version:
        return ours
    ok = False
    return m.group(0)


out = pat.sub(pick, text)
if not ok:
    sys.exit(1)
open(path, "w", encoding="utf-8").write(out)
