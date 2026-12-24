//! The screens draw their fixed texts through `swiftly_l10n::tr` (the German wording is the key). A bare German literal
//! that is a catalogue key with an English text of its own would show German on an English device, which is how build 52
//! showed "Was läuft bei dir?" under `LANG=en_US`: the desktop never asked the catalogue. This scan fails on such a
//! literal in the sources of the app, naming the line and the call to use.
//!
//! Allowed without a call: patterns and comparisons (`"Suche" =>`, `== "Suche"`), ids (`Action::from("…")`), a literal
//! inside a `const`/`static` table (the key; the table is read through `tr` where it is drawn), a test module, and a line
//! (or the one before it) marked `// l10n:keep` with the reason.

use std::path::Path;
use swiftly_l10n::{Catalog, Text};

/// Every Rust file below `dir`, sub folders included.
fn sources(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(sources(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out
}

fn unescape(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => {}
        }
    }
    out
}

/// The string literals of one line with the byte range of each (a literal that does not close on the line is skipped).
fn literals(line: &str) -> Vec<(usize, usize, String)> {
    let b = line.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'\'' && i + 2 < b.len() && b[i + 2] == b'\'' {
            i += 3; // 'x' char literal, not a string start
            continue;
        }
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < b.len() && b[i] != b'"' {
            i += if b[i] == b'\\' { 2 } else { 1 };
        }
        if i >= b.len() {
            break;
        }
        out.push((start, i + 1, unescape(&line[start + 1..i])));
        i += 1;
    }
    out
}

const BEFORE: [&str; 24] = [
    "==",
    "!=",
    "Action::from(",
    ".key(",
    "focus_id(",
    ".contains(",
    "starts_with(",
    "ends_with(",
    ".eq(",
    "println!(",
    "panic!(",
    "expect(",
    ".get(",
    ".insert(",
    "env::var(",
    ".arg(",
    "swiftly_l10n::t(",
    "swiftly_l10n::tr(",
    ".t(",
    "t_args(",
    ".plural(",
    "try_t_args(",
    "Locale::parse(",
    "matches!(x,",
];

fn allowed_context(before: &str, after: &str) -> bool {
    let b = before.trim_end();
    let a = after.trim_start();
    a.starts_with("=>")
        || a.starts_with('|')
        || b.ends_with("\" |")
        || b.ends_with('|') && b.trim_end_matches('|').trim_end().ends_with('"')
        || (b.contains("assert") && b.ends_with('('))
        || BEFORE.iter().any(|p| b.ends_with(p.trim_end()))
}

fn in_table(lines: &[&str], at: usize) -> bool {
    let is_item = |l: &str| {
        let t = l.trim_start();
        let t = t
            .strip_prefix("pub(crate) ")
            .or_else(|| t.strip_prefix("pub "))
            .unwrap_or(t);
        t.starts_with("const ") || t.starts_with("static ")
    };
    let mut i = at;
    loop {
        if is_item(lines[i]) {
            return true;
        }
        if i == 0 || at - i > 12 {
            return false;
        }
        let up = lines[i - 1].trim_end();
        if up.ends_with(';') || up.ends_with('}') || up.is_empty() {
            return false;
        }
        i -= 1;
    }
}

#[test]
fn fixed_screen_texts_go_through_the_catalogue() {
    // Keys whose catalogue has a plain English (or other) text that differs from the German key.
    let keys: std::collections::HashSet<&str> = Catalog::builtin()
        .entries()
        .iter()
        .filter(|e| {
            e.langs
                .iter()
                .any(|(l, t)| *l != "de" && matches!(t, Text::Simple(s) if *s != e.key))
        })
        .map(|e| e.key)
        .collect();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for path in sources(&src) {
        let text = std::fs::read_to_string(&path).unwrap();
        let body = &swiftly_l10n::lint::scan::without_test_items(&text);
        let lines: Vec<&str> = body.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") || t.starts_with("#[") {
                continue;
            }
            if line.contains("l10n:keep") || (n > 0 && lines[n - 1].contains("l10n:keep")) {
                continue;
            }
            for (from, to, lit) in literals(line) {
                if !keys.contains(lit.as_str()) {
                    continue;
                }
                let mut before = line[..from].to_owned();
                if before.trim().is_empty() && n > 0 {
                    before = lines[n - 1].to_owned();
                }
                if allowed_context(&before, &line[to..]) || in_table(&lines, n) {
                    continue;
                }
                bad.push(format!(
                    "{}:{}: {:?} -> swiftly_l10n::tr(\"…\")",
                    path.file_name().unwrap().to_string_lossy(),
                    n + 1,
                    lit
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "German screen texts outside the catalogue ({}):\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The keys of the texts that are only in builds with the switch for connecting devices.
#[allow(clippy::unwrap_used)]
fn share_keys() -> std::collections::HashSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../translations/de");
    ["share.json", "share-receive.json"]
        .iter()
        .flat_map(|name| {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            let all: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&text).unwrap();
            all.into_iter().map(|(key, _)| key)
        })
        .collect()
}

/// The other way round: a literal handed to `swiftly_l10n::tr` / `t` / `t_args` / `plural` must be a catalogue key. A
/// typo or a reworded German sentence would otherwise come back as the key itself, in German, under every language
/// (`tr` and `t` fall back to the key without a sound).
#[test]
fn translated_literals_are_catalogue_keys() {
    let keys: std::collections::HashSet<&str> =
        Catalog::builtin().entries().iter().map(|e| e.key).collect();
    let share = share_keys();
    assert!(
        share.len() > 20,
        "the texts of connecting devices: {share:?}"
    );
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for path in sources(&src) {
        let text = std::fs::read_to_string(&path).unwrap();
        let body = &swiftly_l10n::lint::scan::without_test_items(&text);
        let share_file = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("share_"));
        for call in [
            "swiftly_l10n::tr(",
            "swiftly_l10n::t(",
            "swiftly_l10n::t_args(",
            "swiftly_l10n::plural(",
        ] {
            for (at, _) in body.match_indices(call) {
                let rest = body[at + call.len()..].trim_start();
                if !rest.starts_with('"') {
                    continue; // a variable or a table entry: its literal is checked where it is written
                }
                let end = rest[1..]
                    .char_indices()
                    .scan(false, |esc, (i, c)| {
                        let stop = !*esc && c == '"';
                        *esc = !*esc && c == '\\';
                        Some((i, stop))
                    })
                    .find(|(_, stop)| *stop)
                    .map(|(i, _)| i + 1);
                let Some(end) = end else { continue };
                let lit = unescape(&rest[1..end]);
                // Texts of connecting devices are only in builds with that switch, and only its own code may ask for them.
                let item = body[..at].rfind("\n}\n").unwrap_or(0);
                let share_code =
                    share_file || body[item..at].contains("#[cfg(feature = \"share\")]");
                let known = keys.contains(lit.as_str()) || (share_code && share.contains(&lit));
                if !known {
                    let line = body[..at].matches('\n').count() + 1;
                    bad.push(format!(
                        "{}:{line}: {lit:?}",
                        path.file_name().unwrap().to_string_lossy()
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "literals passed to the translator that are not catalogue keys ({}):\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The gate's own scan over every file of the app (sub folders included): a German literal on an English screen, a
/// catalogue text that bypasses `tr`, or a text handed to `tr` that is not a key fails here too, so the desktop does not
/// wait for `l10n-check` to learn about it. Brand names and codes live in `lint-allow.txt`; made-up demo content carries
/// `l10n:demo`, a key kept as data `l10n:keep`.
#[test]
fn no_german_literal_on_an_english_screen() {
    use swiftly_l10n::lint::scan::{Known, scan_rust};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tr = swiftly_l10n::files::load(&root).expect("translations/ loads");
    let known = Known::from_translations(&tr);
    let allow = swiftly_l10n::lint::Allow::parse(
        &std::fs::read_to_string(root.join("crates/swiftly-l10n/lint-allow.txt")).unwrap(),
    )
    .unwrap();
    let mut bad = Vec::new();
    for path in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = format!(
            "crates/swiftly-desktop/src/{}",
            path.file_name().unwrap().to_string_lossy()
        );
        for f in scan_rust(&text, &name, &known, true) {
            if !allow.allows(&f.key) {
                bad.push(format!("{}: {:?} ({})", f.file, f.key, f.reason));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "German or untranslated screen texts ({}):\n{}",
        bad.len(),
        bad.join("\n")
    );
}
