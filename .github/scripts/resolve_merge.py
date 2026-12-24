"""Settle the merge conflicts that have one safe answer, in files merged with diff3 markers:
- both sides only added lines where there were none: keep both (NaviMusic's, then ytm-rs's);
- only the package version line differs: keep NaviMusic's;
- one line NaviMusic renamed (its brand name, not in the base) that ytm-rs also changed
  (e.g. its own rebrand): keep NaviMusic's;
- one line where NaviMusic only inserted a `crate::nav::` switch and ytm-rs changed a later
  part of it: ytm-rs's line with the switch inserted at the same place.
Exits 1 and leaves the file as it was if any other conflict remains.
With --ours (the workflow's last resort, only released if it builds and passes the tests),
any other conflicting part keeps NaviMusic's side; the rest of ytm-rs's changes still come in."""
import re
import sys

pat = re.compile(r"<<<<<<< [^\n]*\n(.*?)\|\|\|\|\|\|\| [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", re.S)


def lines(s):
    return [l for l in s.splitlines() if l.strip()]


def reinsert(ours, base, theirs):
    """theirs with NaviMusic's single insertion into base applied to it, or None."""
    i = 0
    while i < len(base) and ours[i : i + 1] == base[i]:
        i += 1
    ins = ours[i : i + len(ours) - len(base)]
    if "crate::nav::" not in ins or ours != base[:i] + ins + base[i:]:
        return None
    return theirs[:i] + ins + theirs[i:] if theirs[: i + 1] == base[: i + 1] else None


def settle(path):
    text = open(path, encoding="utf-8").read()
    ok = True

    def pick(m):
        nonlocal ok
        ours, base, theirs = m.group(1), m.group(2), m.group(3)
        if not lines(base):
            return ours + theirs
        if all(re.fullmatch(r'version = "[^"]*"', l.strip()) for l in lines(ours) + lines(base) + lines(theirs)):
            return ours
        if len(lines(ours)) == 1 and len(lines(base)) == 1 and "NaviMusic" in ours and "NaviMusic" not in base:
            return ours
        if len(lines(ours)) == 1 and len(lines(base)) == 1 and len(lines(theirs)) == 1:
            merged = reinsert(ours, base, theirs)
            if merged is not None:
                return merged
        if FALLBACK:
            print(f"{path}: giu phan NaviMusic", file=sys.stderr)
            return ours
        ok = False
        return m.group(0)

    out = pat.sub(pick, text)
    if ok and "<<<<<<< " not in out:
        open(path, "w", encoding="utf-8").write(out)
        return True
    return False


FALLBACK = "--ours" in sys.argv[1:]
bad = [p for p in sys.argv[1:] if p != "--ours" and not settle(p)]
if bad:
    print("\n".join(bad))
    sys.exit(1)
