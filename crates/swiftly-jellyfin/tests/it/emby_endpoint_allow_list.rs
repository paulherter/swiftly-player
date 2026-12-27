//! Class guard for u6b-3: the one Emby rewrite rule against a table of the endpoints the client calls.
//! `USER_SCOPED` are the paths Emby's API (swagger.emby.media/openapi.json) has under `Users/{UserId}/`;
//! every other `Items/...` path the client builds is a top-level Emby path and must stay as it is.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_jellyfin::emby_rewrite;

/// (path the client builds, the path Emby has).
const USER_SCOPED: &[(&str, &str)] = &[
    ("UserViews", "Users/u1/Views"),
    ("Items", "Users/u1/Items"),
    ("Items/abc", "Users/u1/Items/abc"),
    (
        "Items/abc/SpecialFeatures",
        "Users/u1/Items/abc/SpecialFeatures",
    ),
    (
        "Items/abc/LocalTrailers",
        "Users/u1/Items/abc/LocalTrailers",
    ),
    ("Items/abc/Intros", "Users/u1/Items/abc/Intros"),
    ("UserItems/Resume", "Users/u1/Items/Resume"),
    ("UserItems/abc/UserData", "Users/u1/Items/abc/UserData"),
    ("UserFavoriteItems/abc", "Users/u1/FavoriteItems/abc"),
    ("UserPlayedItems/abc", "Users/u1/PlayedItems/abc"),
];

/// Top-level on Emby (and Jellyfin): never moved under the user.
const TOP_LEVEL: &[&str] = &[
    "Items/Filters",
    "Items/Counts",
    "Items/abc/Ancestors",
    "Items/abc/PlaybackInfo",
    "Items/abc/Similar",
    "Items/abc/Refresh",
    "Items/abc/RemoteSearch/Subtitles/en",
    "Items/abc/Images/Primary",
    "Shows/NextUp",
    "Sessions/Playing",
    "System/Info/Public",
];

#[test]
fn user_scoped_paths_move_under_the_user_and_nothing_else_does() {
    for (path, emby) in USER_SCOPED {
        assert_eq!(emby_rewrite(path, Some("u1")), *emby, "{path}");
    }
    for path in TOP_LEVEL {
        assert_eq!(
            emby_rewrite(path, Some("u1")),
            *path,
            "{path} is top-level on Emby"
        );
    }
}

/// Every two-segment `Items/<Name>` literal the client's source builds is a listed top-level path
/// (a new one cannot slip past the rewrite rule unnoticed).
#[test]
fn every_two_segment_items_literal_of_the_client_is_in_the_table() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(dir).expect("src") {
        let path = entry.expect("entry").path();
        // `emby.rs` holds the rule itself and its own examples.
        if path.extension().and_then(|e| e.to_str()) != Some("rs")
            || path.file_name().and_then(|n| n.to_str()) == Some("emby.rs")
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read");
        let mut from = 0;
        while let Some(at) = text[from..].find("\"Items/") {
            let start = from + at + 1;
            let end = text[start..].find('"').map_or(text.len(), |e| start + e);
            let literal = &text[start..end];
            from = end;
            if literal.contains('{') || literal.matches('/').count() != 1 {
                continue;
            }
            assert!(
                TOP_LEVEL.contains(&literal),
                "{} builds {literal}: add it to TOP_LEVEL (or make the rewrite rule move it) in this table",
                path.display()
            );
        }
    }
}
