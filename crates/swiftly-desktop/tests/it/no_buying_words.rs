//! Windows and Linux sell nothing: no page names a way to buy or to become a supporter, and nothing opens the supporter page.
//! Whoever has a key enters it under "Unterstützer-Schlüssel".
#![allow(clippy::unwrap_used, clippy::expect_used)]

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
    let mut files = Vec::new();
    sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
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
