#!/usr/bin/env python3
"""The one check before a pull request: design rules, texts, component list, contributor guide. `./dev check` runs it.

    python3 scripts/contribute/check.py             only what is new; exit 1 when something has to change
    python3 scripts/contribute/check.py FILE ...    the same for some files
    python3 scripts/contribute/check.py --known     also list the findings that were there before

Needs Python 3.9 or newer and nothing else; it reads files, builds nothing and never uses the network.
Findings that existed before are listed in check-known.json, so only new ones fail. Do not add yours there:
fix the line, or, when the raw value is right, explain it on the line itself:  // design: allow <reason>
Maintainers refresh the list with --write-known.
"""
import argparse
import hashlib
import json
import os
import re
import shlex
import subprocess
import sys
from collections import Counter

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CONFIG = os.path.join(HERE, "check.json")
KNOWN = os.path.join(HERE, "check-known.json")
LANGUAGE = {".swift": "swift", ".kt": "kotlin", ".rs": "rust", ".css": "css", ".html": "html", ".js": "js", ".ts": "js",
            ".svelte": "svelte"}
STOP = {"swift": r"^\s*#Preview|PreviewProvider", "kotlin": r"^\s*@Preview", "rust": r"^\s*#\[cfg\((all\()?test"}


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8", errors="replace") as f:
        return f.read()


def git(*args):
    try:
        run = subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True, encoding="utf-8")
    except OSError:
        return None
    return run.stdout if run.returncode == 0 else None


def all_files():
    """Tracked and new files, with forward slashes. Falls back to the file system in a source archive without git."""
    out = git("ls-files", "-co", "--exclude-standard")
    if out is not None:
        return sorted({f for f in out.splitlines() if os.path.isfile(os.path.join(ROOT, f))})
    found = []
    for folder, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in (".git", "target", "build", "node_modules", ".build")]
        found += [os.path.relpath(os.path.join(folder, f), ROOT).replace(os.sep, "/") for f in files]
    return sorted(found)


# ---- tokens -------------------------------------------------------------------------------------------------------

class Tokens:
    """Value -> names, read from the generated token file of each language."""

    def __init__(self, config):
        self.names = {}  # (language, kind, value) -> [spelling]
        for source in config.get("tokens", []):
            path = source["file"]
            if not os.path.isfile(os.path.join(ROOT, path)):
                continue
            groups = []
            for line in read(path).splitlines():
                opened = re.match(r"\s*(?:public |pub )?(?:enum|object|mod) (\w+)", line)
                if opened:
                    groups.append(opened.group(1))
                elif re.match(r"\s*\}\s*$", line) and groups:
                    groups.pop()
                for kind, pattern in source["patterns"].items():
                    hit = re.search(pattern, line)
                    if not hit:
                        continue
                    where = ".".join(groups)
                    if kind != "color" and not re.search(source.get("groups", {}).get(kind, ""), where + "." + hit.group(1)):
                        continue
                    if source.get("skip") and re.search(source["skip"], where + "." + hit.group(1)):
                        continue
                    spelling = source["spelling"].format(group=where, name=hit.group(1))
                    self.add(source["language"], kind, self.value(kind, hit), spelling)

    @staticmethod
    def value(kind, hit):
        if kind != "color":
            return round(float(hit.group(2)), 3)
        text = hit.group(2).lower().replace("0x", "").replace("#", "")
        if len(text) == 8:  # rrggbbaa
            return text[:6], round(int(text[6:], 16) / 255, 2)
        alpha = hit.group(3) if hit.re.groups > 2 and hit.group(3) else "1"
        return text, round(float(alpha), 2)

    def add(self, language, kind, value, spelling):
        names = self.names.setdefault((language, kind, value), [])
        if spelling not in names:
            names.append(spelling)

    def hint(self, language, kind, value):
        names = self.names.get((language, kind, value), [])
        return " or ".join(names[:3])

    def nearest(self, language, kind, value):
        """The token names just below and above a number that has no name itself."""
        have = sorted(v for (lang, k, v) in self.names if (lang, k) == (language, kind))
        some = [v for v in have if v < value][-1:] + [v for v in have if v > value][:1]
        return ", ".join("%s (%g)" % (self.names[language, kind, v][0], v) for v in some)


def number(text):
    try:
        return round(float(text), 3)
    except (TypeError, ValueError):
        return None


def color(text):
    """(rrggbb, alpha) of the ways a color is typed by hand, or None."""
    m = re.search(r"0x([0-9A-Fa-f]{8})\b", text)
    if m:  # Kotlin: aarrggbb
        return m.group(1)[2:].lower(), round(int(m.group(1)[:2], 16) / 255, 2)
    m = re.search(r"(?:0x|#)([0-9A-Fa-f]{6})\b", text)
    if m:
        return m.group(1).lower(), 1.0
    m = re.search(r"\(\s*(?:red:\s*)?([\d.]+)\s*,\s*(?:green:\s*)?([\d.]+)\s*,\s*(?:blue:\s*)?([\d.]+)\s*(?:,\s*(?:opacity:\s*|alpha:\s*)?([\d.]+)\s*)?\)", text)
    if m:
        parts = [float(p) for p in m.groups()[:3]]
        if max(parts) <= 1.0:
            parts = [p * 255 for p in parts]
        return "".join("%02x" % min(255, round(p)) for p in parts), round(float(m.group(4) or 1), 2)
    return None


# ---- texts --------------------------------------------------------------------------------------------------------

class Texts:
    """The text keys of translations/<language>/*.json."""

    def __init__(self, config):
        self.config = config.get("texts") or {}
        self.keys = set()
        folder = os.path.join(ROOT, self.config.get("folder", ""))
        if self.config and os.path.isdir(folder):
            for name in sorted(os.listdir(folder)):
                if name.endswith(".json"):
                    self.keys |= {self.plain(k) for k in json.loads(read(self.config["folder"] + "/" + name))}

    @staticmethod
    def plain(key):
        """Placeholders are written differently per language (%@, %s, %lld, %1$d): compare them as one."""
        key = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m.group(1), 16)), key)
        return re.sub(r"%(?:\d+\$)?(?:@|s|d|lld|\.\d+f)", "%", key)

    def missing(self, language, line):
        """Keys used on this line that no text file has."""
        out = []
        for pattern in self.config.get("used", {}).get(language, []):
            for hit in re.finditer(pattern, line):
                raw = hit.group(1)
                if "\\(" in raw or re.search(r"\$[{a-zA-Z]", raw):
                    continue  # an interpolated key; the full text check of the build covers it
                key = raw.replace('\\"', '"').replace("\\n", "\n").replace("\\\\", "\\")
                if re.search(r"[^\W\d_]{2}", key) and self.plain(key) not in self.keys:
                    out.append(key)
        return out


# ---- scan ---------------------------------------------------------------------------------------------------------

def fingerprint(rule, text):
    return hashlib.sha1((rule + "\0" + " ".join(text.split())).encode("utf-8")).hexdigest()[:12]


def in_scope(path, config):
    if not any(re.search(p, path) for p in config["scan"]):
        return False
    return not any(re.search(p, path) for p in config.get("skip", []))


def scan(path, config, tokens, texts):
    """[(line number, rule, message, line)] of one file."""
    language = LANGUAGE.get(os.path.splitext(path)[1])
    if not language:
        return []
    lines = read(path).splitlines()
    rules = [r for r in config["rules"] if r["language"] == language
             and not any(re.search(p, path) for p in r.get("not_in", []))
             and (not r.get("only_in") or any(re.search(p, path) for p in r["only_in"]))]
    found, comment = [], False
    allow = config.get("allow", ["design: allow"])
    for at, line in enumerate(lines):
        if STOP.get(language) and re.search(STOP[language], line):
            if language != "rust" or re.search(r"\bmod \w+ *\{", " ".join(lines[at:at + 4])):
                break
        bare = line.strip()
        if comment or bare.startswith("/*"):
            comment = "*/" not in bare
            continue
        if not bare or bare.startswith(("//", "* ")):
            continue
        code = re.sub(r"(?<![:\"'])//.*$", "", line)
        if any(a in line or (at and a in lines[at - 1]) for a in allow):
            continue
        for rule in rules:
            hit = re.search(rule["find"], code)
            if not hit or (rule.get("unless") and re.search(rule["unless"], code)):
                continue
            message, kind = rule["say"], rule.get("token")
            if kind:
                value = color(code[hit.start():]) if kind == "color" else number(next((g for g in hit.groups() if g), None))
                name = tokens.hint(language, kind, value) if value is not None else ""
                shown = ("#%s at %d %%" % (value[0].upper(), round(value[1] * 100)) if kind == "color" else "%g" % value) if value is not None else ""
                if name:
                    message = "%s has a name here: use %s." % (shown, name)
                elif shown:
                    near = tokens.nearest(language, kind, value) if kind != "color" else ""
                    message = "%s: no token has this value. %s%s" % (shown, rule["say"], near and " Nearest: %s." % near)
            found.append((at + 1, rule["id"], message, bare))
        for key in texts.missing(language, code):
            found.append((at + 1, "text-key", 'The text "%s" is in no text file. %s' % (key[:60], texts.config["say"]), bare))
    return found


def rule_check(files, config, show_known):
    tokens, texts = Tokens(config), Texts(config)
    everything = {f: scan(f, config, tokens, texts) for f in files if in_scope(f, config)}
    known = Counter(json.loads(open(KNOWN, encoding="utf-8").read())) if os.path.isfile(KNOWN) else Counter()
    # A line that is already in the checked-in version is spent first, so the message points at the line you wrote.
    changed = changed_lines()
    rows = [(f, *row) for f, rows in everything.items() for row in rows]
    rows.sort(key=lambda r: (r[1] in changed.get(r[0], ()), r[0], r[1]))
    new, old = [], []
    for row in rows:
        print_ = fingerprint(row[2], row[4])
        if known[print_] > 0:
            known[print_] -= 1
            old.append(row)
        else:
            new.append(row)
    for title, some in (("known", old if show_known else []), ("", sorted(new))):
        for path, at, rule, message, text in some:
            print("%s%s:%d  [%s]\n    %s\n    %s" % (title and title + "  ", path, at, rule, text[:110], message))
    return rows, new


def changed_lines():
    """Lines that differ from the last commit: {file: {line numbers}}."""
    out, path, lines = git("diff", "HEAD", "--unified=0", "--no-color", "--no-ext-diff") or "", None, {}
    for line in out.splitlines():
        if line.startswith("+++ "):
            path = line[6:] if line.startswith("+++ b/") else None
        elif line.startswith("@@") and path:
            m = re.search(r"\+(\d+)(?:,(\d+))?", line)
            start, count = int(m.group(1)), int(m.group(2) or 1)
            lines.setdefault(path, set()).update(range(start, start + count))
    return lines


# ---- the guide itself ---------------------------------------------------------------------------------------------

def guide_check(config):
    """START.md, DESIGN.md and the skills: every path they name exists, every skill can be found."""
    problems, guide = [], config["guide"]
    pages = [p for p in guide["pages"] if os.path.isfile(os.path.join(ROOT, p))]
    problems += ["%s is missing" % p for p in guide["pages"] if p not in pages]
    folder = os.path.join(ROOT, ".agents", "skills")
    names = sorted(n for n in os.listdir(folder) if os.path.isdir(os.path.join(folder, n))) if os.path.isdir(folder) else []
    for name in names:
        page = ".agents/skills/%s/SKILL.md" % name
        if not os.path.isfile(os.path.join(ROOT, page)):
            problems.append("%s is missing" % page)
            continue
        head = re.match(r"---\n(.*?)\n---\n", read(page).replace("\r\n", "\n"), re.S)
        said = re.search(r"^name: *(.+)$", head.group(1), re.M) if head else None
        about = re.search(r"^description: *(.+)$", head.group(1), re.M) if head else None
        if not said or said.group(1).strip() != name:
            problems.append("%s: the name in the head must be %s" % (page, name))
        if not about or not 20 <= len(about.group(1)) <= 1024:
            problems.append("%s: the description must have 20 to 1024 characters" % page)
        for sub, _, files in os.walk(os.path.join(folder, name)):
            pages += [os.path.relpath(os.path.join(sub, f), ROOT).replace(os.sep, "/") for f in files if f.endswith(".md")]
    roots = tuple(guide["roots"])
    for page in pages:
        text = re.sub(r"`[^`\n]*`", "", read(page))
        for link in re.findall(r"\]\(([^)#\s]+)", text) + re.findall(r"\b(?:src|srcset|href)=\"([^\"#\s]+)", text):
            if not re.match(r"[a-z]+:|<", link) and not os.path.exists(os.path.join(ROOT, os.path.dirname(page), link)):
                problems.append("%s links to %s, which does not exist" % (page, link))
        for quoted in re.findall(r"`([^`\n]+)`", read(page)) + re.findall(r"\]\(([^)#\s]+)", read(page)):
            for word in quoted.split():
                path = word.strip("\"'(),;:").split("#")[0]
                if not path.startswith(roots) or re.search(r"[*<>{}$|…]", path) or path in guide.get("made", []):
                    continue
                if any(path.startswith(m + "/") for m in guide.get("made", [])):
                    continue
                here = os.path.join(ROOT, os.path.dirname(page), path)
                if not os.path.exists(os.path.join(ROOT, path)) and not os.path.exists(here):
                    problems.append("%s names %s, which does not exist" % (page, path))
    return sorted(set(problems))


def changed_files():
    """What differs from the main branch, new files too."""
    base = next((b for b in ("upstream/main", "origin/main", "main") if git("rev-parse", "--verify", "-q", b)), None)
    start = (git("merge-base", "HEAD", base) or "").strip() if base else ""
    names = set((git("diff", "--name-only", start or "HEAD") or "").splitlines())
    return sorted(names | set((git("ls-files", "-o", "--exclude-standard") or "").splitlines()))


def steps(config, names):
    """([{"run": command, "in": folder, "only": what it needs}], [what to look at]) for some changed files."""
    tests, look = [], []
    for area in config.get("next", []):
        for hit in filter(None, (re.search(area["files"], n) for n in names)):
            for command in area.get("test", []):
                step = {"run": shlex.split(command.format(*hit.groups())), "in": area.get("in", "."), "only": area.get("only")}
                if step not in tests:
                    tests.append(step)
            look += [l for l in area.get("look", []) if l not in look]
    return tests, look


def main():
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("files", nargs="*")
    ask.add_argument("--known", action="store_true", help="also list the findings that were there before")
    ask.add_argument("--write-known", action="store_true", help="maintainers: refresh check-known.json")
    args = ask.parse_args()
    with open(CONFIG, encoding="utf-8") as f:
        config = json.load(f)
    files = [os.path.relpath(os.path.abspath(f), ROOT).replace(os.sep, "/") for f in args.files] or all_files()
    if args.write_known:
        tokens, texts = Tokens(config), Texts(config)
        prints = Counter(fingerprint(r[1], r[3]) for f in files if in_scope(f, config) for r in scan(f, config, tokens, texts))
        with open(KNOWN, "w", encoding="utf-8", newline="\n") as f:
            json.dump(dict(sorted(prints.items())), f, indent=0)
            f.write("\n")
        print("%d known findings written." % sum(prints.values()))
        return 0
    # The other checks run beside the rules, so the whole thing takes as long as the slowest part.
    beside = {} if args.files else {name: subprocess.Popen(
        [sys.executable, *command], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        for name, command in config.get("also", {}).items()}
    rows, new = rule_check(files, config, args.known)
    print("design and texts: %s (%d older findings are known and do not count)" % ("%d new finding(s)" % len(new) if new else "ok", len(rows) - len(new)))
    bad = bool(new)
    if not args.files:
        for name, run in beside.items():
            said = run.communicate()[0].decode("utf-8", "replace").strip()
            print("%s: %s" % (name, "ok" if run.returncode == 0 else "failed\n" + said))
            bad |= run.returncode != 0
        problems = guide_check(config)
        print("contributor guide: %s" % ("ok" if not problems else "\n  " + "\n  ".join(problems)))
        bad |= bool(problems)
    if bad:
        print("\nPlease fix the lines above. DESIGN.md explains the rules, COMPONENTS.md lists the shared components.")
    return 1 if bad else 0


if __name__ == "__main__":
    try:
        code = main()
        sys.stdout.flush()
        sys.exit(code)
    except BrokenPipeError:  # the reader has seen enough, as in `| head`: end quietly, but never as green
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
        sys.exit(141)
