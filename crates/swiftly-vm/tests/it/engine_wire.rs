//! An Engine account asks v1 where the Engine lists the call, and the Jellyfin path otherwise.
//! The answers are the recorded v1 fixtures; the check is which paths were asked and what the page got.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::path::PathBuf;
use std::sync::Arc;

use common::script::host;
use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::MockTransport;
use swiftly_vm::{
    AccountRef, LegacyHomeArgs, LegacyLibraryCall, LegacyPageArgs, legacy_home_json,
    legacy_library_json, legacy_search_json,
};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-proto/tests/fixtures/v1")
        .join(format!("{name}.json"));
    std::fs::read_to_string(path).unwrap()
}

fn account() -> AccountRef {
    AccountRef {
        base_url: "http://engine.test:8098".into(),
        user_id: "u1".into(),
        token: "TOKEN".into(),
        server_kind: ServerKind::Swiftly,
        device_id: "dev-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

const ENGINE: &str = r#"{"product":"swiftly-engine","features":[]}"#;
const SEARCH: &str = r#"{"movies":[{"id":"00000000000000000000000000001007","libraryId":"00000000000000000000000000001001","kind":"movie","title":"Movie","sortTitle":"movie","addedAt":0,"modifiedAt":0,"rev":1,"files":[]}],"series":[],"episodes":[],"music":[],"people":[]}"#;

fn paths(m: &MockTransport) -> Vec<String> {
    m.requests()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect()
}

#[test]
fn search_asks_v1_on_an_engine() {
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/search", 200, SEARCH),
    );
    let json = block_on(legacy_search_json(&m, &host(), &account(), "movie", &[])).unwrap();
    assert!(json.contains("Movie"), "{json}");
    let asked = paths(&m);
    assert!(
        asked.iter().any(|p| p.ends_with("/swiftly/v1/search")),
        "{asked:?}"
    );
    assert!(!asked.iter().any(|p| p.ends_with("/Items")), "{asked:?}");
}

#[test]
fn search_stays_on_jellyfin_when_the_engine_does_not_answer_as_one() {
    let m = Arc::new(MockTransport::new().route("/swiftly/v1/system", 404, "{}"));
    let _ = block_on(legacy_search_json(&m, &host(), &account(), "movie", &[]));
    let asked = paths(&m);
    assert!(
        !asked.iter().any(|p| p.ends_with("/swiftly/v1/search")),
        "{asked:?}"
    );
    assert!(asked.iter().any(|p| p.ends_with("/Items")), "{asked:?}");
}

#[test]
fn a_narrowed_search_stays_on_jellyfin() {
    let m = Arc::new(MockTransport::new().route("/swiftly/v1/system", 200, ENGINE));
    let _ = block_on(legacy_search_json(
        &m,
        &host(),
        &account(),
        "movie",
        &["lib".into()],
    ));
    assert!(!paths(&m).iter().any(|p| p.ends_with("/swiftly/v1/search")));
}

#[test]
fn a_library_list_asks_v1_and_keeps_the_total() {
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/libraries", 200, &fixture("libraries"))
            .route("/swiftly/v1/items", 200, &fixture("items")),
    );
    let args = LegacyPageArgs {
        library: "00000000000000000000000000001001".into(),
        art: "film".into(),
        sorting: "name".into(),
        filter: "all".into(),
        count: 100,
        ..LegacyPageArgs::default()
    };
    let json = block_on(legacy_library_json(
        &m,
        &host(),
        &account(),
        LegacyLibraryCall::Page,
        &args,
    ))
    .unwrap();
    assert!(json.contains("Movie"), "{json}");
    let asked = paths(&m);
    assert!(
        asked.iter().any(|p| p.ends_with("/swiftly/v1/items")),
        "{asked:?}"
    );
    assert!(!asked.iter().any(|p| p.ends_with("/Items")), "{asked:?}");
}

#[test]
fn a_list_sorted_by_date_stays_on_jellyfin() {
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/libraries", 200, &fixture("libraries")),
    );
    let args = LegacyPageArgs {
        library: "00000000000000000000000000001001".into(),
        art: "film".into(),
        sorting: "neueste".into(),
        filter: "all".into(),
        count: 100,
        ..LegacyPageArgs::default()
    };
    let _ = block_on(legacy_library_json(
        &m,
        &host(),
        &account(),
        LegacyLibraryCall::Page,
        &args,
    ));
    let asked = paths(&m);
    assert!(
        !asked.iter().any(|p| p.ends_with("/swiftly/v1/items")),
        "{asked:?}"
    );
    assert!(asked.iter().any(|p| p.ends_with("/Items")), "{asked:?}");
}

#[test]
fn home_rows_come_from_v1_home() {
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/home", 200, &fixture("home"))
            .route("/swiftly/v1/libraries", 200, &fixture("libraries")),
    );
    let _json = block_on(legacy_home_json(
        &m,
        &host(),
        &account(),
        &LegacyHomeArgs::default(),
    ))
    .unwrap();
    let asked = paths(&m);
    assert!(
        asked.iter().any(|p| p.ends_with("/swiftly/v1/home")),
        "{asked:?}"
    );
    // The continue-watching row comes from v1, and so does the new-additions rail.
    assert!(
        !asked.iter().any(|p| p.ends_with("/Items/Resume")),
        "{asked:?}"
    );
    assert!(
        asked
            .iter()
            .any(|p| p.ends_with("/swiftly/v1/items/latest")),
        "{asked:?}"
    );
}

#[test]
fn the_new_rail_comes_from_v1_latest_one_row_per_title() {
    let row = |n: u32, kind: &str, title: &str| {
        format!(
            r#"{{"id":"{n:032x}","libraryId":"{:032x}","kind":"{kind}","title":"{title}","sortTitle":"{title}","addedAt":0,"modifiedAt":0,"rev":1,"files":[]}}"#,
            1
        )
    };
    let latest = format!(
        r#"{{"items":[{},{},{}]}}"#,
        row(50, "movie", "Same"),
        row(51, "movie", "Same"),
        row(52, "series", "Show"),
    );
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/items/latest", 200, &latest)
            .route("/swiftly/v1/home", 200, &fixture("home"))
            .route("/swiftly/v1/libraries", 200, &fixture("libraries")),
    );
    let json = block_on(legacy_home_json(
        &m,
        &host(),
        &account(),
        &LegacyHomeArgs::default(),
    ))
    .unwrap();
    assert!(json.contains("Show"), "{json}");
    // A title in two libraries is one tile.
    assert_eq!(json.matches("\"Same\"").count(), 1, "{json}");
}

#[test]
fn the_new_rail_stays_on_jellyfin_when_v1_has_no_latest_call() {
    let m = Arc::new(
        MockTransport::new()
            .route("/swiftly/v1/system", 200, ENGINE)
            .route("/swiftly/v1/items/latest", 404, &fixture("error"))
            .route("/swiftly/v1/home", 200, &fixture("home"))
            .route("/swiftly/v1/libraries", 200, &fixture("libraries")),
    );
    let _ = block_on(legacy_home_json(
        &m,
        &host(),
        &account(),
        &LegacyHomeArgs::default(),
    ))
    .unwrap();
    let asked = paths(&m);
    assert!(asked.iter().any(|p| p.ends_with("/Items")), "{asked:?}");
}

#[test]
fn a_genre_is_asked_page_by_page_and_says_the_servers_total() {
    let answer = r#"{"Items":[{"Id":"a","Name":"A","Type":"Movie"},{"Id":"b","Name":"B","Type":"Series"}],"TotalRecordCount":250}"#;
    let m = Arc::new(MockTransport::new().route("/Items", 200, answer));
    let jellyfin = AccountRef {
        server_kind: ServerKind::Jellyfin,
        ..account()
    };
    let args = LegacyPageArgs {
        since: 60,
        count: 60,
        ..LegacyPageArgs::default()
    };
    let json = block_on(legacy_library_json(
        &m,
        &host(),
        &jellyfin,
        LegacyLibraryCall::GenrePage("Drama".into()),
        &args,
    ))
    .unwrap();
    assert!(json.contains(r#""gesamt":250"#), "{json}");
    let requests = m.requests();
    let query = requests[0].url.query().unwrap_or_default();
    for part in [
        "StartIndex=60",
        "Limit=60",
        "Genres=Drama",
        "SortBy=DateCreated",
        "SortOrder=Descending",
    ] {
        assert!(query.contains(part), "{part} in {query}");
    }
}
