#!/usr/bin/env python3
"""Write COMPONENTS.md, the catalogue of shared interface components, from the source code.

  python3 scripts/contribute/components.py              write the catalogue
  python3 scripts/contribute/components.py --check      exit 1 when it is stale or a part is missing from it
  python3 scripts/contribute/components.py --inventory  list every public part the parser finds
  python3 scripts/contribute/components.py --fresh      write it and pick all example call sites again

Symbols, signatures, variants, files, purposes and examples come from the code. What code cannot say (which
function is the counterpart on another system, which need leads to it) lives in components.json next to this file.
That file also holds every path and pattern, so other projects reuse this script unchanged.

Python 3.9 or newer, standard library only.
"""
import argparse
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


WEB = ("typescript", "svelte")


# ---------------------------------------------------------------- reading source text

def mask(text, lang):
    """Blank out comments and string contents, keep every position and line break."""
    out = list(text)
    i, n = 0, len(text)

    def blank(a, b):
        for k in range(a, min(b, n)):
            if out[k] != "\n":
                out[k] = " "

    interesting = re.compile(r"""//|/\*|["'`]|r#*\"""")
    while i < n:
        found = interesting.search(text, i)
        if not found:
            break
        i = found.start()
        c = text[i]
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif two == "/*":
            depth, j = 1, i + 2
            nested = lang not in WEB
            while j < n and depth:
                if text[j:j + 2] == "*/":
                    depth -= 1
                    j += 2
                elif nested and text[j:j + 2] == "/*":
                    depth += 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif lang == "rust" and c == "r" and re.match(r'r#*"', text[i:i + 8]) and not (i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            hashes = re.match(r'r(#*)"', text[i:]).group(1)
            j = text.find('"' + hashes, i + 2 + len(hashes))
            j = n if j < 0 else j + 1 + len(hashes)
            blank(i, j)
            i = j
        elif text[i:i + 3] == '"""' and lang in ("swift", "kotlin"):
            j = text.find('"""', i + 3)
            j = n if j < 0 else j + 3
            blank(i, j)
            i = j
        elif c == '"' or (c in "'`" and lang in WEB):
            j = _string_end(text, i, lang)
            blank(i + 1, j - 1)
            i = j
        elif c == "'" and lang in ("rust", "kotlin"):
            m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\u[0-9a-fA-F]{4}|\\x..|\\.|[^\\'\n])'", text[i:i + 14])
            if m:
                blank(i + 1, i + m.end() - 1)
                i += m.end()
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def _string_end(text, i, lang):
    quote, j, n = text[i], i + 1, len(text)
    opener = {"swift": "\\(", "kotlin": "${", "typescript": "${"}.get(lang)
    if lang in WEB and quote != "`":
        opener = None
    while j < n:
        if opener and text.startswith(opener, j):
            depth, j = 1, j + 2
            pair = "()" if opener == "\\(" else "{}"
            while j < n and depth:
                if text[j] == '"':
                    j = _string_end(text, j, lang)
                    continue
                depth += (text[j] == pair[0]) - (text[j] == pair[1])
                j += 1
        elif text[j] == "\\":
            j += 2
        elif text[j] == quote:
            return j + 1
        elif text[j] == "\n" and lang != "rust" and quote != "`":
            return j
        else:
            j += 1
    return n


def depths(masked, lang):
    """Brace depth at the start of every line. The branches of a Swift #if start at the same depth."""
    result, depth, saved = [], 0, []
    for line in masked.split("\n"):
        stripped = line.strip()
        if lang == "swift" and stripped.startswith("#"):
            if stripped.startswith("#if"):
                saved.append(depth)
            elif stripped.startswith("#else") and saved:
                depth = saved[-1]
            elif stripped.startswith("#endif") and saved:
                saved.pop()
        result.append(depth)
        depth += line.count("{") - line.count("}")
    return result


def closing(masked, i):
    """Index just after the bracket that closes the one at i."""
    pairs = {"(": ")", "{": "}", "[": "]"}
    want, depth = pairs[masked[i]], 0
    for j in range(i, len(masked)):
        if masked[j] == masked[i]:
            depth += 1
        elif masked[j] == want:
            depth -= 1
            if not depth:
                return j + 1
    return len(masked)


def split_top(text):
    """Split at commas that are not inside brackets."""
    parts, depth, last, clean = [], 0, 0, mask(text, "swift")
    for i, c in enumerate(clean):
        if c in "([{<":
            depth += 1
        elif c in ")]}" or (c == ">" and clean[i - 1:i] not in ("-", "=")):
            depth -= 1
        elif c == "," and depth == 0:
            parts.append(text[last:i])
            last = i + 1
    parts.append(text[last:])
    return [p.strip() for p in parts if p.strip()]


def squeeze(text):
    text = re.sub(r"\s+", " ", text).strip()
    text = re.sub(r"([(\[]) ", r"\1", text)
    return re.sub(r",? ([)\]])", r"\1", text)


# ---------------------------------------------------------------- symbols

class Symbol:
    def __init__(self, name, kind, path, line, component):
        self.name, self.kind, self.path, self.line = name, kind, path, line
        self.component = component      # something a page places, not a helper value
        self.signature = ""
        self.doc = ""
        self.variants = []              # case names of an enum
        self.owner = ""                 # enclosing type of a nested symbol

    @property
    def full(self):
        return self.owner + "." + self.name if self.owner else self.name


VIEW_TYPES = r"View|ButtonStyle|PrimitiveButtonStyle|ViewModifier|ToggleStyle|Shape|InsettableShape|Layout|UIViewRepresentable|NSViewRepresentable"

DECLARATION = {
    "swift": re.compile(
        r"^\s*(?P<attr>(?:@\w+(?:\([^)]*\))?\s+)*)(?P<mods>(?:(?:public|open|private|fileprivate|internal|package|final|static|indirect|"
        r"nonisolated|mutating|override|required|convenience)(?:\(\w+\))?\s+)*)"
        r"(?P<kind>struct|class|enum|protocol|actor|typealias|func|var|let|init|extension|case)\b\s*(?P<name>[\w.`]*)"),
    "kotlin": re.compile(
        r"^\s*(?P<attr>(?:@[\w.:]+(?:\([^)]*\))?\s+)*)(?P<mods>(?:(?:public|private|internal|protected|data|sealed|enum|abstract|open|inline|"
        r"value|const|override|operator|infix|suspend|lateinit|annotation|fun(?=\s+interface))\s+)*)"
        r"(?P<kind>class|interface|object|fun|val|var|typealias)\b\s*(?:<[^>]*>\s*)?(?P<name>[\w.<>?`]*)"),
    "rust": re.compile(
        r"^\s*(?P<attr>)(?P<mods>(?:pub(?:\([\w: ]+\))?\s+)?(?:(?:const|unsafe|async)\s+)*)"
        r"(?P<kind>struct|enum|trait|type|fn|const|static|impl|macro_rules!)\s*(?:<[^>]*>\s*)?(?P<name>[\w:]*)"),
    "typescript": re.compile(
        r"^\s*(?P<attr>)(?P<mods>(?:(?:export|default|async|declare|abstract)\s+)*)"
        r"(?P<kind>function|class|const|let|interface|type|enum)\b\s*(?P<name>[\w$]*)"),
}


def doc_above(lines, i):
    """The doc comment directly above line i, attributes in between allowed."""
    found, k = [], i - 1
    while k >= 0:
        s = lines[k].strip()
        if s.startswith("@") or s.startswith("#[") or s.startswith("#if"):
            k -= 1
        elif s.startswith("///"):
            found.insert(0, s[3:].strip())
            k -= 1
        elif s.endswith("*/") and not found:
            block = []
            while k >= 0:
                s = lines[k].strip()
                block.insert(0, s)
                k -= 1
                if s.startswith("/*"):
                    break
            if not block[0].startswith("/**"):
                return ""
            found = [re.sub(r"^(/\*\*|\*(?!/))\s?", "", re.sub(r"\s*\*/$", "", b)).strip() for b in block]
            break
        else:
            break
    return "\n".join(found).strip()


def first_sentence(doc):
    paragraph = re.split(r"\n\s*\n", doc.strip())[0] if doc.strip() else ""
    paragraph = re.sub(r"\s+", " ", paragraph).replace("``", "`").strip()
    paragraph = re.sub(r"\[(\w[\w.]*)\]", r"`\1`", paragraph)
    m = re.match(r"(.+?[.!?])(?= [A-Z`]|$)", paragraph)
    return (m.group(1) if m else paragraph).strip()


class Source:
    """One parsed file."""

    def __init__(self, root, path, lang):
        self.path, self.lang = path, lang
        self.text = (root / path).read_text(encoding="utf-8")
        self.masked = mask(self.text, lang)
        self.lines = self.text.split("\n")
        self.masked_lines = self.masked.split("\n")
        self.depth = depths(self.masked, lang)
        self.starts = [0]
        for line in self.lines:
            self.starts.append(self.starts[-1] + len(line) + 1)
        self._symbols = None

    @property
    def symbols(self):
        if self._symbols is None:
            self._symbols = self._parse()
        return self._symbols

    def _parse_svelte(self):
        """The file is the component: its name, its props, and the comment above them or at its top."""
        s = Symbol(Path(self.path).stem, "component", self.path, 0, True)
        s.owner, s.public = "", True
        above = re.search(r"((?:^[ \t]*//[^\n]*\n)+)[ \t]*let\s*\{[^;]*?\$props\(\)", self.text, re.M)
        top = above or re.match(r"\s*(?:<script[^>]*>\s*)?(?:<!--(.*?)-->|/\*\*?(.*?)\*/|((?:[ \t]*//[^\n]*\n)+))", self.text, re.S)
        if top:
            words = next(g for g in top.groups() if g)
            s.doc = "\n".join(re.sub(r"^\s*(//+|\*|@component)\s?", "", line).strip() for line in words.strip().split("\n"))
        props = re.search(r"let\s*(\{)[^;]*?\}\s*(?::[^;=]*(?:\{[^}]*\})?[^;=]*)?=\s*\$props\(\)", self.text, re.S)
        if props:
            s.signature = s.name + self._parameters(props.start(1))
        return [s]

    def _parse(self):
        if self.lang == "svelte":
            return self._parse_svelte()
        found, scopes = [], []          # scopes: (depth, name, kind, public)
        pattern = DECLARATION[self.lang]
        for i, line in enumerate(self.masked_lines):
            here = self.depth[i]
            while scopes and here <= scopes[-1][0]:
                scopes.pop()
            m = pattern.match(line)
            if not m:
                continue
            kind, name = m.group("kind"), m.group("name").strip("`:")
            if self.lang == "kotlin" and kind in ("class", "interface"):
                name = name.split("<")[0]                       # class Stack<T : Any>: the name ends before the type parameters
            mods = m.group("mods").split()
            if here > len(scopes):      # a local inside a body
                continue
            scope = scopes[-1] if scopes else None
            symbol = self._symbol(i, m, kind, name, mods, scope)
            if symbol:
                found.append(symbol)
            opens = kind in ("struct", "class", "enum", "protocol", "actor", "extension", "interface", "object", "impl", "trait")
            if opens:
                if self.lang == "rust" and kind == "impl":
                    head = squeeze(" ".join(self.masked_lines[i:i + 4]).split("{")[0])
                    name = re.sub(r"^impl\s*(<[^>]*>)?\s*", "", head)
                    name = name.split(" for ")[-1]
                    name = re.match(r"&?(?:mut )?([\w:]*)", name).group(1).split("::")[-1]
                scopes.append((here, name, kind, self._public(kind, mods, scope)))
        return found

    def _public(self, kind, mods, scope):
        if self.lang == "swift":
            if "public" in mods or "open" in mods:
                return True
            if {"private", "fileprivate", "internal", "package"} & set(mods):
                return False
            return bool(scope and scope[2] == "extension" and scope[3])
        if self.lang == "kotlin":
            return not {"private", "internal", "protected"} & set(mods) and (scope is None or scope[3])
        if self.lang == "typescript":
            return "export" in mods
        return any(w.startswith("pub") for w in mods)

    def _symbol(self, i, m, kind, name, mods, scope):
        at = self.starts[i] + m.end()
        head = self.masked[self.starts[i] + m.start():]
        head = head[:self._head_length(head)]
        public = self._public(kind, mods, scope)
        attrs = self._attributes(i) + m.group("attr")
        owner = scope[1] if scope else ""

        if self.lang == "swift":
            if kind in ("extension", "case", "init"):
                return None
            if scope and scope[2] == "extension":
                if kind not in ("func", "var", "struct", "enum") or "override" in mods:
                    return None
                view = kind in ("func", "var") and bool(re.search(r"\bsome View\b|->\s*(some )?\w*(Style|View)\b", head))
                if kind in ("func", "var") and not view and "static" not in mods:
                    return None
                view = view or (kind in ("func", "var") and "Style" in owner)
                if owner in ("View", "Text", "Image", "Button", "ButtonStyle", "Shape"):
                    owner = ""
            elif scope:
                if kind not in ("enum", "struct"):
                    return None
                view = False
            else:
                conforms = re.search(r":\s*([^{]*)", re.sub(r"<[^{]*?>(?=\s*[:{])", "", head))
                view = kind in ("struct", "class") and bool(conforms and re.search(r"\b(" + VIEW_TYPES + r")\b", conforms.group(1)))
        elif self.lang == "kotlin":
            if scope and not (public and kind in ("class", "interface", "object")):
                return None
            composable = "@Composable" in attrs
            receiver = ""
            if kind == "fun" and "." in name:
                receiver, name = name.rsplit(".", 1)
            view = kind == "fun" and ((composable and name[:1].isupper()) or receiver == "Modifier"
                                      or (composable and receiver.endswith("Scope")))
            if kind in ("val", "var") and not view:
                return None
        elif self.lang == "typescript":
            if not public or scope:
                return None
            view = kind in ("function", "const", "class") and name[:1].isupper()
        else:
            if kind in ("impl", "macro_rules!", "const", "static", "type"):
                return None
            view = public and kind == "fn"
            if scope and scope[2] == "trait":
                return None

        s = Symbol(name, kind, self.path, i, view)
        s.owner, s.public = owner, public
        s.doc = doc_above(self.lines, i)
        s.head = squeeze(head)
        if kind in ("struct", "class", "enum", "interface", "actor"):
            brace = self.masked.find("{", at)
            has_body = brace >= 0 and brace < self.starts[i] + m.start() + len(head) + 3
            body_end = closing(self.masked, brace) if has_body else at
            s.variants = self._variants(i, mods, kind, brace, body_end) if has_body else []
            if self.lang == "swift" and kind == "struct" and has_body:
                s.signature = self._swift_init(name, i, brace, body_end)
        if kind in ("func", "fun", "fn", "function") or (self.lang == "kotlin" and kind == "class"):
            paren = self.masked.find("(", at)
            if 0 <= paren < self.starts[i] + m.start() + len(head) + 1:
                s.signature = name + self._parameters(paren)
        return s

    def _attributes(self, i):
        found, k = "", i - 1
        while k >= 0 and self.masked_lines[k].strip().startswith("@"):
            found += self.masked_lines[k].strip() + " "
            k -= 1
        return found

    @staticmethod
    def _head_length(text):
        """Up to the opening brace of the body, or the end of a declaration without one."""
        depth = 0
        for j, c in enumerate(text):
            if c in "([":
                depth += 1
            elif c in ")]":
                depth -= 1
            elif depth == 0 and (c in "{;=" and text[j:j + 2] != "=>" or (c == "\n" and re.match(r"\s*\n|\s*[@}]|\s*(public|fun|val)\b", text[j + 1:j + 80] + "\n"))):
                return j
        return len(text)

    def _raw_arguments(self, paren, end):
        """The text between two brackets without comments; string contents stay."""
        raw = self.text[paren + 1:end - 1]
        clean = mask(raw, self.lang)
        kept = []
        for line, clean_line in zip(raw.split("\n"), clean.split("\n")):
            cut = re.search(r"(?<!:)//", line)
            if cut and not clean_line[cut.start():].strip():
                line = line[:cut.start()]
            kept.append(line)
        return re.sub(r"/\*.*?\*/", "", "\n".join(kept), flags=re.S)

    def _parameters(self, paren):
        shown = []
        for p in split_top(self._raw_arguments(paren, closing(self.masked, paren))):
            p = squeeze(p)
            p = re.sub(r"@(ViewBuilder|escaping|autoclosure|MainActor|Sendable)\s*", "", p)
            if self.lang == "rust" and p in ("self", "&self", "&mut self", "mut self"):
                continue
            pieces = re.split(r"(?<![=!<>])\s*=\s*(?![=>])", p, maxsplit=1)
            default = _neutral(pieces[1]) if len(pieces) == 2 else ""
            shown.append(pieces[0] + (" = " + (default if len(default) <= 24 else "…") if default else ""))
        return "(" + ", ".join(shown) + ")"

    def _swift_init(self, name, i, brace, end):
        """The first public initialiser of the type itself, not of a type inside it."""
        for m in re.finditer(r"\n[^\S\n]*(?:@\w+(?:\([^)]*\))?\s+)*public\s+(?:nonisolated\s+)?init\b[^(\n]*(\()", self.masked[brace:end]):
            paren = brace + m.start(1)
            if self.depth[self.masked.count("\n", 0, paren)] == self.depth[i] + 1:
                return name + self._parameters(paren)
        return ""

    def _variants(self, i, mods, kind, brace, end):
        body = self.masked[brace + 1:end - 1]
        base = self.depth[i] + 1
        names = []
        if self.lang == "swift" and kind == "enum":
            first = self.masked.count("\n", 0, brace) + 1
            last = self.masked.count("\n", 0, end)
            if first > last or (first - 1 == last):
                for part in re.findall(r"\bcase\s+([^\n;]+)", body):
                    names += [re.match(r"\w*", p.strip("` ")).group(0) for p in split_top(part)]
            for k in range(first, last + 1):
                if self.depth[k] == base:
                    m = re.match(r"\s*(?:indirect\s+)?case\s+(.+)", self.masked_lines[k])
                    if m:
                        names += [re.match(r"\w*", p.strip("` ")).group(0) for p in split_top(m.group(1))]
        elif self.lang == "kotlin" and "enum" in mods:
            for p in split_top(body.split(";")[0]):
                m = re.match(r"(?:@\w+\s+)*(\w+)", p)
                if m:
                    names.append(m.group(1))
        elif self.lang == "kotlin" and "sealed" in mods:
            names = re.findall(r"\b(?:object|class)\s+(\w+)", body)
        elif self.lang in ("rust", "typescript") and kind == "enum":
            for p in split_top(re.sub(r"#\[[^\]]*\]", "", body)):
                m = re.match(r"(\w+)", p)
                if m:
                    names.append(m.group(1))
        return [n for n in dict.fromkeys(names) if n]

    def enclosing(self, offset):
        """Name of the type and member around an offset, a reference that survives moved lines."""
        if self.lang == "svelte":
            return Path(self.path).stem
        line = self.text.count("\n", 0, offset)
        member = ""
        for k in range(line, -1, -1):
            if self.depth[k] == 1 and not member:
                m = DECLARATION[self.lang].match(self.masked_lines[k])
                if m and m.group("kind") in ("func", "var", "fun", "fn", "struct", "class"):
                    member = "." + m.group("name").strip("`:").split(".")[-1]
            if self.depth[k] == 0:
                m = DECLARATION[self.lang].match(self.masked_lines[k])
                if m and m.group("kind") not in ("case", "const", "static", "type"):
                    name = m.group("name").strip("`:").split(".")[-1]
                    if m.group("kind") == "impl":
                        head = re.sub(r"<[^>]*>", "", self.masked_lines[k].split("{")[0])
                        name = head.replace("impl", "", 1).split(" for ")[-1].strip().split("::")[-1]
                    return name if not name or m.group("kind") in ("func", "fun", "fn", "function") else name + member
        return ""


# ---------------------------------------------------------------- the project: config plus sources

LANGUAGE = {".swift": "swift", ".kt": "kotlin", ".rs": "rust", ".ts": "typescript", ".tsx": "typescript",
            ".js": "typescript", ".jsx": "typescript", ".mjs": "typescript", ".svelte": "svelte"}


def files_for(root, patterns, exclude=()):
    found = set()
    for pattern in patterns:
        for p in root.glob(pattern):
            if p.is_file() and p.suffix in LANGUAGE:
                path = p.relative_to(root).as_posix()
                if not any(re.search(x, path) for x in exclude):
                    found.add(path)
    return sorted(found)


def system_complete(system):
    """Only a system whose shared parts live in one package can promise that its list is complete."""
    return bool(system.get("complete"))


class Project:
    def __init__(self, root, config):
        self.root, self.config = root, config
        self.systems = config["systems"]
        self.problems = []
        self._sources = {}
        self.parts, self.usage = {}, {}
        for key, system in self.systems.items():
            self.parts[key] = files_for(root, system.get("parts", []))
            self.usage[key] = files_for(root, system.get("usage", []), system.get("usage_exclude", []))
            if not self.parts[key]:
                self.problems.append(f"{key}: no source file matches {system.get('parts')}. Correct \"parts\" in the config.")
        self.by_name = {}
        for key in self.systems:
            table = {}
            for path in self.parts[key]:
                for s in self.source(path).symbols:
                    if not s.public and system_complete(self.systems[key]):
                        continue
                    table.setdefault(s.full, []).append(s)
            self.by_name[key] = table
        self.entries = [self._resolve(e) for e in config["components"]]

    def source(self, path):
        if path not in self._sources:
            self._sources[path] = Source(self.root, path, LANGUAGE[Path(path).suffix])
        return self._sources[path]

    def _resolve(self, entry):
        resolved = {}
        for key in self.systems:
            names = entry.get(key) or []
            resolved[key] = [s for s in (self._find(entry["id"], key, n) for n in names) if s]
        return entry, resolved

    def _find(self, who, key, ref):
        if "::" not in ref:
            hits = self.by_name[key].get(ref)
            if hits:
                return next((s for s in hits if s.doc), hits[0])
            self.problems.append(f"{who}: `{ref}` no longer exists in the {key} parts. Renamed or removed? Correct components.json.")
            return None
        path, name = ref.split("::", 1)
        for short, full in self.systems[key].get("short", {}).items():
            if path.startswith(short):
                path = full + path[len(short):]
        if not (self.root / path).is_file():
            self.problems.append(f"{who}: the file {path} ({key}) no longer exists. Correct components.json.")
            return None
        for s in self.source(path).symbols:
            if s.full == name or s.name == name:
                return s
        self.problems.append(f"{who}: `{name}` no longer exists in {path}. Renamed or removed? Correct components.json.")
        return None

    # -- checks

    def check_config(self):
        groups = {g["id"] for g in self.config["groups"]}
        seen = set()
        for entry, resolved in self.entries:
            who = entry["id"]
            if who in seen:
                self.problems.append(f"{who}: this id is used twice in components.json.")
            seen.add(who)
            if entry.get("group") not in groups:
                self.problems.append(f"{who}: unknown group \"{entry.get('group')}\".")
            if not entry.get("needs"):
                self.problems.append(f"{who}: \"needs\" is empty. Say what a person is looking for when this is the answer.")
            unknown = set(entry) - {"id", "name", "group", "needs", "purpose", "note", "none"} - set(self.systems) - {"tv"}
            if unknown:
                self.problems.append(f"{who}: unknown key {sorted(unknown)} in components.json.")
            for key in entry.get("none", {}):
                if key not in self.systems or entry.get(key):
                    self.problems.append(f"{who}: \"none\" names {key}, which is unknown or has a component.")
            if not any(resolved.values()) and not any(entry.get(k) for k in self.systems):
                self.problems.append(f"{who}: names no component on any system.")
        self._check_listed()

    def _check_listed(self):
        """Every public part of a complete system is in an entry or on the internal list."""
        for key, system in self.systems.items():
            if not system_complete(system):
                continue
            listed = {s.full for _, r in self.entries for s in r[key]}
            covered = {s.path for _, r in self.entries for s in r[key]}
            internal = self.config.get("internal", {}).get(key, {})
            names = set(self.by_name[key])
            files = {Path(p).name for p in self.parts[key]}
            for name in internal:
                if name not in names and name not in files:
                    self.problems.append(f"internal: `{name}` ({key}) no longer exists. Remove it from components.json.")
                if name in listed:
                    self.problems.append(f"internal: `{name}` ({key}) is a component and internal at the same time.")
            told = set()
            for path in self.parts[key]:
                if Path(path).name in internal:
                    continue
                for s in self.source(path).symbols:
                    if not s.public or s.full in listed or s.full in internal or s.owner in internal or s.full in told:
                        continue
                    if s.component:
                        self.problems.append(f"`{s.full}` in {path} is public but in no entry. Add it to the entry it belongs to "
                                             f"(\"{key}\" in components.json), write a new entry, or list it under \"internal\".")
                        told.add(s.full)
                    elif path not in covered:
                        self.problems.append(f"`{s.full}` in {path} is public, and no entry uses this file. Add an entry, or list "
                                             f"the name or the file under \"internal\" in components.json.")
                        told.add(s.full)

    # -- what is derived for an entry

    def purpose(self, entry, resolved):
        if entry.get("purpose"):
            return entry["purpose"]
        for key in self.systems:
            for s in resolved[key][:1]:
                text = first_sentence(s.doc).replace("**", "")
                if text:
                    return text
        self.problems.append(f"{entry['id']}: its symbols have no doc comment. Write one in the code or a \"purpose\" in components.json.")
        return ""

    def variants(self, key, symbols):
        """The enums a listed symbol takes, or that belong to it."""
        common = set(self.config.get("common_types", []))
        found = []
        for s in symbols:
            if s.variants:
                found.append((s.full, s.variants))
        text = " ".join(s.signature for s in symbols)
        words = set(re.findall(r"\w+", text))
        owners = {s.name for s in symbols}
        for path in self.parts[key]:
            for s in self.source(path).symbols:
                if not s.variants or s.name in common or not s.public:
                    continue
                nested = s.owner and (s.owner in owners) and s.name in words
                if (not s.owner and s.name in words) or nested or (s.owner and re.search(r"\b" + re.escape(s.full) + r"\b", text)):
                    if (s.full, s.variants) not in found:
                        found.append((s.full, s.variants))
        return found

    def usages(self, key, symbol):
        """Every real call of the symbol outside the parts: (path, enclosing symbol, one-line snippet)."""
        found, own = [], set(self.parts[key]) if system_complete(self.systems[key]) else set()
        rust = symbol.path.endswith(".rs")
        name = re.escape(symbol.name)
        if rust and symbol.owner:
            pattern = re.compile(r"\b" + re.escape(symbol.owner) + r"::" + name + r"\s*(?=\()")
        elif rust:
            module = Path(symbol.path).stem
            pattern = re.compile(r"\b" + re.escape(module) + r"::" + name + r"(?:::<[^>]*>)?\s*(?=\()" if symbol.kind == "fn"
                                 else r"\b" + name + r"::\w+\s*(?=\()")
        elif symbol.path.endswith(".swift") and symbol.kind in ("func", "var") and symbol.name[:1].islower():
            pattern = re.compile(r"\." + name + r"\b\s*(?=[({)]?)")
        elif symbol.path.endswith(".kt") and symbol.name[:1].islower():
            pattern = re.compile(r"\." + name + r"\s*(?=\()")
        elif symbol.path.endswith((".tsx", ".jsx", ".svelte")):
            pattern = re.compile(r"(?<!\w)<" + name + r"\b")
        else:
            pattern = re.compile(r"(?:(?<![\w.])|(?<=[a-z]\.))" + name + r"(?:<[^>\n]*>)?\s*(?=[({])")
        for path in self.usage[key]:
            if path in own:
                continue
            source = self.source(path)
            if symbol.name not in source.masked:
                continue
            here = pattern
            if rust and symbol.kind == "fn" and not symbol.owner:       # use ...::module::{self as alias}
                alias = re.search(r"\b" + re.escape(module) + r"(?:::\{self)? as (\w+)", source.masked)
                if alias:
                    here = re.compile(r"\b(?:" + re.escape(module) + "|" + alias.group(1) + r")::" + name + r"\s*(?=\()")
            if rust and path == symbol.path and symbol.kind == "fn" and not symbol.owner:
                here = re.compile(r"(?<!fn )(?<![\w.:])" + name + r"\s*(?=\()")
            stop = source.masked.find("#[cfg(test)]\nmod ") if rust else -1
            for m in here.finditer(source.masked):
                if 0 <= stop < m.start():
                    break
                if re.search(r"\b(func|fun|struct|class|extension|fn|import|typealias)\s+$", source.masked[max(0, m.start() - 12):m.start()]):
                    continue
                at = source.enclosing(m.start())
                if at:
                    found.append((path, at, self._snippet(source, m.start(), m.end())))
        return found

    @staticmethod
    def _snippet(source, start, end):
        text = source.text[start:end].strip()
        if source.lang in ("typescript", "svelte") and text.startswith("<"):
            stop = re.compile(r"(?<!=)>").search(source.text, end)
            text = _neutral(squeeze(source.text[start:stop.end() if stop else end]))
            return text if len(text) <= 140 else source.text[start:end] + " … >"
        j = end
        if source.masked[j:j + 1] == "(":
            close = closing(source.masked, j)
            shown = []
            for p in split_top(source._raw_arguments(j, close)):
                label = re.match(r"(\w+)(:| =) ", p) if source.lang != "rust" else None
                head = label.group(0) if label else ""
                value = _neutral(p[len(head):])
                shown.append(head + (value if len(value) <= 34 and not re.search(r"\bfn\b|[{]", value) else "…"))
            text += "(" + ", ".join(shown) + ")"
            j = close
        if source.lang != "rust" and re.match(r"[ \t]*\{", source.masked[j:j + 4]):
            text += " { … }"
        return squeeze(text)

    def example(self, key, symbols, kept):
        """One call site. The one already in the catalogue stays while it exists, so unrelated edits do not make it stale."""
        for s in symbols:
            found = self.usages(key, s)
            old = [u for u in found if kept.get(u[0], set()) & {(u[1], u[2])}]
            best = min(old or found, key=lambda u: (self._forbidden(u[2]), u[2].count("…"), len(u[2]), u), default=None)
            if best:
                return best
        return None

    def _forbidden(self, text):
        return any(re.search(p, text) for p in self.config.get("forbid", []))


def _neutral(value):
    """Words in string literals become an ellipsis: the example shows the call, not the wording."""
    return re.sub(r'"((?:[^"\\]|\\.)*)"', lambda m: m.group(0) if re.fullmatch(r"[a-z0-9_.:-]*", m.group(1)) else '"…"', value)


# ---------------------------------------------------------------- writing the catalogue

def cell(text):
    return text.replace("|", "\\|").replace("\n", " ")


def anchor(name):
    return re.sub(r"[^\w\- ]", "", name.lower()).replace(" ", "-")


def shorten(signature, limit):
    if len(signature) <= limit:
        return signature
    head, inside = signature.split("(", 1)
    shown = []
    for p in split_top(inside[:-1]):
        if len(head) + len(", ".join(shown + [p])) + 4 > limit:
            return head + "(" + ", ".join(shown + ["…"]) + ")"
        shown.append(p)
    return signature


def render(project, kept):
    config = project.config
    systems = project.systems
    columns = [(k, s) for k, s in systems.items() if not s.get("tv")]
    tv_systems = [(k, s) for k, s in systems.items() if s.get("tv")]
    out = ["# " + config["title"], "",
           "<!-- Generated by scripts/contribute/components.py. Do not edit by hand: change the code or components.json and run it again. -->", ""]
    out += config["intro"] + [""]

    def files(symbols):
        """The table names the file only; the block below links it with its full path."""
        return f"`{Path(symbols[0].path).name}`" if symbols else ""

    out += ["## Find the component", ""]
    grouped = [(g, [(e, r) for e, r in project.entries if e["group"] == g["id"]]) for g in config["groups"]]
    has_tv = bool(tv_systems) or any(e.get("tv") for e, _ in project.entries)
    for group, entries in grouped:
        if not entries:
            continue
        out += [f"### {group['name']}", ""]
        out.append("| You need | Use | " + " | ".join(s["label"] for _, s in columns) + (" | Television |" if has_tv else " |"))
        out.append("|" + " --- |" * (2 + len(columns) + has_tv))
        for entry, resolved in entries:
            row = [cell("; ".join(entry["needs"])), f"[{entry['name']}](#{anchor(entry['name'])})"]
            for key, _ in columns:
                row.append(files(resolved[key]) if resolved[key] else entry.get("none", {}).get(key, "None yet"))
            if has_tv:
                links = [f"{s['label']}: {files(resolved[k])}" for k, s in tv_systems if resolved[k]]
                row.append(cell("; ".join(([entry["tv"]] if entry.get("tv") else []) + links)))
            out.append("| " + " | ".join(row) + " |")
        out.append("")

    out += ["## The components", ""]
    limit = config.get("signature_limit", 420)
    for group, entries in grouped:
        for entry, resolved in entries:
            out += [f"### {entry['name']}", "", project.purpose(entry, resolved)]
            if entry.get("note"):
                out += ["", entry["note"]]
            out.append("")
            told = {}
            for key, system in systems.items():
                symbols = resolved[key]
                if not symbols:
                    if not system.get("tv"):
                        out.append(f"- **{system['label']}:** {entry.get('none', {}).get(key, 'none yet')}")
                    continue
                main, others = symbols[0], symbols[1:]
                line = f"- **{system['label']}:** `{main.full}` in [{Path(main.path).name}]({main.path})"
                if others:
                    here = [f"`{s.full}`" + ("" if s.path == main.path else f" ([{Path(s.path).name}]({s.path}))")
                            for s in {o.full: o for o in others if o.full != main.full}.values()]
                    if here:
                        line += "; also " + ", ".join(here)
                out.append(line)
                if main.signature and main.signature != main.name + "()":
                    out.append(f"  - Takes: `{shorten(main.signature, limit)}`")
                if main.path not in project.parts[key] and system.get("private_note") and not main.public:
                    out[-1] += f" ({system['private_note']})"
                fresh = []
                for name, cases in project.variants(key, symbols):
                    folded = (name.split(".")[-1].lower(), tuple(c.lower() for c in cases))
                    if folded not in told:
                        told[folded] = key
                        fresh.append(f"`{name}`: " + ", ".join(cases))
                if fresh:
                    out.append("  - Variants: " + "; ".join(fresh))
                used = project.example(key, symbols, kept)
                if used:
                    path, at, snippet = used
                    out.append(f"  - Used: `{snippet}` in [{Path(path).name}]({path}), `{at}`")
                elif not system.get("tv"):
                    out.append("  - Used: no direct call in the app; another component draws it, or it waits for its first use")
            if entry.get("tv"):
                out.append(f"- **Television:** {entry['tv']}")
            out.append("")

    internal = config.get("internal", {})
    if any(internal.values()):
        out += ["## Internal, do not use directly", "", config.get("internal_intro", "These are public only because the package is split into modules. The components above use them for you."), ""]
        for key, names in internal.items():
            reasons = {}
            for name, why in names.items():
                reasons.setdefault(why, []).append(f"`{name}`")
            for why, group in reasons.items():
                out.append(f"- {systems[key]['label']}: {', '.join(group)}. {why}")
        out.append("")
    text = "\n".join(out).rstrip() + "\n"
    for pattern in config.get("forbid", []):
        for m in re.finditer(pattern, text):
            line = text[text.rfind("\n", 0, m.start()) + 1:].split("\n", 1)[0]
            project.problems.append(f"The catalogue would contain \"{m.group(0)}\", which is not for a public file: {line[:140]} "
                                    f"(a \"purpose\" in components.json replaces a doc comment).")
    return text


def kept_examples(text):
    """The call sites of the existing catalogue, by path."""
    kept = {}
    for m in re.finditer(r"^  - Used: `(.+)` in \[[^\]]+\]\(([^)]*)\), `([^`]+)`$", text, re.M):
        kept.setdefault(m.group(2), set()).add((m.group(3), m.group(1)))
    return kept


def first_difference(old, new):
    a, b = old.split("\n"), new.split("\n")
    for i in range(max(len(a), len(b))):
        x, y = (a[i] if i < len(a) else ""), (b[i] if i < len(b) else "")
        if x != y:
            return f"line {i + 1}\n    in the file: {x[:160]}\n    in the code: {y[:160]}"
    return "line endings"


def find_root(start):
    for folder in [start, *start.parents]:
        if (folder / ".git").exists():
            return folder
    return HERE.parents[1]


def inventory(project):
    lines = []
    for key in project.systems:
        for path in project.parts[key]:
            for s in project.source(path).symbols:
                if s.public:
                    lines.append(f"{key}\t{path}\t{'component' if s.component else 'type'}\t{s.full}\t{first_sentence(s.doc)}")
    return "\n".join(lines)


def main(argv=None):
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Write or check the catalogue of shared components.")
    parser.add_argument("--check", action="store_true", help="change nothing, exit 1 when the catalogue is not up to date")
    parser.add_argument("--inventory", action="store_true", help="list every public part, for writing components.json")
    parser.add_argument("--fresh", action="store_true", help="choose all example call sites again")
    parser.add_argument("--root", type=Path, help="the repository (default: the one this script is in)")
    parser.add_argument("--config", type=Path, default=HERE / "components.json")
    args = parser.parse_args(argv)
    root = (args.root or find_root(HERE)).resolve()
    try:
        config = json.loads(args.config.read_text(encoding="utf-8"))
        project = Project(root, config)
    except (OSError, ValueError, KeyError) as error:
        print(f"components: cannot read the project: {error!r}", file=sys.stderr)
        return 1
    if args.inventory:
        print(inventory(project))
        return 0
    project.check_config()
    target = root / config["output"]
    old = target.read_text(encoding="utf-8").replace("\r\n", "\n") if target.is_file() else ""
    text = render(project, {} if args.fresh else kept_examples(old))
    if project.problems:
        print(f"components: {len(project.problems)} problem(s)", file=sys.stderr)
        for p in project.problems:
            print("  - " + p, file=sys.stderr)
        return 1
    if args.check:
        if old != text:
            print(f"components: {config['output']} is out of date, first difference at {first_difference(old, text)}\n"
                  f"  Run: python3 scripts/contribute/components.py", file=sys.stderr)
            return 1
        print(f"components: {config['output']} is up to date, {len(project.entries)} components.")
        return 0
    with open(target, "w", encoding="utf-8", newline="\n") as file:
        file.write(text)
    print(f"components: wrote {config['output']}, {len(project.entries)} components.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
