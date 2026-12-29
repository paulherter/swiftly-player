//! The old Android facade opens a title page complete in frame 1: `title_seed` answers from the stored list entry (the
//! same copies the view models seed from), in the shape of `title`, without any network.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_model::Item;
use swiftly_vm::{
    Host, LegacyDetail, LegacyLibraryCall, LegacyPageArgs, ViewCache, legacy_library_json,
    legacy_search_json,
};

fn with(cache: &ViewCache) -> Host {
    Host {
        cache: Some(cache.clone()),
        ..host()
    }
}

#[test]
fn a_title_seed_has_the_stored_text_and_chips_and_no_plan() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let scope = ViewCache::scope(&account("TOKEN-A"));
    let listed: Item = serde_json::from_value(serde_json::json!({
        "Id": "m1", "Name": "Die Brücke", "Type": "Movie", "ProductionYear": 1959,
        "Overview": "Ein Dorf, eine Brücke, sieben Jungen.", "Genres": ["Drama", "Krieg"],
        "CommunityRating": 8.1, "OfficialRating": "FSK 12", "RunTimeTicks": 6_000_000_000_i64,
        "ImageTags": {"Primary": "p1"}, "BackdropImageTags": ["b1"]
    }))
    .unwrap();
    let ticket = cache.ticket(&scope);
    cache.note_tiles(&ticket, &[listed]);

    let net = Script::new(|_| Some("{}".into()));
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let detail = LegacyDetail::new(&Arc::clone(&net), &with(&cache), &account("TOKEN-A")).unwrap();

    let seed: serde_json::Value = serde_json::from_str(&detail.title_seed("m1")).unwrap();
    assert_eq!(seed["name"], "Die Brücke");
    assert_eq!(
        seed["beschreibung"],
        "Ein Dorf, eine Brücke, sieben Jungen."
    );
    assert_eq!(seed["bewertung"], 8.1);
    assert_eq!(seed["freigabe"], "FSK 12");
    assert_eq!(seed["planDa"], false, "a seed has no playback plan");
    assert_eq!(seed["vorab"], true);
    assert!(
        seed["kopfbild"]
            .as_str()
            .is_some_and(|a| a.contains("/Items/m1/Images/"))
    );
    assert!(
        seed["nebenzeile"]
            .as_str()
            .is_some_and(|l| l.contains("Drama")),
        "the genre line is in frame 1: {seed}"
    );

    assert_eq!(detail.title_seed("unknown"), "", "nothing stored: no seed");
    assert_eq!(detail.series_seed("unknown"), "");
    assert_eq!(detail.episodes_seed("unknown", "s1"), "");
}

#[test]
fn a_seed_from_a_poster_only_tile_names_no_head_picture_and_the_slot_shows_the_runtime() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let scope = ViewCache::scope(&account("TOKEN-A"));
    let listed: Item = serde_json::from_value(serde_json::json!({
        "Id": "m2", "Name": "Sommerregen", "Type": "Movie", "RunTimeTicks": 6_000_000_000_i64,
        "ImageTags": {"Primary": "p1"}
    }))
    .unwrap();
    let series: Item = serde_json::from_value(serde_json::json!({
        "Id": "s1", "Name": "Hafenlichter", "Type": "Series", "ChildCount": 1,
        "ImageTags": {"Primary": "p2"}
    }))
    .unwrap();
    let ticket = cache.ticket(&scope);
    cache.note_tiles(&ticket, &[listed, series]);

    let net = Script::new(|_| Some("{}".into()));
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let detail = LegacyDetail::new(&Arc::clone(&net), &with(&cache), &account("TOKEN-A")).unwrap();

    let seed: serde_json::Value = serde_json::from_str(&detail.title_seed("m2")).unwrap();
    assert!(
        seed.get("kopfbild").is_none_or(serde_json::Value::is_null),
        "the poster must not stand in the landscape head: {seed}"
    );
    assert!(
        seed["restzeit"].is_string(),
        "a never-started title shows its runtime in the slot under Play: {seed}"
    );

    let seed: serde_json::Value = serde_json::from_str(&detail.series_seed("s1")).unwrap();
    assert_eq!(
        seed["staffelpfeil"], true,
        "the season chevron is always shown"
    );
    assert!(
        seed.get("kopfbild").is_none_or(serde_json::Value::is_null),
        "{seed}"
    );
}

#[test]
fn a_play_seed_has_the_player_top_bar_facts_of_a_stored_title_and_nothing_without_a_copy() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let scope = ViewCache::scope(&account("TOKEN-A"));
    let movie: Item = serde_json::from_value(serde_json::json!({
        "Id": "m1", "Name": "Die Brücke", "Type": "Movie", "ProductionYear": 1959,
        "RunTimeTicks": 6_000_000_000_i64, "ImageTags": {"Primary": "p1"}
    }))
    .unwrap();
    let episode: Item = serde_json::from_value(serde_json::json!({
        "Id": "e3", "Name": "Der Hafen", "Type": "Episode", "SeriesName": "Hafenlichter", "SeriesId": "s1",
        "SeasonId": "s1-2", "ParentIndexNumber": 2, "IndexNumber": 3, "RunTimeTicks": 2_700_000_000_i64
    }))
    .unwrap();
    let ticket = cache.ticket(&scope);
    cache.note_tiles(&ticket, &[movie, episode]);

    let net = Script::new(|_| Some("{}".into()));
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let detail = LegacyDetail::new(&Arc::clone(&net), &with(&cache), &account("TOKEN-A")).unwrap();

    let film: serde_json::Value = serde_json::from_str(&detail.play_seed("m1")).unwrap();
    assert_eq!(film["titel"], "Die Brücke");
    assert_eq!(film["episode"], false, "a film has no episode slot: {film}");
    assert_eq!(film["kopfzeile"], "Die Brücke");
    assert!(
        film["nebenzeile"]
            .as_str()
            .is_some_and(|l| l.contains("1959")),
        "the film's meta line is year and runtime: {film}"
    );
    assert!(film.get("serieId").is_none());

    let folge: serde_json::Value = serde_json::from_str(&detail.play_seed("e3")).unwrap();
    assert_eq!(folge["episode"], true);
    assert_eq!(
        folge["kopfzeile"], "Hafenlichter",
        "the bar's title is the series"
    );
    assert_eq!(folge["serieId"], "s1");
    assert_eq!(folge["staffelId"], "s1-2");
    assert_eq!(folge["staffelNr"], 2);
    assert_eq!(folge["folgeNr"], 3);
    assert_eq!(folge["itemId"], "e3");

    assert_eq!(
        detail.play_seed("unknown"),
        "",
        "nothing stored: no seed, the page's `kopf` is the source"
    );
}

/// A series server: two seasons, the viewer in season 2 at episode 2, a backdrop for the head.
fn series_server() -> Arc<Script> {
    series_server_with(true)
}

/// [`series_server`]; without `backdrop` the series has only a poster and every episode a still (the head then shows
/// the next episode's still, as on the fixture's Küstenwache).
fn series_server_with(backdrop: bool) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path();
        let season = |n: i64| serde_json::json!({"Id": format!("se{n}"), "Name": format!("Staffel {n}"), "Type": "Season", "IndexNumber": n});
        let episode = |s: i64, n: i64| {
            serde_json::json!({"Id": format!("e{s}-{n}"), "Name": format!("Folge {n}"), "Type": "Episode",
            "IndexNumber": n, "ParentIndexNumber": s, "SeasonId": format!("se{s}"), "SeriesId": "ser",
            "ImageTags": {"Primary": format!("pe{s}{n}")}})
        };
        if p.ends_with("/Items/ser") {
            let mut series = serde_json::json!({"Id": "ser", "Name": "Küstenwache", "Type": "Series", "ProductionYear": 2024,
                "ImageTags": {"Primary": "p1"}});
            if backdrop {
                series["BackdropImageTags"] = serde_json::json!(["b1"]);
            }
            return Some(series.to_string());
        }
        if p.ends_with("Shows/NextUp") {
            return Some(common::script::list(&[episode(2, 2)], 1));
        }
        if p.ends_with("Shows/ser/Seasons") {
            return Some(common::script::list(&[season(1), season(2)], 2));
        }
        if p.ends_with("Shows/ser/Episodes") {
            let s = common::script::param(r, "seasonId")
                .and_then(|id| id.trim_start_matches("se").parse().ok())
                .unwrap_or(1);
            let rows: Vec<_> = (1..=4).map(|n| episode(s, n)).collect();
            return Some(common::script::list(&rows, 4));
        }
        Some("{\"Items\":[]}".into())
    })
}

/// One season is counted, not named: the series answer carries `staffelzahl` 1 and no `staffelzeile`, as the series page's
/// facts line on Apple ("1 Staffel").
#[test]
fn a_series_with_one_season_is_counted_not_named() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let net = Script::new(|r| {
        let p = r.url.path();
        if p.ends_with("/Items/ser") {
            return Some(serde_json::json!({"Id": "ser", "Name": "Küstenwache", "Type": "Series", "ProductionYear": 2024}).to_string());
        }
        if p.ends_with("Shows/ser/Seasons") {
            return Some(common::script::list(
                &[
                    serde_json::json!({"Id": "se2", "Name": "Staffel 2", "Type": "Season", "IndexNumber": 2}),
                ],
                1,
            ));
        }
        Some("{\"Items\":[]}".into())
    });
    let live = LegacyDetail::new(&net, &with(&cache), &account("TOKEN-A")).unwrap();
    let answer: serde_json::Value =
        serde_json::from_str(&futures_executor::block_on(live.series("ser")).unwrap()).unwrap();
    assert_eq!(answer["staffelzahl"], 1, "{answer}");
    assert!(answer.get("staffelzeile").is_none(), "{answer}");
}

/// The page leaves a season without an episode out, the player's season list keeps it. When the server gives no season
/// list, the answer says so instead of looking like a series without seasons.
#[test]
fn a_series_names_the_players_seasons_and_a_missing_season_list() {
    let served = |seasons: bool| {
        Script::new(move |r| {
            let p = r.url.path();
            if p.ends_with("Shows/ser/Seasons") {
                return seasons.then(|| {
                    common::script::list(
                        &[
                            serde_json::json!({"Id": "se1", "Name": "Staffel 1", "Type": "Season", "IndexNumber": 1, "ChildCount": 0}),
                            serde_json::json!({"Id": "se2", "Name": "Staffel 2", "Type": "Season", "IndexNumber": 2, "ChildCount": 4}),
                        ],
                        2,
                    )
                });
            }
            if p.ends_with("/Items/ser") {
                return Some(
                    serde_json::json!({"Id": "ser", "Name": "Die Serie", "Type": "Series"})
                        .to_string(),
                );
            }
            Some("{\"Items\":[]}".into())
        })
    };
    let answer = |net: &Arc<Script>| -> serde_json::Value {
        let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
        let live = LegacyDetail::new(net, &with(&cache), &account("TOKEN-A")).unwrap();
        serde_json::from_str(&futures_executor::block_on(live.series("ser")).unwrap()).unwrap()
    };
    let ids = |list: &serde_json::Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect()
    };

    let full = answer(&served(true));
    assert_eq!(ids(&full["staffeln"]), ["se2"], "{full}");
    assert_eq!(ids(&full["staffelnPlayer"]), ["se1", "se2"], "{full}");
    assert!(full.get("staffelnFehlen").is_none(), "{full}");

    let refused = answer(&served(false));
    assert_eq!(refused["staffelnFehlen"], true, "{refused}");
    assert!(refused.get("staffelnPlayer").is_none(), "{refused}");
}

/// A visit through the old facade leaves what the page learned in the account's store: after a restart (a new facade,
/// no server) the seed has the seasons, the resume episode, the episode rows and the same head picture as the answer.
#[test]
fn a_series_visit_seeds_the_next_open_after_a_restart() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let live = LegacyDetail::new(&series_server(), &with(&cache), &account("TOKEN-A")).unwrap();
    assert_eq!(
        live.series_seed("ser"),
        "",
        "nothing stored before the visit"
    );

    let answer: serde_json::Value =
        serde_json::from_str(&futures_executor::block_on(live.series("ser")).unwrap()).unwrap();
    futures_executor::block_on(live.episodes("ser", "se2")).unwrap();
    drop(live);

    let net = Script::new(|_| Some("{}".into()));
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let restarted = LegacyDetail::new(&net, &with(&cache), &account("TOKEN-A")).unwrap();
    let seed: serde_json::Value = serde_json::from_str(&restarted.series_seed("ser")).unwrap();
    assert_eq!(seed["gewaehlt"], "se2", "{seed}");
    assert_eq!(seed["staffeln"].as_array().map(Vec::len), Some(2));
    assert_eq!(seed["stand"]["staffel"], 2);
    assert_eq!(seed["stand"]["folge"], 2);
    assert_eq!(seed["knopftext"], answer["knopftext"]);
    assert_eq!(seed["staffelzahl"], answer["staffelzahl"]);
    assert_eq!(
        seed["kopfbild"], answer["kopfbild"],
        "the head the tap prefetches is the one the answer shows"
    );
    let rows: serde_json::Value =
        serde_json::from_str(&restarted.episodes_seed("ser", "se2")).unwrap();
    assert_eq!(rows.as_array().map(Vec::len), Some(4));
}

/// A series without a backdrop shows the next episode's still in its head. After a restart the seed names that still at
/// once (the stored shape knows the episode), so the tap's prefetch and the page's first frame ask for the picture the
/// answer shows; before, the seed named none and the picture only started once the series answered, after the zoom.
#[test]
fn a_series_without_backdrop_seeds_the_next_episodes_still_after_a_restart() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let live = LegacyDetail::new(
        &series_server_with(false),
        &with(&cache),
        &account("TOKEN-A"),
    )
    .unwrap();
    let answer: serde_json::Value =
        serde_json::from_str(&futures_executor::block_on(live.series("ser")).unwrap()).unwrap();
    drop(live);
    assert!(
        answer["kopfbild"]
            .as_str()
            .is_some_and(|a| a.contains("/Items/e2-2/")),
        "{answer}"
    );

    let net = Script::new(|_| Some("{}".into()));
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let restarted = LegacyDetail::new(&net, &with(&cache), &account("TOKEN-A")).unwrap();
    let seed: serde_json::Value = serde_json::from_str(&restarted.series_seed("ser")).unwrap();
    assert_eq!(seed["kopfbild"], answer["kopfbild"], "{seed}");
}

/// The head picture and the episode stills carry their BlurHash as the native pages' facts do, so the old facade's pages
/// show the picture's blur in the first frame too; without hashes the keys are absent.
#[test]
fn heads_and_stills_carry_their_blur_hash_when_the_server_named_one() {
    const HASH: &str = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let scope = ViewCache::scope(&account("TOKEN-A"));
    let tile = |id: &str, kind: &str, hashes: bool| -> Item {
        let mut item = serde_json::json!({"Id": id, "Name": "Hafenlichter", "Type": kind, "BackdropImageTags": ["b1"]});
        if hashes {
            item["ImageBlurHashes"] = serde_json::json!({"Backdrop": {"b1": HASH}});
        }
        serde_json::from_value(item).unwrap()
    };
    let ticket = cache.ticket(&scope);
    cache.note_tiles(
        &ticket,
        &[
            tile("m1", "Movie", true),
            tile("m2", "Movie", false),
            tile("s1", "Series", true),
            tile("s2", "Series", false),
        ],
    );
    let net = Script::new(|r| {
        r.url.path().ends_with("Shows/s1/Episodes").then(|| {
            let episode = |n: i64| {
                serde_json::json!({"Id": format!("e{n}"), "Name": format!("Folge {n}"), "Type": "Episode",
                "IndexNumber": n, "ParentIndexNumber": 1, "SeasonId": "se1", "SeriesId": "s1",
                "ImageTags": {"Primary": "still"}})
            };
            let mut hashed = episode(1);
            hashed["ImageBlurHashes"] = serde_json::json!({"Primary": {"still": HASH}});
            common::script::list(&[hashed, episode(2)], 2)
        })
    });
    let detail = LegacyDetail::new(&net, &with(&cache), &account("TOKEN-A")).unwrap();
    let read = |text: String| -> serde_json::Value { serde_json::from_str(&text).unwrap() };

    let film = read(detail.title_seed("m1"));
    assert_eq!(film["kopfbildUnschaerfe"], HASH, "{film}");
    let film = read(detail.title_seed("m2"));
    assert!(film.get("kopfbildUnschaerfe").is_none(), "{film}");
    let series = read(detail.series_seed("s1"));
    assert_eq!(series["kopfbildUnschaerfe"], HASH, "{series}");
    let series = read(detail.series_seed("s2"));
    assert!(series.get("kopfbildUnschaerfe").is_none(), "{series}");

    let rows = read(futures_executor::block_on(detail.episodes("s1", "se1")).unwrap());
    assert_eq!(rows[0]["bildUnschaerfe"], HASH, "{rows}");
    assert!(rows[1].get("bildUnschaerfe").is_none(), "{rows}");
}

/// F-583: the hold menu of a tile in the watchlist, a library, a genre or the search offered to put a title on the watchlist that is
/// on it: only the home rows kept what they said of their titles. Taken off, the title is off everywhere.
/// Red: `perl -pi -e 's/cache\.note_tiles\(ticket, items\);//' crates/swiftly-vm/src/legacy_library.rs`
#[test]
fn a_title_known_from_a_list_only_is_on_the_watchlist_in_its_menu() {
    let answer = r#"{"Items":[{"Id":"m1","Name":"Die Brücke","Type":"Movie","UserData":{"IsFavorite":true,"Played":false}}],"TotalRecordCount":1}"#;
    let who = account("TOKEN-A");
    let args = LegacyPageArgs {
        library: "lib".into(),
        art: "movies".into(),
        count: 50,
        ..LegacyPageArgs::default()
    };
    for place in ["watchlist", "library", "genre", "genre page", "search"] {
        let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
        let host = with(&cache);
        let net = Script::new(move |_| Some(answer.into()));
        let call = match place {
            "watchlist" => LegacyLibraryCall::Watchlist,
            "genre" => LegacyLibraryCall::Genre("Drama".into()),
            "genre page" => LegacyLibraryCall::GenrePage("Drama".into()),
            _ => LegacyLibraryCall::Page,
        };
        let list = futures_executor::block_on(async {
            if place == "search" {
                legacy_search_json(&net, &host, &who, "brücke", &[]).await
            } else {
                legacy_library_json(&net, &host, &who, call, &args).await
            }
        })
        .unwrap();
        assert!(list.contains("m1"), "{place}: {list}");
        let detail = LegacyDetail::new(&net, &host, &who).unwrap();
        let on = || -> serde_json::Value {
            let seed: serde_json::Value = serde_json::from_str(&detail.title_seed("m1")).unwrap();
            seed["gemerkt"].clone()
        };
        assert_eq!(on(), true, "{place}");
        // Red: `perl -pi -e 's/cache\.note_remembered\(scope, id, on\);//' crates/swiftly-vm/src/legacy_detail.rs`
        assert_eq!(futures_executor::block_on(detail.remember("m1", false)), "");
        assert_eq!(on(), false, "{place}: taken off");
    }
}
