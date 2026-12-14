//! Class guard for duplicate list keys: every list the core hands to a shell carries a `row_key` that is unique within
//! the list, whatever the server sends (one title twice in a playlist, one person once per role, repeated extras).
//! The shells key their lazy lists on `row_key`; `Werkzeuge/lint-list-keys.py` keeps them from keying on `id` again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::HashSet;

use common::account;
use common::script::{Script, host, list, movie};
use swiftly_vm::LegacyDetail;
use swiftly_vm::LegacySection;
use swiftly_vm::unique_keys;

/// Every `row_key` of every array in `v` that holds rows with one (a list's keys must be unique inside that list).
fn check_lists(v: &serde_json::Value, what: &str, rows_seen: &mut usize) {
    match v {
        serde_json::Value::Array(rows) => {
            let keys: Vec<&str> = rows.iter().filter_map(|r| r["row_key"].as_str()).collect();
            if !keys.is_empty() {
                *rows_seen += keys.len();
                assert!(
                    keys.iter().all(|k| !k.is_empty()),
                    "{what}: an empty row_key in {keys:?}"
                );
                let unique: HashSet<&&str> = keys.iter().collect();
                assert_eq!(
                    unique.len(),
                    keys.len(),
                    "{what}: a repeated row_key in {keys:?}"
                );
            }
            for r in rows {
                check_lists(r, what, rows_seen);
            }
        }
        serde_json::Value::Object(map) => {
            map.values().for_each(|x| check_lists(x, what, rows_seen))
        }
        _ => {}
    }
}

#[test]
fn unique_keys_is_unique_stable_and_keeps_the_first_use() {
    // A tiny generator with many repeats, including ids that already look like generated keys.
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    for round in 0..200 {
        let len = 1 + (round % 40);
        let ids: Vec<String> = (0..len)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                match (state >> 33) % 6 {
                    0 => "a#2".to_owned(),
                    n => format!("a{}", n % 3),
                }
            })
            .collect();
        let keys = unique_keys(ids.clone());
        assert_eq!(keys.len(), ids.len());
        assert_eq!(
            keys.iter().collect::<HashSet<_>>().len(),
            keys.len(),
            "{ids:?} -> {keys:?}"
        );
        assert_eq!(
            keys,
            unique_keys(ids.clone()),
            "the same list gets the same keys"
        );
        let mut first = HashSet::new();
        for (id, key) in ids.iter().zip(&keys) {
            if first.insert(id.clone()) && !keys.iter().any(|k| k != key && k == id) {
                assert_eq!(key, id, "the first use of an id keeps it");
            }
        }
    }
}

#[test]
fn every_list_producer_hands_out_unique_row_keys() {
    let people = serde_json::json!([
        {"Id": "p1", "Name": "A", "Role": "Lead", "Type": "Actor"},
        {"Id": "p1", "Name": "A", "Role": "Boss", "Type": "Actor"},
        {"Id": "p1", "Name": "A", "Type": "Director"},
        {"Id": "p2", "Name": "B", "Role": "Sidekick", "Type": "Actor"}
    ]);
    let net = Script::new(move |r| {
        let path = r.url.path().to_owned();
        if path.ends_with("/Items/m1") || path.ends_with("/Items/s1") {
            return Some(
                serde_json::json!({"Id": "m1", "Name": "T", "Type": "Movie", "People": people})
                    .to_string(),
            );
        }
        // Everything else a list is built from answers the same two films twice.
        Some(list(&[movie(1), movie(2), movie(1), movie(1)], 4))
    });
    let mut seen = 0;
    futures_executor::block_on(async {
        let section = LegacySection::new(&net, &host(), &account("T")).unwrap();
        for (what, json) in [
            (
                "playlist_page",
                section.playlist_page("pl", "").await.unwrap(),
            ),
            ("playlists", section.playlists("").await.unwrap()),
            ("collections", section.collections("").await.unwrap()),
            (
                "collection_page",
                section
                    .collection_page("c", "", "name", "", 0, 60)
                    .await
                    .unwrap_or_default(),
            ),
        ] {
            if json.is_empty() {
                continue;
            }
            check_lists(&serde_json::from_str(&json).unwrap(), what, &mut seen);
        }
        let detail = LegacyDetail::new(&net, &host(), &account("T")).unwrap();
        for (what, answer) in [
            ("title", detail.title("m1").await),
            ("series", detail.series("s1").await),
        ] {
            let json = answer.unwrap();
            let v: serde_json::Value = serde_json::from_str(&json).unwrap();
            check_lists(&v, what, &mut seen);
            let cast = v["darsteller"].as_array().unwrap();
            assert_eq!(
                cast.len(),
                2,
                "{what}: a double-role person is one row: {cast:?}"
            );
            assert!(
                cast[0]["rolle"].as_str().unwrap().contains(" · "),
                "{what}: the roles are joined"
            );
        }
    });
    assert!(
        seen >= 6,
        "the producers answered rows with a row_key ({seen} seen)"
    );
}

/// The typed producers (Apple and desktop read these, not the JSON above) obey the same rules.
mod typed {
    use std::collections::HashSet;

    use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
    use swiftly_l10n::Locale;
    use swiftly_model::{Item, Person};
    use swiftly_net::MockTransport;
    use swiftly_vm::{cast_tiles, keyed_tiles, poster_tiles};

    fn client() -> JellyfinClient<MockTransport> {
        let c = JellyfinClient::new(
            MockTransport::new(),
            "https://tv.example.de",
            ClientConfig::new("dev", "T", "1.0"),
        )
        .unwrap();
        c.set_session(Some(Session {
            access_token: "T".into(),
            user_id: "u1".into(),
            user_name: "t".into(),
            server_url: "https://tv.example.de".into(),
            kind: ServerKind::Jellyfin,
        }));
        c
    }

    fn item(id: &str) -> Item {
        serde_json::from_value(serde_json::json!({"Id": id, "Name": id, "Type": "Movie"})).unwrap()
    }

    fn person(id: &str, role: Option<&str>, kind: &str) -> Person {
        serde_json::from_value(
            serde_json::json!({"Id": id, "Name": id, "Role": role, "Type": kind}),
        )
        .unwrap()
    }

    #[test]
    fn a_typed_playlist_keeps_the_item_id_and_keys_repeats_apart() {
        let items = ["a", "b", "a", "a"].map(item);
        let tiles = poster_tiles(&items, &client(), Locale::default());
        let ids: Vec<&str> = tiles.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "a", "a"], "navigation keeps the item id");
        let keys: Vec<&str> = tiles.iter().map(|t| t.row_key.as_str()).collect();
        assert_eq!(
            keys,
            ["a", "b", "a#2", "a#3"],
            "the `itemId#n` rule of the legacy path"
        );
    }

    #[test]
    fn keyed_tiles_is_unique_whatever_the_ids() {
        let items: Vec<Item> = (0..60)
            .map(|n| item(&format!("i{}", (n * 7) % 5)))
            .collect();
        let tiles = keyed_tiles(poster_tiles(&items, &client(), Locale::default()));
        let keys: HashSet<&str> = tiles.iter().map(|t| t.row_key.as_str()).collect();
        assert_eq!(keys.len(), tiles.len());
    }

    /// u9-dk2: one grid is filled page by page; the same title can come again on a later page (one work in two
    /// libraries, a playlist repeat). The keys must stay unique across the pages of the grid, not only inside a page.
    #[test]
    fn row_keys_are_unique_across_the_pages_of_one_grid() {
        let pages: Vec<Vec<Item>> = (0..4)
            .map(|p| {
                (0..20)
                    .map(|n| item(&format!("i{}", (n * 3 + p) % 7)))
                    .collect()
            })
            .collect();
        let mut grid: Vec<swiftly_vm::Tile> = Vec::new();
        for page in &pages {
            let tiles = poster_tiles(page, &client(), Locale::default());
            grid = paged(grid, tiles);
        }
        assert_eq!(grid.len(), 80);
        let keys: HashSet<&str> = grid.iter().map(|t| t.row_key.as_str()).collect();
        assert_eq!(
            keys.len(),
            grid.len(),
            "a grid of several pages has one key per row"
        );
        let again: Vec<String> = grid.iter().map(|t| t.row_key.clone()).collect();
        let first_page: Vec<&str> = again.iter().take(20).map(String::as_str).collect();
        let alone = poster_tiles(&pages[0], &client(), Locale::default());
        let alone: Vec<&str> = alone.iter().map(|t| t.row_key.as_str()).collect();
        assert_eq!(
            first_page, alone,
            "appending a page never renames the rows already shown"
        );
    }

    /// How a shell appends one more page to its grid.
    fn paged(grid: Vec<swiftly_vm::Tile>, page: Vec<swiftly_vm::Tile>) -> Vec<swiftly_vm::Tile> {
        swiftly_vm::append_keyed_tiles(grid, page)
    }

    #[test]
    fn the_typed_cast_merges_roles_and_keys_every_row() {
        let folks = [
            person("p1", Some("Lead"), "Actor"),
            person("p1", Some("Boss"), "Actor"),
            person("p1", Some("Lead"), "Actor"),
            person("p2", None, "Actor"),
            person("p2", Some("Sidekick"), "Actor"),
        ];
        let cast = cast_tiles(folks.iter().collect(), 20, |_| None);
        assert_eq!(cast.len(), 2, "one row per person");
        assert_eq!(cast[0].role.as_deref(), Some("Lead · Boss"));
        assert_eq!(cast[1].role.as_deref(), Some("Sidekick"));
        let keys: HashSet<&str> = cast.iter().map(|c| c.row_key.as_str()).collect();
        assert_eq!(keys.len(), 2);
        assert!(cast.iter().all(|c| !c.row_key.is_empty()));
    }
}
