//! u9a-2: a playlist that holds one title twice. Every shell keys its list on the tile's `row_key`
//! (a lazy grid throws on a repeated key), so the row keys must be distinct, while `id` stays the
//! item id the tile opens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use common::account;
use common::script::{Script, host, list, movie};
use swiftly_vm::LegacySection;

fn server() -> std::sync::Arc<Script> {
    Script::new(|r| {
        if r.url.path().ends_with("/Playlists/pl/Items") {
            // The same film sits in the list twice (Plex allows it freely, Jellyfin through the API).
            return Some(list(&[movie(1), movie(2), movie(1)], 3));
        }
        Some(list(&[], 0))
    })
}

#[test]
fn a_playlist_with_one_title_twice_opens_with_distinct_tile_keys() {
    futures_executor::block_on(async {
        let s = LegacySection::new(&server(), &host(), &account("T")).unwrap();
        let page: serde_json::Value =
            serde_json::from_str(&s.playlist_page("pl", "").await.unwrap()).unwrap();
        let tiles = page["titel"].as_array().expect("the page has tiles");
        let keys: Vec<String> = tiles
            .iter()
            .map(|t| t["row_key"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert!(
            keys.len() >= 2,
            "the fake playlist did not reach the page: {page}"
        );
        let unique: std::collections::HashSet<&String> = keys.iter().collect();
        assert_eq!(
            unique.len(),
            keys.len(),
            "the playlist grid gets a repeated item key and closes the app: {keys:?}"
        );
        // Navigation still uses the plain item id: the repeat keeps the id of its title.
        let ids: Vec<&str> = tiles
            .iter()
            .map(|t| t["id"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(ids.len(), 3, "{page}");
        assert_eq!(
            ids[0], ids[2],
            "a repeated title keeps its item id: {ids:?}"
        );
        assert!(
            keys.iter().all(|k| !k.is_empty()),
            "every tile carries a row_key: {keys:?}"
        );
    });
}
