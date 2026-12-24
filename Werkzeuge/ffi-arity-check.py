#!/usr/bin/env python3
"""Fails when an exported UniFFI function or method takes more than MAX arguments (self counts).

Why: JNA/libffi on arm64 mishandled stack-passed arguments of one exported function (1.1.1 crash at launch, `legacy_home`
with 14 FFI arguments). Arguments 9 and up are passed on the stack there; group them into one `#[derive(uniffi::Record)]`.
The limit is 7, not 8: UniFFI appends a pointer to the call status to every call that is not async, so 8 arguments here are 9
at the C boundary (F-93: `legacy_looks_effects`). Async calls get no such pointer, but one limit for all is easier to keep.
Usage: Werkzeuge/ffi-arity-check.py [crate-src-dir]   (default crates/swiftly-uniffi/src)
"""
import re, sys, pathlib

MAX = 7
root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "crates/swiftly-uniffi/src")
ATTR = re.compile(r"#\[\s*uniffi::(export|method|constructor)\b[^\]]*\]")
FN = re.compile(r"\bfn\s+(\w+)\s*(?:<[^>]*>)?\s*\(")


def params(text, start):
    """Return the parameter list text starting after the opening paren, balancing brackets."""
    depth, i = 1, start
    while depth:
        c = text[i]
        if c in "([{<" and not (c == "<" and text[i - 1] == "-"):
            depth += 1
        elif c in ")]}>" and not (c == ">" and text[i - 1] == "-"):
            depth -= 1
        i += 1
    return text[start:i - 1]


def count(plist):
    n, depth, cur = 0, 0, ""
    for c in plist:
        if c in "([{<":
            depth += 1
        elif c in ")]}>":
            depth -= 1
        if c == "," and depth == 0:
            n += 1 if cur.strip() else 0
            cur = ""
        else:
            cur += c
    return n + (1 if cur.strip() else 0)


def exported_impl_blocks(text):
    """Spans of `#[uniffi::export] impl ... { }` blocks (every fn inside is exported) and attribute positions."""
    spans = []
    for m in re.finditer(r"#\[\s*uniffi::export\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*impl\b", text):
        b = text.index("{", m.end())
        depth, i = 1, b + 1
        while depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        spans.append((b, i))
    return spans


bad = []
for f in sorted(root.rglob("*.rs")):
    text = f.read_text()
    spans = exported_impl_blocks(text)
    seen = set()
    for m in FN.finditer(text):
        pos = m.start()
        in_block = any(a < pos < b for a, b in spans)
        # a function-level attribute right before this fn
        head = text[max(0, pos - 400):pos]
        last_attr = None
        for a in ATTR.finditer(head):
            last_attr = a
        direct = bool(last_attr) and not re.search(r"[;}]\s*$", head[last_attr.end():].replace("\n", " ").split("fn")[0]) and \
            "fn " not in head[last_attr.end():]
        if not (in_block or direct) or pos in seen:
            continue
        seen.add(pos)
        n = count(params(text, m.end()))
        if n > MAX:
            bad.append((f, text.count("\n", 0, pos) + 1, m.group(1), n))

for f, line, name, n in bad:
    print(f"{f}:{line}: exported `{name}` has {n} arguments (limit {MAX}); pack them into a uniffi::Record")
if bad:
    sys.exit(1)
print(f"ffi-arity-check: ok (no exported function over {MAX} arguments in {root})")
