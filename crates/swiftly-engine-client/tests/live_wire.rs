//! Live comparison against the lab Engine: the v1 answers, mapped, against the Jellyfin-compatible
//! answers of the same server (counts and order). Ignored by default:
//! `cargo test -p swiftly-engine-client --test live_wire -- --ignored --nocapture`.
//! Reads the sign-in of the test account from the file named in `SWIFTLY_LAB_LOGIN` (lines
//! `User:` and `Password:`); nothing of it is printed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use swiftly_engine_client::{EngineClient, EngineConfig, ItemsQuery, map};
use swiftly_jellyfin::{ClientConfig, ItemsQuery as JQuery, JellyfinClient, ServerKind};
use swiftly_net::ReqwestTransport;

const LAB: &str = "http://192.168.1.101:18100";

fn names(items: &[swiftly_model::Item]) -> Vec<String> {
    items.iter().map(|i| i.name.clone()).collect()
}

fn n<T>(o: &Option<Vec<T>>) -> usize {
    o.as_ref().map_or(0, Vec::len)
}

type Jelly = JellyfinClient<ReqwestTransport>;

/// Both clients of the lab Engine signed in as the test account (`None`: no login file given).
async fn connect() -> Option<(Jelly, EngineClient<ReqwestTransport>, String)> {
    let Ok(file) = std::env::var("SWIFTLY_LAB_LOGIN") else {
        println!("SKIP: SWIFTLY_LAB_LOGIN not set");
        return None;
    };
    // The file itself, or a folder that holds `gatea-login.txt`.
    let mut path = std::path::PathBuf::from(file);
    if path.is_dir() {
        path.push("gatea-login.txt");
    }
    let text = std::fs::read_to_string(path).unwrap();
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .map(|v| v.trim().to_owned())
            .unwrap()
    };
    let (user, pass) = (field("User:"), field("Password:"));
    let jelly = JellyfinClient::new(
        ReqwestTransport::new().unwrap(),
        LAB,
        ClientConfig::new("swiftly-wire-test", "Wire test", "0.0.0").kind(ServerKind::Swiftly),
    )
    .unwrap();
    let auth = jelly.authenticate(&user, &pass).await.unwrap();
    let engine = EngineClient::new(
        ReqwestTransport::new().unwrap(),
        LAB,
        EngineConfig {
            device_id: "swiftly-wire-test".into(),
            device_name: "Wire test".into(),
            client: "Swiftly Player".into(),
            client_version: "0.0.0".into(),
        },
    )
    .unwrap();
    // The Jellyfin-compatible token as the v1 bearer token (what the app does).
    engine.set_token(Some(auth.access_token.clone()));
    Some((jelly, engine, auth.user_id))
}

#[tokio::test]
#[ignore = "needs the lab Engine and SWIFTLY_LAB_LOGIN"]
async fn v1_and_the_jellyfin_path_agree() {
    let Some((jelly, engine, _)) = connect().await else {
        return;
    };
    let sys = jelly.engine_system().await.unwrap();
    assert!(sys.is_engine());

    // Libraries.
    let v1_libs = map::libraries(&engine.libraries().await.unwrap());
    let jf_libs = jelly.user_views(false).await.unwrap();
    println!("libraries v1={} jellyfin={}", v1_libs.len(), jf_libs.len());
    println!("  same names: {}", names(&v1_libs) == names(&jf_libs));

    // Home.
    let home = engine.home(None).await.unwrap();
    let jf_resume = jelly.resume_items(50).await.unwrap();
    println!(
        "home continue v1={} jellyfin={} | next-up v1={} | latest rows v1={}",
        home.continue_watching.len(),
        jf_resume.len(),
        home.next_up.len(),
        home.latest.len()
    );
    println!(
        "  continue same order: {}",
        names(&map::items(&home.continue_watching)) == names(&jf_resume)
    );

    // The library list of the first library.
    let lib = engine.libraries().await.unwrap().libraries[0].id.clone();
    let page = engine
        .items(&ItemsQuery {
            library_id: Some(lib.clone()),
            recursive: Some(true),
            limit: Some(200),
            ..ItemsQuery::default()
        })
        .await
        .unwrap();
    let jf_page = jelly
        .items(&JQuery {
            parent_id: Some(lib.to_string()),
            recursive: true,
            limit: 200,
            ..JQuery::default()
        })
        .await
        .unwrap();
    let mapped = map::page(&page);
    let (mut a, mut b) = (names(&mapped.items), names(&jf_page.items));
    println!(
        "library list v1={} (total {}) jellyfin={} (total {})",
        a.len(),
        mapped.total_record_count,
        b.len(),
        jf_page.total_record_count
    );
    println!("  same order: {}", a == b);
    a.sort();
    b.sort();
    println!("  same set: {}", a == b);

    // One movie and one series that really carry cast, genres and sources: the full item of the
    // first candidates is read on the Jellyfin side (the richer one) until one qualifies.
    let mut movie = None;
    let mut series = None;
    for (kind, slot) in [("Movie", &mut movie), ("Series", &mut series)] {
        let p = jelly
            .items(&JQuery {
                recursive: true,
                limit: 40,
                include_item_types: vec![kind.to_owned()],
                ..JQuery::default()
            })
            .await
            .unwrap();
        for i in p.items {
            let full = jelly.item(&i.id).await.unwrap();
            if n(&full.people) > 0 && n(&full.genres) > 0 && n(&full.studios) > 0 {
                *slot = Some(full);
                break;
            }
        }
    }
    println!(
        "picked movie={} series={}",
        movie.is_some(),
        series.is_some()
    );
    for (label, pick) in [("movie", movie), ("series", series)] {
        let Some(pick) = pick else { continue };
        // Search by the title.
        let v1_hits = map::search(&engine.search(&pick.name, &[], Some(40)).await.unwrap());
        let jf_hits = jelly.search(&pick.name, 40).await.unwrap();
        println!(
            "[{label}] search v1={} jellyfin={} | same order: {} | v1 has the title: {}",
            v1_hits.len(),
            jf_hits.len(),
            names(&v1_hits) == names(&jf_hits),
            v1_hits.iter().any(|h| h.id == pick.id)
        );
        // Detail.
        let id: swiftly_proto::v1::Id = pick.id.parse().unwrap();
        let item = engine.item(&id).await.unwrap();
        let cast = engine.people(&id).await.unwrap();
        let v1_item = map::item_with_people(&item, &cast);
        let jf_item = pick;
        let streams = |i: &swiftly_model::Item| -> usize {
            i.media_sources.as_ref().map_or(0, |s| {
                s.iter()
                    .map(|m| m.media_streams.as_ref().map_or(0, Vec::len))
                    .sum()
            })
        };
        println!(
            "[{label}] detail name same: {} | people v1={} jellyfin={} | genres v1={} jellyfin={} | studios v1={} jellyfin={} | sources v1={} jellyfin={} | streams v1={} jellyfin={}",
            v1_item.name == jf_item.name,
            n(&v1_item.people),
            n(&jf_item.people),
            n(&v1_item.genres),
            n(&jf_item.genres),
            n(&v1_item.studios),
            n(&jf_item.studios),
            n(&v1_item.media_sources),
            n(&jf_item.media_sources),
            streams(&v1_item),
            streams(&jf_item),
        );
        let a: Vec<String> = v1_item
            .people
            .iter()
            .flatten()
            .map(|p| p.name.clone())
            .collect();
        let b: Vec<String> = jf_item
            .people
            .iter()
            .flatten()
            .map(|p| p.name.clone())
            .collect();
        println!("[{label}] people same order: {}", a == b);
    }

    // Next up and the newest rail.
    let jf_next = jelly.next_up(50).await.unwrap();
    println!(
        "next-up v1={} jellyfin={} | same order: {}",
        home.next_up.len(),
        jf_next.len(),
        names(&map::items(&home.next_up)) == names(&jf_next)
    );
    let mut rows: Vec<&swiftly_proto::v1::Item> =
        home.latest.iter().flat_map(|r| r.items.iter()).collect();
    rows.sort_by_key(|i| std::cmp::Reverse(i.added_at));
    let v1_new: Vec<swiftly_proto::v1::Item> = rows.into_iter().cloned().collect();
    let v1_new = names(&map::items(&v1_new));
    // The app's own "Neu hinzugefügt" rail on the Jellyfin path: 24 shown, 200 fetched.
    let jf_new = names(
        &swiftly_library::HomePageSource::last_added(&jelly, None, 200, 24)
            .await
            .unwrap_or_default(),
    );
    let v1_new: Vec<String> = v1_new.into_iter().take(24).collect();
    println!(
        "new rail v1={} jellyfin={} | same order: {}",
        v1_new.len(),
        jf_new.len(),
        v1_new == jf_new
    );
    println!("  v1: {v1_new:?}");
    println!("  jf: {jf_new:?}");
}

/// Every leaf where the two JSON values differ, as `path: v1 | jellyfin`.
fn leaf_diffs(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value::{Array, Object};
    match (a, b) {
        (Object(x), Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let p = format!("{path}.{k}");
                match (x.get(k), y.get(k)) {
                    (Some(l), Some(r)) => leaf_diffs(&p, l, r, out),
                    (Some(l), None) => out.push(format!("{p}: {l} | -")),
                    (None, Some(r)) => out.push(format!("{p}: - | {r}")),
                    (None, None) => {}
                }
            }
        }
        (Array(x), Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{path}: {} entries | {} entries", x.len(), y.len()));
            }
            for (i, (l, r)) in x.iter().zip(y).enumerate() {
                leaf_diffs(&format!("{path}[{i}]"), l, r, out);
            }
        }
        _ if a != b => out.push(format!("{path}: {a} | {b}")),
        _ => {}
    }
}

/// Per-track fields only a playback answer uses (the address of a subtitle file and how it is delivered): v1's detail does not carry them.
const PLAYBACK_ONLY: [&str; 2] = [".DeliveryUrl", ".DeliveryMethod"];

/// Fields v1 carries for the detail page: any difference here is a regression.
const COVERED: [&str; 26] = [
    ".PremiereDate",
    ".ProviderIds",
    ".Taglines",
    ".ChildCount",
    ".RecursiveItemCount",
    ".LocalTrailerCount",
    ".LocationType",
    ".UserData",
    ".BackdropImageTags",
    ".SeriesId",
    ".SeriesName",
    ".SeriesPrimaryImageTag",
    ".SeasonId",
    ".ParentBackdropImageTags",
    ".ParentBackdropItemId",
    ".ParentLogoImageTag",
    ".ParentThumbImageTag",
    ".Name",
    ".Type",
    ".Genres",
    ".Studios",
    ".People",
    ".MediaSources",
    ".Overview",
    ".RunTimeTicks",
    ".OfficialRating",
];

#[tokio::test]
#[ignore = "needs the lab Engine and SWIFTLY_LAB_LOGIN"]
async fn v1_detail_and_latest_match_the_jellyfin_route() {
    let Some((jelly, engine, user_id)) = connect().await else {
        return;
    };
    // One real movie, series and episode that carry genres, tracks and cast where the title has them.
    let mut picks: Vec<(&str, swiftly_model::Item)> = Vec::new();
    for kind in ["Movie", "Series", "Episode"] {
        let p = jelly
            .items(&JQuery {
                recursive: true,
                limit: 60,
                include_item_types: vec![kind.to_owned()],
                ..JQuery::default()
            })
            .await
            .unwrap();
        let mut best = None;
        for i in p.items {
            let full = jelly.item(&i.id).await.unwrap();
            let rich = n(&full.people) > 0 && n(&full.genres) > 0 && n(&full.studios) > 0;
            let has_files = full.media_sources.as_ref().is_some_and(|s| {
                s.iter()
                    .any(|m| m.media_streams.as_ref().is_some_and(|t| t.len() > 1))
            });
            if kind == "Series" && rich
                || kind != "Series" && has_files && (rich || kind == "Episode")
            {
                best = Some(full);
                break;
            }
            best = best.or(Some(full));
        }
        picks.push((kind, best.expect("the lab has this kind")));
    }
    let mut regressions = Vec::new();
    for (label, jf) in picks {
        let id: swiftly_proto::v1::Id = jf.id.parse().unwrap();
        let v1_item = engine.detail(&id).await.unwrap();
        let (a, b) = (
            serde_json::to_value(&v1_item).unwrap(),
            serde_json::to_value(&jf).unwrap(),
        );
        let mut diffs = Vec::new();
        leaf_diffs("", &a, &b, &mut diffs);
        println!(
            "[{label}] {} ({} diffs v1 | jellyfin)",
            jf.name,
            diffs.len()
        );
        let mut playback_only = 0;
        for d in &diffs {
            let covered = COVERED.iter().any(|c| d.starts_with(c));
            let path = d.split(':').next().unwrap_or_default();
            // The Jellyfin route stamps times to the millisecond, v1 to the second.
            if path.ends_with(".LastPlayedDate") || path.ends_with(".DateCreated") {
                continue;
            }
            if covered && PLAYBACK_ONLY.iter().any(|f| path.ends_with(f)) {
                playback_only += 1;
                continue;
            }
            println!("  {}{d}", if covered { "COVERED " } else { "" });
            if covered {
                regressions.push(format!("[{label}] {d}"));
            }
        }
        println!("  ({playback_only} playback-only track fields not carried)");
    }

    // The newest additions: v1 against the Jellyfin route's own `Items/Latest`.
    for (label, group) in [("grouped", true), ("single", false)] {
        let jf: Vec<swiftly_model::Item> = serde_json::from_value(
            jelly
                .raw_json(
                    "Items/Latest",
                    &[
                        ("userId", &user_id),
                        ("Limit", "20"),
                        ("GroupItems", if group { "true" } else { "false" }),
                    ],
                )
                .await
                .unwrap(),
        )
        .unwrap();
        let v1_page = engine.latest(None, Some(20), group).await.unwrap();
        let v1_list = map::latest(&v1_page);
        let key = |l: &[swiftly_model::Item]| -> Vec<(String, Option<String>, String)> {
            l.iter()
                .map(|i| (i.id.clone(), i.type_.clone(), i.name.clone()))
                .collect()
        };
        let same = key(&v1_list) == key(&jf);
        println!(
            "latest {label}: v1={} jellyfin={} same ids, kinds, names in order: {same}",
            v1_list.len(),
            jf.len()
        );
        if !same {
            regressions.push(format!("latest {label}: order or content differs"));
        }
    }
    assert!(regressions.is_empty(), "{regressions:#?}");
}
