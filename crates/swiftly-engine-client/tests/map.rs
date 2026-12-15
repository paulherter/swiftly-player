//! Every v1 -> core mapping, from the recorded fixtures (`crates/swiftly-proto/tests/fixtures/v1`)
//! and a few built answers. No network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use serde_json::{Value, json};
use swiftly_engine_client::map;
use swiftly_engine_client::v1::{self, play::SearchResults};

fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-proto/tests/fixtures/v1")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn id(n: u32) -> String {
    format!("{n:032x}")
}

fn item_json(n: u32, kind: &str, title: &str) -> Value {
    json!({"id": id(n), "libraryId": id(1), "kind": kind, "title": title, "sortTitle": title.to_lowercase(),
        "addedAt": 0, "modifiedAt": 0, "rev": 1, "files": []})
}

#[test]
fn a_movie_keeps_its_fields_and_images() {
    let movie = map::item(&fixture::<v1::Item>("item"));
    assert_eq!(movie.id, "00000000000000000000000000001007");
    assert_eq!(movie.name, "Movie");
    assert_eq!(movie.type_.as_deref(), Some("Movie"));
    assert_eq!(movie.media_type.as_deref(), Some("Video"));
    assert_eq!(movie.sort_name.as_deref(), Some("movie"));
    assert_eq!(movie.production_year, Some(2020));
    assert_eq!(movie.run_time_ticks, Some(100_000 * 10_000));
    let tags = movie.image_tags.unwrap();
    assert_eq!(tags.get("Primary").map(String::as_str), Some("t1"));
    let hash = &movie.image_blur_hashes.unwrap()["Primary"]["t1"];
    assert_eq!(hash, "LKO2?U%2Tw=w]~RBVZRi};RPxuwH");
    assert_eq!(
        movie.date_created.as_deref(),
        Some("1970-01-01T00:16:40.0000000Z")
    );
}

#[test]
fn an_episode_gets_numbers_and_its_season() {
    let ep = map::item(&fixture::<v1::Item>("item-episode"));
    assert_eq!(ep.type_.as_deref(), Some("Episode"));
    assert_eq!(
        (ep.parent_index_number, ep.index_number),
        (Some(1), Some(1))
    );
    assert_eq!(
        ep.season_id.as_deref(),
        Some("0000000000000000000000000000100c")
    );
    assert_eq!(ep.episode_code().as_deref(), Some("S1 · F1"));
}

#[test]
fn a_season_points_at_its_series() {
    let mut j = item_json(5, "season", "Season 1");
    j["parentId"] = json!(id(4));
    let season = map::item(&serde_json::from_value(j).unwrap());
    assert_eq!(season.type_.as_deref(), Some("Season"));
    assert_eq!(season.series_id, Some(id(4)));
    assert_eq!(season.season_id, None);
}

#[test]
fn every_kind_has_a_word_and_back() {
    for (kind, word, back) in [
        ("movie", "Movie", "movie"),
        ("video", "Video", "video"),
        ("series", "Series", "series"),
        ("season", "Season", "season"),
        ("episode", "Episode", "episode"),
        ("collection", "BoxSet", "collection"),
        ("artist", "MusicArtist", "artist"),
        ("album", "MusicAlbum", "album"),
        ("track", "Audio", "track"),
    ] {
        let k: v1::ItemKind = serde_json::from_value(json!(kind)).unwrap();
        assert_eq!(map::type_word(k), Some(word));
        assert_eq!(map::kind_word(word), Some(back));
    }
    assert_eq!(map::type_word(v1::ItemKind::Unknown), None);
    assert_eq!(map::kind_word("Photo"), None);
}

#[test]
fn user_data_becomes_ticks_percent_and_flags() {
    let mut j = item_json(7, "movie", "Half");
    j["runtimeMs"] = json!(200_000);
    j["userData"] = json!({"played": false, "playCount": 1, "positionMs": 50_000, "isFavorite": true,
        "lastPlayedAt": 86_400_000, "unplayedCount": 3});
    let d = map::item(&serde_json::from_value(j).unwrap())
        .user_data
        .unwrap();
    assert_eq!(d.playback_position_ticks, Some(500_000_000));
    assert_eq!(d.played, Some(false));
    assert_eq!(d.is_favorite, Some(true));
    assert_eq!(d.played_percentage, Some(25.0));
    assert_eq!(d.unplayed_item_count, Some(3));
    assert_eq!(
        d.last_played_date.as_deref(),
        Some("1970-01-02T00:00:00.0000000Z")
    );
}

#[test]
fn no_runtime_means_no_percentage() {
    let mut j = item_json(8, "movie", "Open");
    j["userData"] =
        json!({"played": true, "playCount": 2, "positionMs": 9_000, "isFavorite": false});
    let d = map::item(&serde_json::from_value(j).unwrap())
        .user_data
        .unwrap();
    assert_eq!(d.played_percentage, None);
    assert_eq!(d.played, Some(true));
}

#[test]
fn backdrop_logo_and_thumb_images() {
    let mut j = item_json(9, "series", "Pictures");
    let r = |t: &str| json!({"tag": t});
    j["images"] = json!({"primary": r("p"), "backdrop": {"tag": "b", "blurhash": "H"}, "logo": r("l"), "thumb": r("t")});
    let i = map::item(&serde_json::from_value(j).unwrap());
    assert_eq!(i.backdrop_image_tags, Some(vec!["b".to_owned()]));
    let tags = i.image_tags.unwrap();
    assert_eq!(tags["Primary"], "p");
    assert_eq!(tags["Logo"], "l");
    assert_eq!(tags["Thumb"], "t");
    assert!(!tags.contains_key("Backdrop"));
    assert_eq!(i.image_blur_hashes.unwrap()["Backdrop"]["b"], "H");
}

#[test]
fn a_title_without_pictures_has_no_image_maps() {
    let i = map::item(&serde_json::from_value(item_json(10, "movie", "Plain")).unwrap());
    assert!(
        i.image_tags.is_none() && i.image_blur_hashes.is_none() && i.backdrop_image_tags.is_none()
    );
}

#[test]
fn unknown_kinds_are_dropped_from_a_list() {
    let list: Vec<v1::Item> = vec![
        serde_json::from_value(item_json(1, "movie", "A")).unwrap(),
        serde_json::from_value(item_json(2, "hologram", "B")).unwrap(),
        serde_json::from_value(item_json(3, "series", "C")).unwrap(),
    ];
    let names: Vec<_> = map::items(&list).into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["A", "C"]);
}

#[test]
fn a_page_keeps_the_server_total() {
    let mut page: v1::ItemPage = fixture("items");
    page.total = 5000;
    let r = map::page(&page);
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.total_record_count, 5000);
}

#[test]
fn libraries_keep_order_and_collection_types() {
    let libs = map::libraries(&fixture("libraries"));
    let seen: Vec<_> = libs
        .iter()
        .map(|l| {
            (
                l.name.as_str(),
                l.collection_type.as_deref(),
                l.type_.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("Movies", Some("movies"), Some("CollectionFolder")),
            ("Shows", Some("tvshows"), Some("CollectionFolder")),
            ("Private", Some("movies"), Some("CollectionFolder")),
        ]
    );
    for (word, want) in [
        ("music", Some("music")),
        ("videos", Some("homevideos")),
        ("mixed", None),
        ("future", None),
    ] {
        let l: v1::Library = serde_json::from_value(json!({"id": id(1), "name": "L", "kind": word,
            "scanState": "idle", "rev": 1}))
        .unwrap();
        assert_eq!(map::library(&l).collection_type.as_deref(), want, "{word}");
    }
}

#[test]
fn home_rows_map_in_order() {
    let home: v1::Home = fixture("home");
    let rows: Vec<_> = home
        .latest
        .iter()
        .map(|r| (r.name.clone(), map::items(&r.items).len()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Movies".into(), 1),
            ("Shows".into(), 1),
            ("Private".into(), 1)
        ]
    );
    assert!(map::items(&home.continue_watching).is_empty());
}

#[test]
fn people_become_jellyfin_people() {
    let page: v1::PeoplePage = serde_json::from_value(json!({"people": [
        {"id": id(20), "name": "Ada", "kind": "actor", "role": "Eve", "imageTag": "x"},
        {"id": id(21), "name": "Bo", "kind": "director"},
        {"id": id(22), "name": "Cy", "kind": "guest_star"}]}))
    .unwrap();
    let p = map::people(&page);
    assert_eq!(p.len(), 3);
    assert_eq!(
        (
            p[0].type_.as_deref(),
            p[0].role.as_deref(),
            p[0].primary_image_tag.as_deref()
        ),
        (Some("Actor"), Some("Eve"), Some("x"))
    );
    assert_eq!(p[1].type_.as_deref(), Some("Director"));
    assert_eq!(p[2].type_.as_deref(), Some("GuestStar"));
    let with = map::item_with_people(&fixture("item"), &page);
    assert_eq!(with.actors().len(), 1);
    assert_eq!(with.direction(), ["Bo"]);
}

#[test]
fn search_shows_movies_then_series() {
    let r: SearchResults = serde_json::from_value(json!({
        "movies": [item_json(1, "movie", "M1"), item_json(2, "movie", "M2")],
        "series": [item_json(3, "series", "S1")],
        "episodes": [item_json(4, "episode", "E1")], "music": [],
        "people": [{"id": id(30), "name": "Ada"}]}))
    .unwrap();
    let names: Vec<_> = map::search(&r).into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["M1", "M2", "S1"]);
}

#[test]
fn dates_are_iso_for_old_and_far_days() {
    assert_eq!(map::iso_from_ms(0), "1970-01-01T00:00:00.0000000Z");
    assert_eq!(
        map::iso_from_ms(951_782_400_000),
        "2000-02-29T00:00:00.0000000Z"
    );
    assert_eq!(
        map::iso_from_ms(1_767_225_599_000),
        "2025-12-31T23:59:59.0000000Z"
    );
    assert_eq!(map::iso_from_ms(-1000), "1969-12-31T23:59:59.0000000Z");
}

fn query() -> swiftly_jellyfin::ItemsQuery {
    swiftly_jellyfin::ItemsQuery::default()
}

#[test]
fn a_plain_library_list_goes_to_v1() {
    let q = swiftly_jellyfin::ItemsQuery {
        parent_id: Some(id(1)),
        recursive: true,
        limit: 200,
        include_item_types: vec!["Movie".into()],
        ..query()
    };
    let v = map::items_query(&q, |p| p == id(1)).unwrap();
    assert_eq!(v.library_id.map(|i| i.to_string()), Some(id(1)));
    assert!(v.parent_id.is_none());
    assert_eq!(v.kind.as_deref(), Some("movie"));
    assert_eq!((v.recursive, v.limit), (Some(true), Some(200)));
}

#[test]
fn a_folder_goes_as_parent() {
    let q = swiftly_jellyfin::ItemsQuery {
        parent_id: Some(id(9)),
        ..query()
    };
    let v = map::items_query(&q, |_| false).unwrap();
    assert_eq!(v.parent_id.map(|i| i.to_string()), Some(id(9)));
    assert!(v.library_id.is_none() && v.kind.is_none());
}

#[test]
fn what_v1_cannot_do_stays_on_jellyfin() {
    let cases: Vec<(&str, swiftly_jellyfin::ItemsQuery)> = vec![
        (
            "offset",
            swiftly_jellyfin::ItemsQuery {
                start_index: 100,
                ..query()
            },
        ),
        (
            "sort",
            swiftly_jellyfin::ItemsQuery {
                sort_by: "DateCreated".into(),
                ..query()
            },
        ),
        (
            "order",
            swiftly_jellyfin::ItemsQuery {
                sort_order: "Descending".into(),
                ..query()
            },
        ),
        (
            "filter",
            swiftly_jellyfin::ItemsQuery {
                filters: vec!["IsUnplayed".into()],
                ..query()
            },
        ),
        (
            "watched",
            swiftly_jellyfin::ItemsQuery {
                is_watched: Some(true),
                ..query()
            },
        ),
        (
            "ids",
            swiftly_jellyfin::ItemsQuery {
                ids: vec![id(1)],
                ..query()
            },
        ),
        (
            "person",
            swiftly_jellyfin::ItemsQuery {
                person_ids: vec![id(1)],
                ..query()
            },
        ),
        (
            "genre",
            swiftly_jellyfin::ItemsQuery {
                genres: vec!["Drama".into()],
                ..query()
            },
        ),
        (
            "year",
            swiftly_jellyfin::ItemsQuery {
                years: vec![2020],
                ..query()
            },
        ),
        (
            "two kinds",
            swiftly_jellyfin::ItemsQuery {
                include_item_types: vec!["Movie".into(), "Series".into()],
                ..query()
            },
        ),
        (
            "odd kind",
            swiftly_jellyfin::ItemsQuery {
                include_item_types: vec!["Photo".into()],
                ..query()
            },
        ),
        (
            "not an id",
            swiftly_jellyfin::ItemsQuery {
                parent_id: Some("abc".into()),
                ..query()
            },
        ),
    ];
    for (name, q) in cases {
        assert!(map::items_query(&q, |_| true).is_none(), "{name}");
    }
}
