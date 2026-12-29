//! Windows and Linux sell nothing: no page names a way to buy or to become a supporter, and nothing opens the supporter page.
//! Whoever has a key enters it under "Unterstützer-Schlüssel". The page for the phone's code is in the modules that `lib.rs`
//! declares under the switch `share`; no build has them before that switch is on.
#![allow(clippy::unwrap_used, clippy::expect_used)]

/// The modules only a build with the switch `share` has, as `lib.rs` declares them.
fn switched_off(src: &std::path::Path) -> Vec<String> {
    let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap();
    let mut lines = lib.lines();
    let mut out = Vec::new();
    while let Some(line) = lines.next() {
        if line == "#[cfg(feature = \"share\")]"
            && let Some(name) = lines
                .next()
                .and_then(|l| l.trim_start_matches("pub ").strip_prefix("mod "))
        {
            out.push(format!("{}.rs", name.trim_end_matches(';')));
        }
    }
    out
}

/// Every Rust file of the app, without its own unit tests.
fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
            out.push((path.display().to_string(), code.to_owned()));
        }
    }
}

#[test]
fn no_page_offers_to_buy_or_to_become_a_supporter() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let off = switched_off(&src);
    assert!(
        off.iter().all(|f| f.starts_with("share_")) && !off.is_empty(),
        "{off:?}"
    );
    let mut files = Vec::new();
    sources(&src, &mut files);
    files.retain(|(path, _)| {
        !off.iter()
            .any(|f| std::path::Path::new(path) == src.join(f))
    });
    assert!(files.len() > 50, "the sources were read: {}", files.len());
    let found: Vec<String> = files
        .iter()
        .flat_map(|(path, code)| {
            [
                "\"Unterstützer werden\"",
                "\"Swiftly unterstützen\"",
                "\"Unterstützen\"",
                "\"Auf der Website unterstützen\"",
                "/supporter\"",
            ]
            .iter()
            .filter(|w| code.contains(**w))
            .map(move |w| format!("{path}: {w}"))
        })
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}
