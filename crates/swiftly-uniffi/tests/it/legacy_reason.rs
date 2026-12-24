//! A page of the Android app reads why a call failed from the word in front of the message (`CoreError::page`). A bare
//! `await?` drops that word, and a 403 then reads "the server went dark" (seen on Filme and Serien).
#![allow(clippy::expect_used)]

use std::fs;
use std::path::Path;

#[test]
fn no_legacy_page_call_drops_the_reason() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bare = Vec::new();
    for name in [
        "legacy_library.rs",
        "legacy_detail.rs",
        "legacy_plex_detail.rs",
    ] {
        let text = fs::read_to_string(src.join(name)).expect("read source");
        for (n, line) in text.lines().enumerate() {
            if line.contains(".await?") {
                bare.push(format!("{name}:{}", n + 1));
            }
        }
    }
    assert!(
        bare.is_empty(),
        "page calls must map their error with CoreError::page: {}",
        bare.join(", ")
    );
}
