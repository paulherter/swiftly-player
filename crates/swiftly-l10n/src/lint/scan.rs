//! Category e: the texts the code looks up must exist in `en/`, and user-visible literals must not bypass translation.
//!
//! The scanners are small hand-written lexers (comments and string literals are understood), not regexes, so nested
//! interpolations, raw strings and multi-line calls work. A text in code is compared with the catalogue keys after
//! both are normalised: every placeholder (`%@`, `%lld`, `\(x)`, `${x}`, `{}`) becomes one hole, because the code
//! does not know the Xcode type of an interpolation.

use super::{Category, Finding};
use crate::files::Translations;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Stands for one placeholder in a normalised text.
const HOLE: char = '\u{1}';

/// Which language's string syntax to read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Swift,
    Kotlin,
    Rust,
}

/// Every key of every group of `en/`, normalised.
#[derive(Clone, Debug, Default)]
pub struct Known {
    keys: HashSet<String>,
}

impl Known {
    /// The keys of the English source.
    pub fn from_translations(tr: &Translations) -> Self {
        let mut keys = HashSet::new();
        if let Some(groups) = tr.langs.get(crate::files::SOURCE_LANG) {
            for table in groups.values() {
                keys.extend(table.keys().map(|k| normalise(k)));
            }
        }
        Self { keys }
    }

    /// Builds the set from plain keys (tests).
    pub fn from_keys<'a>(keys: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            keys: keys.into_iter().map(normalise).collect(),
        }
    }

    /// Whether the already-normalised text is a key.
    pub fn contains(&self, normalised: &str) -> bool {
        self.keys.contains(normalised)
    }
}

/// Replaces every format placeholder of a catalogue key with [`HOLE`] and `%%` with `%`.
pub fn normalise(key: &str) -> String {
    let c: Vec<char> = key.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '%' {
            out.push(c[i]);
            i += 1;
            continue;
        }
        if c.get(i + 1) == Some(&'%') {
            out.push('%');
            i += 2;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && (c[j].is_ascii_digit() || "$-+ #.".contains(c[j])) {
            j += 1;
        }
        while j < c.len() && matches!(c[j], 'l' | 'h' | 'q' | 'z') {
            j += 1;
        }
        if j < c.len() && "@dDiuUxXfFeEgGsScCp".contains(c[j]) {
            out.push(HOLE);
            i = j + 1;
        } else {
            out.push('%');
            i += 1;
        }
    }
    out
}

fn has_letter(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn skip_ws(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    i
}

fn hex(c: &[char], from: usize, max: usize) -> (Option<char>, usize) {
    let mut v = 0u32;
    let mut n = 0;
    while n < max && from + n < c.len() {
        let Some(d) = c[from + n].to_digit(16) else {
            break;
        };
        v = v * 16 + d;
        n += 1;
    }
    (char::from_u32(v), from + n)
}

/// Skips a balanced `open ... close` group (nested strings understood); `i` is just after the opener.
fn skip_balanced(c: &[char], mut i: usize, open: char, close: char, syn: Syntax) -> Option<usize> {
    let mut depth = 1;
    while i < c.len() {
        match c[i] {
            '"' => i = read_string(c, i, syn)?.1,
            ch if ch == open => {
                depth += 1;
                i += 1;
            }
            ch if ch == close => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Reads the string literal whose opening quote is `c[open]`; returns the value (interpolations as [`HOLE`]) and the
/// index after the closing quote.
fn read_string(c: &[char], open: usize, syn: Syntax) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut i = open + 1;
    while i < c.len() {
        match c[i] {
            '"' => return Some((out, i + 1)),
            '\\' => {
                let e = *c.get(i + 1)?;
                i += 2;
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    'u' if c.get(i) == Some(&'{') => {
                        let (ch, end) = hex(c, i + 1, 8);
                        out.extend(ch);
                        i = end + 1;
                    }
                    'u' => {
                        let (ch, end) = hex(c, i, 4);
                        out.extend(ch);
                        i = end;
                    }
                    'x' => {
                        let (ch, end) = hex(c, i, 2);
                        out.extend(ch);
                        i = end;
                    }
                    '(' if syn == Syntax::Swift => {
                        i = skip_balanced(c, i, '(', ')', syn)?;
                        out.push(HOLE);
                    }
                    '\n' if syn == Syntax::Rust => i = skip_ws(c, i),
                    other => out.push(other),
                }
            }
            '$' if syn == Syntax::Kotlin => match c.get(i + 1) {
                Some('{') => {
                    i = skip_balanced(c, i + 2, '{', '}', syn)?;
                    out.push(HOLE);
                }
                Some(&n) if n.is_alphabetic() || n == '_' => {
                    i += 1;
                    while i < c.len() && is_ident(c[i]) {
                        i += 1;
                    }
                    out.push(HOLE);
                }
                _ => {
                    out.push('$');
                    i += 1;
                }
            },
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    None
}

fn is_triple(c: &[char], i: usize) -> bool {
    c.get(i + 1) == Some(&'"') && c.get(i + 2) == Some(&'"')
}

fn skip_triple(c: &[char], i: usize) -> usize {
    let mut j = i + 3;
    while j + 2 < c.len() {
        if c[j] == '"' && c[j + 1] == '"' && c[j + 2] == '"' {
            return j + 3;
        }
        j += 1;
    }
    c.len()
}

fn line_starts(c: &[char]) -> Vec<usize> {
    let mut v = vec![0];
    v.extend(
        c.iter()
            .enumerate()
            .filter(|(_, ch)| **ch == '\n')
            .map(|(i, _)| i + 1),
    );
    v
}

fn line_of(starts: &[usize], i: usize) -> usize {
    starts.partition_point(|s| *s <= i)
}

fn finding(
    category: Category,
    platform: &str,
    file: &str,
    line: usize,
    key: &str,
    reason: &str,
) -> Finding {
    Finding {
        category,
        platform: platform.to_owned(),
        file: format!("{file}:{line}"),
        key: key.replace(HOLE, "%@"),
        reason: reason.to_owned(),
    }
}

const SWIFT_CTORS: &[&str] = &[
    "Text",
    "Button",
    "Label",
    "TextField",
    "SecureField",
    "Toggle",
    "Section",
    "Picker",
    "Menu",
    "NavigationLink",
    "LocalizedStringKey",
    "NSLocalizedString",
];
const SWIFT_MODIFIERS: &[&str] = &[
    "navigationTitle",
    "navigationBarTitle",
    "accessibilityLabel",
    "accessibilityHint",
    "help",
    "alert",
    "confirmationDialog",
];

/// What a scanned call site is.
enum Hit {
    /// A looked-up text.
    Key,
    /// A Compose literal.
    Literal,
}

/// Scans Swift or Kotlin source for looked-up texts (category e, `code-key`) and, for Kotlin, Compose literals.
fn scan_calls(src: &str, file: &str, known: &Known, syn: Syntax) -> Vec<Finding> {
    let c: Vec<char> = src.chars().collect();
    let starts = line_starts(&c);
    let platform = if syn == Syntax::Swift {
        "swift"
    } else {
        "kotlin"
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if ch == '"' {
            i = if is_triple(&c, i) {
                skip_triple(&c, i)
            } else {
                read_string(&c, i, syn).map_or(i + 1, |r| r.1)
            };
        } else if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && is_ident(c[i]) {
                i += 1;
            }
            let ident: String = c[start..i].iter().collect();
            let dot_before = start > 0 && c[start - 1] == '.';
            let hit = match syn {
                Syntax::Swift => {
                    if (SWIFT_CTORS.contains(&ident.as_str()) && !dot_before)
                        || (SWIFT_MODIFIERS.contains(&ident.as_str()) && dot_before)
                        || (ident == "String" && !dot_before)
                    {
                        Some(Hit::Key)
                    } else {
                        None
                    }
                }
                Syntax::Kotlin => {
                    if ident == "translated"
                        || (ident == "text"
                            && start >= 6
                            && c[start - 6..start].iter().collect::<String>() == "Texts.")
                    {
                        Some(Hit::Key)
                    } else if ident == "Text" && !dot_before {
                        Some(Hit::Literal)
                    } else {
                        None
                    }
                }
                Syntax::Rust => None,
            };
            if let Some(hit) = hit {
                let mut j = skip_ws(&c, i);
                if c.get(j) != Some(&'(') {
                    continue;
                }
                j = skip_ws(&c, j + 1);
                if ident == "String" {
                    // `String(localized: "...")`
                    let word: String = c[j..(j + 9).min(c.len())].iter().collect();
                    if word != "localized" {
                        continue;
                    }
                    j = skip_ws(&c, j + 9);
                    if c.get(j) != Some(&':') {
                        continue;
                    }
                    j = skip_ws(&c, j + 1);
                }
                if c.get(j) != Some(&'"') || is_triple(&c, j) {
                    continue;
                }
                let Some((value, end)) = read_string(&c, j, syn) else {
                    continue;
                };
                let after = skip_ws(&c, end);
                if !matches!(c.get(after), Some(')' | ',')) {
                    continue;
                }
                let text = value;
                if !has_letter(&text) {
                    continue;
                }
                let line = line_of(&starts, start);
                let norm = normalise(&text);
                match hit {
                    Hit::Key if !known.contains(&norm) => out.push(finding(
                        Category::CodeKey,
                        platform,
                        file,
                        line,
                        &text,
                        "not in translations/en",
                    )),
                    Hit::Literal => out.push(finding(
                        Category::UntranslatedLiteral,
                        platform,
                        file,
                        line,
                        &text,
                        if known.contains(&norm) {
                            "Compose Text(\"...\") with a catalogue text, not passed through translated()"
                        } else {
                            "Compose Text(\"...\") literal bypasses translation"
                        },
                    )),
                    Hit::Key => {}
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Scans Swift source: `Text("...")`, `String(localized:)`, `LocalizedStringKey`, `Button`, `Label`, `.navigationTitle`.
pub fn scan_swift(src: &str, file: &str, known: &Known) -> Vec<Finding> {
    scan_calls(src, file, known, Syntax::Swift)
}

/// Scans Kotlin source: `translated("...")`, `Texts.text("...")`, and Compose `Text("...")` literals.
pub fn scan_kotlin(src: &str, file: &str, known: &Known) -> Vec<Finding> {
    scan_calls(src, file, known, Syntax::Kotlin)
}

const RUST_FNS: &[&str] = &[
    "tr",
    "t",
    "t_args",
    "plural",
    "try_t",
    "try_t_args",
    "try_plural",
];

/// One string literal of a Rust file.
struct RustLit {
    start: usize,
    end: usize,
    value: String,
    /// The nearest enclosing call that has a name (`section` for `section("x", rows(("y",)))` at "y"), any argument
    /// position: brackets and unnamed tuples in between are looked through.
    enclosing: Option<String>,
}

/// The identifier right before the `(` at `open` (`a::tr(` gives `tr`).
fn name_before_paren(c: &[char], open: usize) -> Option<String> {
    let mut j = open;
    while j > 0 && c[j - 1].is_whitespace() {
        j -= 1;
    }
    let end = j;
    while j > 0 && is_ident(c[j - 1]) {
        j -= 1;
    }
    (j < end).then(|| c[j..end].iter().collect())
}

fn nearest_call(stack: &[(char, Option<String>)]) -> Option<String> {
    stack.iter().rev().find_map(|(_, n)| n.clone())
}

/// The functions a file declares as taking catalogue keys (`// l10n:key-fns key section row`): the UI translates what
/// they carry, so a catalogue text inside such a call is a key, not a bypass. `name` declares a function whose FIRST
/// argument is a key (checked against en/ like `tr`); `name*` one that may carry keys in any argument (a text that is
/// in en/ is accepted, others are not judged). Several lines add up; the `*` stays on the name.
fn declared_key_fns(src: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in src.lines() {
        if let Some(at) = line.find("l10n:key-fns") {
            out.extend(
                line[at + "l10n:key-fns".len()..]
                    .split_whitespace()
                    .map(|w| {
                        w.trim_matches(|ch: char| !is_ident(ch) && ch != '*')
                            .to_owned()
                    })
                    .filter(|w| !w.is_empty()),
            );
        }
    }
    out
}

fn rust_literals(c: &[char]) -> Vec<RustLit> {
    let mut out = Vec::new();
    let mut stack: Vec<(char, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if matches!(ch, '(' | '[' | '{') {
            let name = (ch == '(').then(|| name_before_paren(c, i)).flatten();
            stack.push((ch, name));
            i += 1;
        } else if matches!(ch, ')' | ']' | '}') {
            stack.pop();
            i += 1;
        } else if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if ch == '"' {
            match read_string(c, i, Syntax::Rust) {
                Some((value, end)) => {
                    out.push(RustLit {
                        start: i,
                        end,
                        value,
                        enclosing: nearest_call(&stack),
                    });
                    i = end;
                }
                None => i += 1,
            }
        } else if ch == '\'' {
            if c.get(i + 1) == Some(&'\\') {
                i += 2;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if c.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
        } else if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && is_ident(c[i]) {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            if matches!(word.as_str(), "r" | "br") && matches!(c.get(i), Some('#' | '"')) {
                let mut hashes = 0;
                while c.get(i + hashes) == Some(&'#') {
                    hashes += 1;
                }
                if c.get(i + hashes) == Some(&'"') {
                    let body = i + hashes + 1;
                    let mut j = body;
                    while j < c.len() {
                        if c[j] == '"' && (0..hashes).all(|h| c.get(j + 1 + h) == Some(&'#')) {
                            break;
                        }
                        j += 1;
                    }
                    let end = (j + 1 + hashes).min(c.len());
                    out.push(RustLit {
                        start: i - word.chars().count(),
                        end,
                        value: c[body..j.min(c.len())].iter().collect(),
                        enclosing: nearest_call(&stack),
                    });
                    i = end;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The source with strings, characters and comments blanked out (same length, same lines): what is left is code.
fn code_only(c: &[char]) -> Vec<char> {
    let mut out = c.to_vec();
    let mut blank = |from: usize, to: usize| {
        for ch in &mut out[from..to.min(c.len())] {
            if *ch != '\n' {
                *ch = ' ';
            }
        }
    };
    let mut i = 0;
    while i < c.len() {
        let start = i;
        match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                blank(start, i);
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
                blank(start, i);
            }
            '"' => {
                i = read_string(c, i, Syntax::Rust).map_or(i + 1, |(_, end)| end);
                blank(start, i);
            }
            '\'' if c.get(i + 1) == Some(&'\\') => {
                i += 3;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
                blank(start, i);
            }
            '\'' if c.get(i + 2) == Some(&'\'') => {
                i += 3;
                blank(start, i);
            }
            ch if is_ident(ch) => {
                while i < c.len() && is_ident(c[i]) {
                    i += 1;
                }
                let raw = matches!(c[start..i], ['r'] | ['b', 'r']);
                let hashes = c[i..].iter().take_while(|h| **h == '#').count();
                if raw && c.get(i + hashes) == Some(&'"') {
                    i += hashes + 1;
                    while i < c.len()
                        && !(c[i] == '"' && (1..=hashes).all(|h| c.get(i + h) == Some(&'#')))
                    {
                        i += 1;
                    }
                    i += 1 + hashes;
                    blank(start, i);
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// The source without its `#[cfg(test)]` items (blanked, so every line keeps its number). A file often has a small test
/// helper in the middle: stopping at the first `#[cfg(test)]` left everything after it unchecked.
pub fn without_test_items(src: &str) -> String {
    let mut c: Vec<char> = src.chars().collect();
    let code = code_only(&c);
    let mark: Vec<char> = "#[cfg(test)]".chars().collect();
    let mut i = 0;
    while i < code.len() {
        if !code[i..].starts_with(&mark) {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0usize;
        i += mark.len();
        // The item ends with its body, or at the `;` or `,` of one without a body (a `use`, a field).
        while i < code.len() {
            let ch = code[i];
            i += 1;
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    if depth == 0 {
                        i -= 1; // the closer of what holds the item (its last field)
                        break;
                    }
                    depth -= 1;
                    if depth == 0 && ch == '}' {
                        break;
                    }
                }
                ';' | ',' if depth == 0 => break,
                _ => {}
            }
        }
        for ch in &mut c[start..i] {
            if *ch != '\n' {
                *ch = ' ';
            }
        }
    }
    c.into_iter().collect()
}

/// The text of a `format!` literal as the catalogue spells it: every `{…}` is a hole, `{{` a brace.
fn normalise_format(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '{' | '}' if it.peek() == Some(&ch) => {
                it.next();
                out.push(ch);
            }
            '{' => {
                for inner in it.by_ref() {
                    if inner == '}' {
                        break;
                    }
                }
                out.push(HOLE);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Whether the literal is the pattern of a `format!`, a text like any other (`format!("{title} laden")`).
fn is_format_arg(c: &[char], lit_start: usize) -> bool {
    let mut j = lit_start;
    while j > 0 && (c[j - 1].is_whitespace() || c[j - 1] == '(') {
        j -= 1;
    }
    c[..j].ends_with(&['f', 'o', 'r', 'm', 'a', 't', '!'])
}

/// The identifier of the call a literal is the first argument of (`tr` for `tr("x"` and `a::tr( "x"`).
fn call_before(c: &[char], lit_start: usize) -> Option<String> {
    let mut j = lit_start;
    while j > 0 && c[j - 1].is_whitespace() {
        j -= 1;
    }
    if j == 0 || c[j - 1] != '(' {
        return None;
    }
    j -= 1;
    while j > 0 && c[j - 1].is_whitespace() {
        j -= 1;
    }
    let end = j;
    while j > 0 && is_ident(c[j - 1]) {
        j -= 1;
    }
    (j < end).then(|| c[j..end].iter().collect())
}

fn is_macro_arg(c: &[char], lit_start: usize) -> bool {
    let mut j = lit_start;
    while j > 0 && c[j - 1].is_whitespace() {
        j -= 1;
    }
    j >= 2 && matches!(c[j - 1], '(' | '[' | '{') && c[j - 2] == '!'
}

fn identifier_like(s: &str) -> bool {
    !s.contains(char::is_whitespace)
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./:#?=&+*".contains(c))
}

/// Whether the literal on 0-based `at` is a catalogue key kept as data on purpose: the line or one of the two lines
/// above carries `l10n:keep` (the callee translates it) or the line is inside a `const`/`static` table (read through
/// `tr` where it is drawn). Only the "equals a catalogue text" finding is waived here, a German text without a key
/// still fails.
fn kept_as_key(lines: &[&str], at: usize) -> bool {
    if (at.saturating_sub(2)..=at).any(|i| lines.get(i).is_some_and(|l| l.contains("l10n:keep"))) {
        return true;
    }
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
        if lines.get(i).is_some_and(|l| is_item(l)) {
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

/// Whether the 0-based line `at` is made-up demo content (`--demo` screens, never shown by the real app): the whole
/// file says `l10n:demo-file`, the line or one of the two above says `l10n:demo`, or it lies between an
/// `l10n:demo-begin` and the next `l10n:demo-end`.
fn is_demo(lines: &[&str], at: usize) -> bool {
    if lines.iter().any(|l| l.contains("l10n:demo-file")) {
        return true;
    }
    if (at.saturating_sub(2)..=at).any(|i| {
        lines
            .get(i)
            .is_some_and(|l| l.contains("l10n:demo") && !l.contains("l10n:demo-"))
    }) {
        return true;
    }
    for l in lines[..=at.min(lines.len().saturating_sub(1))].iter().rev() {
        if l.contains("l10n:demo-end") {
            return false;
        }
        if l.contains("l10n:demo-begin") {
            return true;
        }
    }
    false
}

/// The calls that carry the text of a failure to the user (`TransportReason::Other`, `Err`, a `Rejected` state).
const ERROR_FNS: &[&str] = &[
    "Other",
    "transport_error",
    "Err",
    "map_err",
    "ok_or",
    "ok_or_else",
    "Rejected",
    "Refused",
    "Failed",
];

/// Whether `s` is a written sentence: a capital letter, more than one word, a full stop, `!` or `?` at the end.
fn is_sentence(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_uppercase)
        && s.trim().contains(' ')
        && s.ends_with(['.', '!', '?'])
}

/// Whether the literal is the value of a `const NAME: &str = "..."`.
fn is_str_const(line: &str) -> bool {
    let t = line.trim_start();
    let t = t
        .strip_prefix("pub(crate) ")
        .or_else(|| t.strip_prefix("pub "))
        .unwrap_or(t);
    (t.starts_with("const ") || t.starts_with("static ")) && t.contains("str = \"")
}

/// A constant name such as `XDG_RUNTIME_DIR`: upper case, digits and underscores only.
fn screaming_case(s: &str) -> bool {
    s.contains('_')
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Scans Rust source. Translation calls are always checked against `en/`; with `literals` also hard-coded
/// user-visible texts (a literal that is a catalogue key but not passed to a translation call, or that looks German).
pub fn scan_rust(src: &str, file: &str, known: &Known, literals: bool) -> Vec<Finding> {
    let src = &without_test_items(src);
    let c: Vec<char> = src.chars().collect();
    let starts = line_starts(&c);
    let lines: Vec<&str> = src.lines().collect();
    let key_fns = declared_key_fns(src);
    let mut out = Vec::new();
    for lit in rust_literals(&c) {
        let line = line_of(&starts, lit.start);
        let format = is_format_arg(&c, lit.start);
        let norm = if format {
            normalise_format(&lit.value)
        } else {
            normalise(&lit.value)
        };
        let after = skip_ws(&c, lit.end);
        let call = call_before(&c, lit.start);
        let translated = call
            .as_deref()
            .is_some_and(|f| RUST_FNS.contains(&f) || key_fns.contains(f))
            && matches!(c.get(after), Some(')' | ','));
        if translated {
            if has_letter(&norm) && !known.contains(&norm) {
                out.push(finding(
                    Category::CodeKey,
                    "rust",
                    file,
                    line,
                    &lit.value,
                    "not in translations/en",
                ));
            }
            continue;
        }
        if !literals || !has_letter(&norm) || (is_macro_arg(&c, lit.start) && !format) {
            continue;
        }
        let next2: String = c[after..(after + 2).min(c.len())].iter().collect();
        let line_text_start = starts[line - 1];
        let attr = c[line_text_start..lit.start]
            .iter()
            .collect::<String>()
            .trim_start()
            .starts_with('#');
        if next2 == "=>"
            || matches!(c.get(after), Some('|'))
            || attr
            || identifier_like(&norm)
            || screaming_case(&norm)
            || is_demo(&lines, line - 1)
        {
            continue;
        }
        // The name inside `{…}` is code and never drawn: `format!("home.{dir}.{i}")` is no German for its `dir`.
        let drawn = if format {
            norm.replace(HOLE, " ")
        } else {
            lit.value.clone()
        };
        // A text in a failure stops the gate, anywhere else it is a hint: a screen may carry a key on purpose.
        let in_error = lit
            .enclosing
            .as_deref()
            .is_some_and(|f| ERROR_FNS.contains(&f));
        let category = if in_error {
            Category::ErrorText
        } else {
            Category::UntranslatedLiteral
        };
        if known.contains(&norm) {
            // A declared key function carries the key to the UI, which translates it: the text exists in en/, which is
            // what makes it a valid key (a text that is not there is not matched by `known` and is judged below).
            if kept_as_key(&lines, line - 1)
                || lit.enclosing.as_deref().is_some_and(|f| {
                    RUST_FNS.contains(&f)
                        || key_fns.contains(f)
                        || key_fns.contains(&format!("{f}*"))
                })
            {
                continue;
            }
            out.push(finding(
                category,
                "rust",
                file,
                line,
                &lit.value,
                "literal equals a catalogue text but is not passed through a translation call",
            ));
        } else if is_sentence(&drawn)
            && (in_error || lines.get(line - 1).is_some_and(|l| is_str_const(l)))
        {
            // "Adresse unbrauchbar." has no umlaut and no word of the German list: a sentence in a failure, or kept in a
            // constant, is judged by its form, in any language.
            out.push(finding(
                Category::ErrorText,
                "rust",
                file,
                line,
                &lit.value,
                "a sentence in an error that is not in the catalogue",
            ));
        } else if let Some(why) =
            super::german_reason(&drawn, "xx").filter(|_| !src.contains("l10n:match-data-file"))
        {
            // `l10n:match-data-file (reason)`: the whole file is data that incoming texts are matched against (spellings
            // of language names in track titles) and endonyms, never a text the app shows; only this finding is waived.
            out.push(finding(
                category,
                "rust",
                file,
                line,
                &lit.value,
                &format!("hard-coded text that looks German ({why})"),
            ));
        }
    }
    out
}

const SKIP_DIRS: &[&str] = &[
    "target",
    "build",
    ".build",
    "Tests",
    "tests",
    "benches",
    "examples",
    "generated",
    "Generated",
    "DerivedData",
    "node_modules",
    "third_party",
    ".git",
    "androidTest",
    "test",
    "Engine",
    "AetherEngine",
    "SwiftlyAether",
    "Previews",
];

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                walk(&p, ext, out);
            }
        } else if p.extension().is_some_and(|x| x == ext)
            && !name.ends_with(&format!("Tests.{ext}"))
            && !name.ends_with(&format!("Test.{ext}"))
            && name != "catalog_data.rs"
        {
            out.push(p);
        }
    }
}

/// Whether a Rust file under `crates` is compiled for tests only, so nothing in it reaches a screen: the hardening
/// crate (generators of test inputs for the oracle and the fuzzers), or a module that its parent declares behind
/// `#[cfg(test)]` (`#[cfg(test)] mod tests;` in `connect.rs` for `connect/tests.rs`). `scan_rust` leaves out an inline
/// `#[cfg(test)]` item, but cannot see that a whole file is one.
fn test_only_rust_file(root: &Path, rel: &str) -> bool {
    if rel.starts_with("crates/swiftly-hardening/") {
        return true;
    }
    let path = Path::new(rel);
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem().and_then(|s| s.to_str())) else {
        return false;
    };
    // The parent module is `<dir>.rs`, or `<dir>/mod.rs`, or (for a crate root) `lib.rs` / `main.rs`.
    let parents = [
        dir.with_extension("rs"),
        dir.join("mod.rs"),
        dir.join("lib.rs"),
        dir.join("main.rs"),
    ];
    parents.iter().filter(|p| p.as_path() != path).any(|p| {
        let Ok(text) = std::fs::read_to_string(root.join(p)) else {
            return false;
        };
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        lines.iter().enumerate().any(|(i, l)| {
            let declares = *l == format!("mod {stem};")
                || *l == format!("pub mod {stem};")
                || *l == format!("pub(crate) mod {stem};");
            declares
                && lines[..i]
                    .iter()
                    .rev()
                    .take_while(|a| a.starts_with("#["))
                    .any(|a| *a == "#[cfg(test)]")
        })
    })
}

/// Scans the product code below `root`: Swift in `Sources` and `Packages`, Kotlin in `Android`, Rust in `crates`.
/// Tests, generated files, build output and the Engine are skipped.
pub fn scan_repo(root: &Path, known: &Known) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut run = |dirs: &[&str], ext: &str, f: &dyn Fn(&str, &str) -> Vec<Finding>| {
        let mut files = Vec::new();
        for d in dirs {
            walk(&root.join(d), ext, &mut files);
        }
        files.sort();
        for p in files {
            let Ok(src) = std::fs::read_to_string(&p) else {
                continue;
            };
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .into_owned();
            if ext == "rs" && test_only_rust_file(root, &rel) {
                continue;
            }
            out.extend(f(&src, &rel));
        }
    };
    run(&["Sources", "Packages"], "swift", &|s, f| {
        scan_swift(s, f, known)
    });
    run(&["Android"], "kt", &|s, f| scan_kotlin(s, f, known));
    run(&["crates"], "rs", &|s, f| {
        // Every crate that produces screen text, not only the desktop app: the core's own literals ("Filme" as the
        // library heading, "Server ist abgetaucht") reached English screens in 1.1.1 because only the desktop was read.
        scan_rust(s, f, known, !f.starts_with("crates/swiftly-l10n/"))
    });
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known::from_keys(["Filme", "%lld Folgen", "Hallo %@", "100%% sicher"])
    }

    fn keys(f: &[Finding]) -> Vec<&str> {
        f.iter().map(|f| f.key.as_str()).collect()
    }

    #[test]
    fn normalise_maps_placeholders() {
        assert_eq!(normalise("%lld Folgen %1$@ 50%%"), "\u{1} Folgen \u{1} 50%");
    }

    #[test]
    fn swift_calls_are_checked() {
        let src = r#"
            Text("Filme")
            Text("Nicht im Katalog")
            Text("\(count) Folgen")
            Text("Hallo \(user.name(first: "x"))")
            Button("Neu hier") { }
            Label("Eintrag", systemImage: "a")
            .navigationTitle("Titel")
            Text(verbatim: "Ignoriert")
            Text("a" + b)
            Text("42")
            // Text("im Kommentar")
            let s = String(localized: "Lokal")
            let k = LocalizedStringKey("Schluessel")
            Text("""
              mehrzeilig
            """)
        "#;
        let f = scan_swift(src, "A.swift", &known());
        assert_eq!(
            keys(&f),
            [
                "Nicht im Katalog",
                "Neu hier",
                "Eintrag",
                "Titel",
                "Lokal",
                "Schluessel"
            ]
        );
        assert!(
            f.iter()
                .all(|f| f.category == Category::CodeKey && f.platform == "swift")
        );
        assert!(f[0].file.ends_with("A.swift:3"));
    }

    #[test]
    fn kotlin_calls_and_literals() {
        let src = r#"
            val a = translated("Filme")
            val b = translated(
                "Fehlt hier",
            )
            val c = translated("Hallo $name und ${a.b("x")}")
            Text("Fest verdrahtet", style = x)
            Text(translated("Filme"))
            Text("Filme")
            Text("$count")
            val d = Texts.text("Auch fehlend")
            // translated("Kommentar")
        "#;
        let f = scan_kotlin(src, "A.kt", &known());
        assert_eq!(
            keys(&f),
            [
                "Fehlt hier",
                "Hallo %@ und %@",
                "Fest verdrahtet",
                "Filme",
                "Auch fehlend"
            ]
        );
        assert_eq!(f[2].category, Category::UntranslatedLiteral);
        assert!(f[3].reason.contains("not passed through"));
    }

    #[test]
    fn rust_calls_are_checked_and_tests_skipped() {
        let src = r#"
            fn f(t: &Translator) {
                let a = tr("Filme");
                let b = swiftly_l10n::tr("Fehlt");
                let c = t.t_args("%lld Folgen", &[]);
                let d = t.plural("Unbekannt %lld", n, &[]);
                let e = format!("Hallo");
            }
            #[cfg(test)]
            mod tests { fn x() { tr("Im Test fehlt"); } }
        "#;
        let f = scan_rust(src, "a.rs", &known(), false);
        assert_eq!(keys(&f), ["Fehlt", "Unbekannt %lld"]);
    }

    #[test]
    fn code_after_a_test_helper_is_read_too() {
        let src = r##"
            #[cfg(test)]
            fn helper() -> (char, &'static str) { ('{', "}") }
            struct S {
                a: u8,
                #[cfg(test)]
                b: Vec<(u8, u8)>,
            }
            fn f(title: &str) {
                let a = "Filme";
                let b = format!("{title} laden");
                let c = format!("{}:{}", 1, 2);
            }
            #[cfg(test)]
            mod tests { fn x() { let a = "Das ist nicht zu sehen"; } }
            fn last() { let a = "Und noch ein Müll"; }
        "##;
        let known = Known::from_keys(["Filme", "%@ laden"]);
        assert_eq!(
            keys(&scan_rust(src, "a.rs", &known, true)),
            ["Filme", "{title} laden", "Und noch ein Müll"]
        );
        assert_eq!(without_test_items(src).lines().count(), src.lines().count());
    }

    #[test]
    fn a_placeholder_name_is_no_text_but_the_words_around_it_are() {
        let src = r##"
            fn f(dir: &str, i: u8) {
                let id = format!("home.{dir}.{i}");
                let a = format!("Das ist {dir} nicht");
                let b = format!("{i} Müll");
                let c = "home.{dir}";
            }
        "##;
        assert_eq!(
            keys(&scan_rust(src, "a.rs", &Known::from_keys([]), true)),
            ["Das ist {dir} nicht", "{i} Müll", "home.{dir}"]
        );
    }

    #[test]
    fn rust_literals_that_bypass_translation() {
        let src = r##"
            fn f() {
                let a = "Filme";
                let b = "Das geht nicht mehr";
                let c = "some_identifier";
                let d = r#"Raw ä"#;
                println!("Nicht ausgeben");
                match x { "Filme" => 1, _ => 2 };
                let e = tr("Filme");
                // l10n:keep (callee translates)
                let g = "Filme";
                let h = "Das geht auch nicht"; // l10n:keep
            }
            const TABLE: [&str; 1] = [
                "Filme",
            ];
            fn demo() {
                let a = "Ein Müll"; // l10n:demo
                // l10n:demo-begin
                let b = "Noch ein Müll";
                // l10n:demo-end
                let c = "Und Müll";
                let d = std::env::var("XDG_RUNTIME_DIR");
            }
        "##;
        let f = scan_rust(src, "a.rs", &known(), true);
        assert_eq!(
            keys(&f),
            [
                "Filme",
                "Das geht nicht mehr",
                "Raw ä",
                "Das geht auch nicht",
                "Und Müll"
            ]
        );
        assert!(
            f.iter()
                .all(|f| f.category == Category::UntranslatedLiteral)
        );
    }

    #[test]
    fn a_sentence_in_an_error_goes_through_the_catalogue() {
        let src = r#"
            const BARE: &str = "Adresse unbrauchbar.";
            const KNOWN: &str = "Hallo Welt.";
            fn f() -> Result<(), E> {
                let a = Err(ErrorKind::Transport(TransportReason::Other("Zugang gesperrt.".into())));
                let b = x.ok_or("Adresse unbrauchbar.".to_owned());
                let c = State::Rejected("Hallo Welt.".into());
                let d = TransportReason::Other(tr("Hallo Welt.").into());
                let e = TransportReason::Other("no host".into());
                let g = ErrorKind::Decoding("No token in the answer.".into());
                Err(Fehler::Other(format!("Adresse {x} unbrauchbar.")))
            }
        "#;
        let f = scan_rust(src, "a.rs", &Known::from_keys(["Hallo Welt."]), true);
        assert_eq!(
            keys(&f),
            [
                "Adresse unbrauchbar.",
                "Zugang gesperrt.",
                "Adresse unbrauchbar.",
                "Hallo Welt.",
                "Adresse {x} unbrauchbar."
            ]
        );
        assert!(f.iter().all(|f| f.category == Category::ErrorText));
        assert!(Category::ErrorText.is_hard(), "the gate stops on it");
    }

    #[test]
    fn repo_walk_skips_tests_and_reads_files() {
        let dir = std::env::temp_dir().join(format!("l10n-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let make = |p: &str, s: &str| {
            let full = dir.join(p);
            let _ = std::fs::create_dir_all(full.parent().unwrap_or(&dir));
            let _ = std::fs::write(full, s);
        };
        make("Sources/iOS/A.swift", "Text(\"Fehlt\")");
        make("Sources/iOS/Tests/B.swift", "Text(\"Im Test\")");
        make("Android/phone/src/main/A.kt", "translated(\"Fehlt auch\")");
        make("crates/x/src/lib.rs", "fn f() { tr(\"Fehlt rust\"); }");
        let f = scan_repo(&dir, &known());
        let _ = std::fs::remove_dir_all(&dir);
        let platforms: Vec<&str> = f.iter().map(|f| f.platform.as_str()).collect();
        assert_eq!(platforms, ["kotlin", "rust", "swift"]);
    }

    #[test]
    fn declared_key_fns_take_catalogue_texts_in_any_argument() {
        let src = "// l10n:key-fns key section*\nfn f() { key(\"Filme\"); section(\"id\", vec![(1, \"%lld Folgen\")]); key(\"Nicht im Katalog\"); other(\"Filme\"); }";
        let f = scan_rust(src, "a.rs", &known(), true);
        let keys: Vec<_> = f.iter().map(|f| (f.category, f.key.as_str())).collect();
        // `Filme` and `%lld Folgen` are keys carried by declared calls; an undeclared call is still a bypass; a first argument that
        // is not in en/ is a code key error like for `tr`.
        assert!(keys.contains(&(Category::CodeKey, "Nicht im Katalog")));
        assert!(keys.contains(&(Category::UntranslatedLiteral, "Filme")));
        assert_eq!(keys.len(), 2, "{keys:?}");
    }

    #[test]
    fn match_data_file_waives_only_the_german_looking_finding() {
        let body = "fn f() { m(\"dänisch\"); m(\"Filme\"); }";
        let plain = scan_rust(body, "a.rs", &known(), true);
        assert_eq!(plain.len(), 2, "{plain:?}");
        let src = format!("// l10n:match-data-file (spellings matched in track names)\n{body}");
        let f = scan_rust(&src, "a.rs", &known(), true);
        assert_eq!(keys(&f), ["Filme"]);
    }

    #[test]
    fn a_file_behind_cfg_test_in_its_parent_is_not_product_code() {
        let dir = std::env::temp_dir().join(format!("l10n-testonly-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("crates/swiftly-x/src");
        std::fs::create_dir_all(src.join("connect")).unwrap();
        std::fs::write(
            src.join("connect.rs"),
            "mod model;\n#[cfg(test)]\nmod tests;\n",
        )
        .unwrap();
        std::fs::write(src.join("connect/tests.rs"), "").unwrap();
        std::fs::write(src.join("connect/model.rs"), "").unwrap();
        let t = |rel: &str| test_only_rust_file(&dir, rel);
        assert!(t("crates/swiftly-x/src/connect/tests.rs"));
        assert!(!t("crates/swiftly-x/src/connect/model.rs"));
        assert!(t("crates/swiftly-hardening/src/inputs/a.rs"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
