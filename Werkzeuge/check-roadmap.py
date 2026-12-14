#!/usr/bin/env python3
"""Checks ROADMAP.md: one table (ID | Priority | Area | Item | Status) and a "Last reviewed" date.

Usage: Werkzeuge/check-roadmap.py [path]     (default: ROADMAP.md at the repo root)
Rules: IDs are SP-nnn and unique (a new item takes the next free number and goes where its priority puts it, so IDs need not ascend); priority 1 to 7; area from AREAS; status from STATUSES; no links, URLs or
line breaks inside cells; rows sorted by priority with finished items last inside their priority group.
The website page is rendered from the same file by Website-ds/kit/tools/build-hub.py.
"""
import datetime, pathlib, re, sys

HEADER = ["ID", "Priority", "Area", "Item", "Status"]
AREAS = ("Playback", "Subtitles", "Reliability", "Home", "Library", "Settings", "Languages", "Seerr", "Admin", "Apple",
         "Apple TV", "Android", "Android TV", "Mac", "Windows", "Linux", "Desktop", "Distribution", "Community")
STATUSES = ("planned", "in progress", "done")
ID_RE = re.compile(r"^SP-(\d{3})$")
# An optional hour ("2026-12-11 02:00 UTC"): the hourly roadmap job stamps it while work happens.
REVIEWED_RE = re.compile(r"^Last reviewed: (\d{4})-(\d{2})-(\d{2})(?: \d{2}:\d{2} UTC)?\s*$", re.M)
BAD_CELL = re.compile(r"\]\(|https?://|<br|\n", re.I)


def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


def parse(text):
    """([row dicts], [problems]). A row: id, priority, area, item, status, line."""
    rows, problems, table = [], [], [(n, l) for n, l in enumerate(text.split("\n"), 1) if l.startswith("|")]
    if not table:
        return rows, ["no table found"]
    first = table[0][0]
    for k, (n, _) in enumerate(table):
        if n != first + k:
            problems.append(f"line {n}: the table must be one block; a second table or a break starts here")
            break
    if cells(table[0][1]) != HEADER:
        problems.append(f"line {first}: header must be {' | '.join(HEADER)}")
    if len(table) < 2 or not set("".join(cells(table[1][1]))) <= set("-: "):
        problems.append(f"line {first + 1}: the delimiter row is missing")
    for n, line in table[2:]:
        c = cells(line)
        if len(c) != 5:
            problems.append(f"line {n}: {len(c)} cells (a '|' inside a cell?), need 5")
            continue
        for x in c:
            if BAD_CELL.search(x):
                problems.append(f"line {n}: no links or line breaks inside cells: {x[:40]!r}")
        rows.append({"id": c[0], "priority": c[1], "area": c[2], "item": c[3], "status": c[4], "line": n})
    return rows, problems


def check(text):
    rows, problems = parse(text)
    seen, last_key = set(), (0, 0)
    for r in rows:
        n, rid = r["line"], r["id"]
        m = ID_RE.match(rid)
        if not m:
            problems.append(f"line {n}: bad ID {rid!r} (SP-nnn)")
        else:
            num = int(m.group(1))
            if rid in seen:
                problems.append(f"line {n}: duplicate ID {rid}")
            seen.add(rid)
        if not (r["priority"].isdigit() and 1 <= int(r["priority"]) <= 7):
            problems.append(f"line {n}: priority {r['priority']!r} is not 1 to 7")
            continue
        if r["area"] not in AREAS:
            problems.append(f"line {n}: area {r['area']!r} is not in the fixed set")
        if r["status"] not in STATUSES:
            problems.append(f"line {n}: status {r['status']!r} must be one of {', '.join(STATUSES)}")
        if not r["item"]:
            problems.append(f"line {n}: empty item")
        key = (int(r["priority"]), r["status"] == "done")
        if key < last_key:
            problems.append(f"line {n}: {rid} breaks the order (sorted by priority, finished items last in their group)")
        last_key = max(last_key, key)
    m = REVIEWED_RE.search(text)
    if not m:
        problems.append('missing line "Last reviewed: YYYY-MM-DD"')
    else:
        try:
            datetime.date(*map(int, m.groups()))
        except ValueError:
            problems.append(f"Last reviewed: {m.group(0).strip()!r} is not a real date")
    return problems


def main():
    path = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parent.parent / "ROADMAP.md")
    problems = check(path.read_text(encoding="utf-8"))
    for p in problems:
        print(f"{path.name}: {p}")
    rows = parse(path.read_text(encoding="utf-8"))[0]
    print(f"== roadmap {'FAILED' if problems else 'ok'} ({len(rows)} items)")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
