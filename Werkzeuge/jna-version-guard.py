#!/usr/bin/env python3
"""Refuses a JNA version below 5.18.1 in the Android Gradle files.

Cause (u9-c1): JNA 5.17.0 sorts the one cached Structure field list in place without a lock (jna#1686). Two threads using a
UniFFI result structure for the first time at once corrupt it, and the app dies at launch with "Structure.getFieldOrder() ...
do not match declared field names". Fixed in 5.18.1; 5.19.0 has an old-Android regression (jna#1730), so use 5.19.1 or newer.

  Werkzeuge/jna-version-guard.py        exit 0 = fine, exit 1 = a JNA pin is too old (or none found)
"""
import pathlib, re, sys

MIN = (5, 18, 1)
BAD = {(5, 19, 0)}
root = pathlib.Path(__file__).resolve().parent.parent / "Android"
pins = []
for f in sorted(root.rglob("*.gradle.kts")) + sorted(root.rglob("*.toml")):
    if "/build/" in str(f):
        continue
    for n, line in enumerate(f.read_text().splitlines(), 1):
        for m in re.finditer(r"net\.java\.dev\.jna:jna[^\"']*?:(\d+)\.(\d+)\.(\d+)", line):
            pins.append((f, n, tuple(int(x) for x in m.groups())))
        if f.suffix == ".toml" and re.match(r"\s*jna\s*=", line):
            m = re.search(r"(\d+)\.(\d+)\.(\d+)", line)
            if m:
                pins.append((f, n, tuple(int(x) for x in m.groups())))
if not pins:
    print("jna-version-guard: no JNA pin found under Android/ (did the dependency move?)"); sys.exit(1)
bad = [(f, n, v) for f, n, v in pins if v < MIN or v in BAD]
for f, n, v in bad:
    print(f"jna-version-guard: {f.relative_to(root.parent)}:{n} pins JNA {'.'.join(map(str, v))}; use 5.19.1 or newer (never below 5.18.1, not 5.19.0)")
sys.exit(1 if bad else 0)
