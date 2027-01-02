"""Settle the merge conflicts that have one safe answer, in files merged with diff3 markers:
- both sides only added lines where there were none: keep both (NaviMusic's, then ytm-rs's);
- only the package version line differs: keep NaviMusic's;
- one line NaviMusic renamed (its brand name, not in the base) that ytm-rs also changed
  (e.g. its own rebrand): keep NaviMusic's;
- one line where NaviMusic only inserted a `crate::nav::` switch and ytm-rs changed a later
  part of it: ytm-rs's line with the switch inserted at the same place;
- NaviMusic only put `crate::nav::X && ` in front of conditions and ytm-rs rewrote the block
  around them: ytm-rs's block with each guard put back in front of the same first condition;
- NaviMusic only added `.filter(.. crate::nav:: ..)` calls before the ` {` of a line that
  ytm-rs also changed (e.g. its filter list): ytm-rs's line with NaviMusic's calls added;
- NaviMusic added lines above a one-line `let x = T { field: expr, .. };` and `|| y` /
  `&& y` to some of its fields, and ytm-rs spread that statement over several lines:
  ytm-rs's statement with NaviMusic's lines above it and the same additions on its fields.
Exits 1 and leaves the file as it was if any other conflict remains.
With --ours (the workflow's last resort, only released if it builds and passes the tests):
first "replay": take ytm-rs's side and put NaviMusic's own changes (base -> HEAD) on it
again (added lines after the same neighbour, added words, the DOWNLOADS switch around a
list, counts moved by the same amount). If a change cannot be placed, the file's other
conflicting parts keep NaviMusic's side."""
import difflib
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


GUARD = re.compile(r"crate::nav::\w+ && ")


def reguard(ours, base, theirs):
    """theirs (lines) with NaviMusic's `crate::nav::X && ` guards put back, when those
    are its only changes and each one has exactly one place to go; else None."""
    if len(ours) != len(base) or ours == base:
        return None
    out = list(theirs)
    for o, b in zip(ours, base):
        if o == b:
            continue
        m = GUARD.search(o)
        if not m or o[: m.start()] + o[m.end() :] != b:
            return None
        head = o[: m.start()].strip()  # e.g. "} else if"
        first = re.split(r" && | \{", o[m.end() :])[0]  # e.g. "!tracks.is_empty()"
        want = re.compile(r"(\s*" + re.escape(head) + " )" + re.escape(first) + r"(?= && | \{$)")
        at = [(i, w) for i, l in enumerate(out) if "||" not in l and (w := want.match(l))]
        if not head or len(at) != 1:
            return None
        i, w = at[0]
        out[i] = out[i][: w.end(1)] + m.group() + out[i][w.end(1) :]
    return out


def rechain(ours, base, theirs):
    """theirs (lines) with NaviMusic's added method calls put back, when its only changes
    are `.calls(.. crate::nav:: ..)` inserted before a line's final ` {` and ytm-rs's line
    in the same place starts the same iterator chain; else None."""
    if not len(ours) == len(base) == len(theirs) or ours == base:
        return None
    out = list(theirs)
    for i, (o, b) in enumerate(zip(ours, base)):
        if o == b:
            continue
        stem = b[:-2]
        if not (b.endswith(" {") and o.startswith(stem) and o.endswith(" {")):
            return None
        added = o[len(stem) : -2]
        head, call, _ = b.partition(".filter(")
        if not (added.startswith(".") and "crate::nav::" in added and call and out[i].startswith(head) and out[i].endswith(" {")):
            return None
        out[i] = out[i][:-2] + added + " {"
    return out


STRUCT = re.compile(r"(\s*let (\w+) = [\w:]+ \{) (.*) \};$")


def refield(ours, base, theirs):
    """theirs (lines) with NaviMusic's additions to a struct literal put back, or None."""
    if len(base) != 1 or not ours:
        return None
    b, o = STRUCT.match(base[0]), STRUCT.match(ours[-1])
    if not b or not o or b.group(1) != o.group(1):
        return None
    fields = lambda m: [f.partition(": ")[::2] for f in m.group(3).split(", ")]
    old, new = fields(b), fields(o)
    if [k for k, _ in old] != [k for k, _ in new]:
        return None
    added = {k: n[len(v) :] for (k, v), (_, n) in zip(old, new) if v != n}
    if any(not n.startswith(v) for (_, v), (_, n) in zip(old, new)) or not all(a.startswith((" || ", " && ")) for a in added.values()):
        return None
    start = [i for i, l in enumerate(theirs) if l.startswith(f"{b.group(1)}")]
    if len(start) != 1:
        return None
    at = start[0]
    out = list(theirs)
    left = dict(added)
    for i in range(at + 1, len(out)):
        if out[i].strip() == "};":
            break
        m = re.match(r"(\s*(\w+): )(.*),$", out[i])
        if m and m.group(2) in left:
            expr, extra = m.group(3), left.pop(m.group(2))
            if extra.startswith(" && ") and "||" in expr:
                expr = f"({expr})"
            out[i] = f"{m.group(1)}{expr}{extra},"
    if left:
        return None
    return out[:at] + ours[:-1] + out[at:]


NUM = re.compile(r"\b\d+\b")
TOKEN = re.compile(r"\w+|\s+|[^\w\s]")
SWITCH = re.compile(r"if (crate::nav::\w+) \{ &\[([^\]]*)\] \} else \{ &\[([^\]]*)\] \}")
LIST = re.compile(r"&\[([^\]]*)\]")


class Unplaced(Exception):
    pass


def shape(line):
    return NUM.sub("#", line)


def find(old, among):
    """Where ytm-rs's version of the line `old` is in `among`: the same line, else the one
    line clearly most like it (with the same "keys" when it has any), else None."""
    if old in among:
        return among.index(old)
    keys = re.findall(r'"[^"]+"', old)
    scored = sorted(
        ((difflib.SequenceMatcher(None, old, l).ratio(), i) for i, l in enumerate(among) if all(k in l for k in keys)),
        reverse=True,
    )
    if not scored or scored[0][0] < 0.6 or (len(scored) > 1 and scored[1][0] == scored[0][0]):
        return None
    return scored[0][1]


def change_line(old, new, target):
    """target (ytm-rs's version of old) with the change old -> new made to it."""
    if target == old:
        return new
    if shape(old) == shape(new):  # a count: move theirs by as much
        deltas = [int(n) - int(o) for o, n in zip(NUM.findall(old), NUM.findall(new))]
        if len(NUM.findall(target)) != len(deltas):
            return target  # ytm-rs now computes the count itself
        it = iter(deltas)
        return NUM.sub(lambda m: str(int(m.group()) + next(it)), target)
    switch = SWITCH.search(new)
    if switch and len(LIST.findall(target)) == 1:
        flag, on, off = switch.groups()
        items = lambda s: [x.strip() for x in s.split(",") if x.strip()]
        gone = set(items(on)) - set(items(off))
        theirs = items(LIST.search(target).group(1))
        if not gone & set(theirs):
            return target
        return LIST.sub(lambda m: f"if {flag} {{ &[{', '.join(theirs)}] }} else {{ &[{', '.join(x for x in theirs if x not in gone)}] }}", target)
    a, b = TOKEN.findall(old), TOKEN.findall(new)
    out = target
    for op, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if op == "equal":
            continue
        if op != "insert":
            raise Unplaced(new)
        before, ins = "".join(a[max(0, i1 - 3):i1]), "".join(b[j1:j2])
        if ins in out:
            continue
        if not before or out.count(before) != 1:
            raise Unplaced(new)
        out = out.replace(before, before + ins)
    return out


def replay(text):
    """The whole file rebuilt from ytm-rs's side plus NaviMusic's changes; raises Unplaced."""
    inserts = []  # (anchor line, lines to add after it), placed once every part is in
    changes = []  # (old, new) of lines ytm-rs moved out of the conflicting part

    def part(m):
        ours, base, theirs = (g.splitlines() for g in m.groups())
        guarded = reguard(ours, base, theirs) or rechain(ours, base, theirs) or refield(ours, base, theirs)
        if guarded is not None:
            return "".join(l + "\n" for l in guarded)
        out = list(theirs)
        for op, i1, i2, j1, j2 in difflib.SequenceMatcher(None, base, ours, autojunk=False).get_opcodes():
            if op == "equal":
                continue
            old, new = base[i1:i2], ours[j1:j2]
            paired = min(len(old), len(new))
            for o, n in zip(old[:paired], new[:paired]):
                k = next((i for i, l in enumerate(out) if shape(l) == shape(o)), None)
                k = find(o, out) if k is None else k
                if k is None:
                    changes.append((o, n))
                else:
                    out[k] = change_line(o, n, out[k])
            if len(old) > paired:  # NaviMusic removed lines
                out = [l for l in out if l not in old[paired:]]
            if len(new) > paired:
                at = j1 + paired
                before = ours[at - 1] if at else m.string[: m.start()].rstrip("\n").rsplit("\n", 1)[-1]
                inserts.append((before, new[paired:]))
        return "".join(l + "\n" for l in out)

    lines = pat.sub(part, text).split("\n")
    for o, n in changes:
        k = find(o, lines)
        if k is None:
            raise Unplaced(n)
        lines[k] = change_line(o, n, lines[k])
    for anchor, added in inserts:
        added = [l for l in added if l.strip()]
        at = [i for i, l in enumerate(lines) if l == anchor]
        if not added or (at and lines[at[0] + 1 : at[0] + 1 + len(added)] == added):
            continue
        if len(at) != 1 or not anchor.strip():
            raise Unplaced(added[0])
        lines[at[0] + 1 : at[0] + 1] = added
    return "\n".join(lines)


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
        o, b, t = ours.splitlines(), base.splitlines(), theirs.splitlines()
        guarded = reguard(o, b, t) or rechain(o, b, t) or refield(o, b, t)
        if guarded is not None:
            return "".join(l + "\n" for l in guarded)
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

    if FALLBACK:
        try:
            out = replay(text)
            if "<<<<<<< " not in out:
                open(path, "w", encoding="utf-8").write(out)
                print(f"{path}: gan lai thay doi NaviMusic len code ytm-rs", file=sys.stderr)
                return True
        except Unplaced as e:
            print(f"{path}: khong gan lai duoc: {e}", file=sys.stderr)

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
