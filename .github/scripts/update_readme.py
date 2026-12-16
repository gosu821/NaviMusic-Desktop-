#!/usr/bin/env python3
"""Rewrite the "latest version" block in README.md from the newest git commit whose subject starts with vX.Y.

Only the text between <!-- CHANGELOG:START --> and <!-- CHANGELOG:END --> is replaced.
Exit code 0 always; prints "changed" when README.md was modified.
"""
import re
import subprocess
import sys

START, END = "<!-- CHANGELOG:START -->", "<!-- CHANGELOG:END -->"
VER = re.compile(r"^(v\d+(?:\.\d+){1,3}):?\s*(.*)$")


def main(path="README.md", limit=1):   # chi ghi ban moi nhat
    log = subprocess.run(["git", "log", "--format=%ad\t%s", "--date=short"],
                         capture_output=True, text=True, check=True).stdout.splitlines()
    seen, rows = set(), []
    for line in log:
        date, _, subj = line.partition("\t")
        m = VER.match(subj.strip())
        if not m or m.group(1) in seen:
            continue
        seen.add(m.group(1))
        rows.append(f"- **{m.group(1)}** ({date}): {m.group(2).strip()}")
        if len(rows) >= limit:
            break
    text = open(path, encoding="utf-8").read()
    if START not in text or END not in text:
        print("no markers", file=sys.stderr)
        return
    head, rest = text.split(START, 1)
    _, tail = rest.split(END, 1)
    body = "\n".join(rows) if rows else "- (chua co)"
    new = f"{head}{START}\n{body}\n{END}{tail}"
    if new != text:
        open(path, "w", encoding="utf-8").write(new)
        print("changed")


if __name__ == "__main__":
    main()
