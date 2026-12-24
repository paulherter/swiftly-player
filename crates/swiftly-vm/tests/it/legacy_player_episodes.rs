//! The player's episode strip never lists a placeholder for a missing episode: the series page may show it dimmed
//! ("Fehlende Folgen zeigen"), the player would fail to play it. One core call for every platform.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use swiftly_vm::LegacyDetail;

/// A server that answers with a placeholder even when asked without (a proxy, an older server, a cached answer).
const EPISODES: &str = r#"{"Items":[
  {"Id":"e1","Name":"One","Type":"Episode","IndexNumber":1,"LocationType":"FileSystem"},
  {"Id":"e2","Name":"Two","Type":"Episode","IndexNumber":2,"LocationType":"Virtual"},
  {"Id":"e3","Name":"Three","Type":"Episode","IndexNumber":3,"LocationType":"FileSystem"}
],"TotalRecordCount":3}"#;

fn rows(answer: &str) -> Vec<(String, bool)> {
    let v: serde_json::Value = serde_json::from_str(answer).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                r.get("fehlt")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            )
        })
        .collect()
}

#[test]
fn the_player_strip_drops_missing_episodes_the_page_marks_them() {
    let net = Script::new(|r| {
        r.url
            .path()
            .ends_with("/Episodes")
            .then(|| EPISODES.to_owned())
    });
    let detail = LegacyDetail::new(&Arc::clone(&net), &host(), &account("TOKEN-A")).unwrap();

    let page = rows(&futures_executor::block_on(detail.episodes("s1", "se1")).unwrap());
    assert_eq!(
        page,
        [
            ("e1".into(), false),
            ("e2".into(), true),
            ("e3".into(), false)
        ],
        "the page keeps the placeholder, marked"
    );

    let player = rows(&futures_executor::block_on(detail.player_episodes("s1", "se1")).unwrap());
    assert_eq!(
        player,
        [("e1".into(), false), ("e3".into(), false)],
        "the player lists only episodes with a file"
    );
    let asked = net
        .urls()
        .into_iter()
        .rfind(|u| u.contains("/Episodes"))
        .unwrap();
    assert!(asked.contains("isMissing=false"), "{asked}");
}

/// The time under an episode is worded by the catalogue ("41 Min."), as on every other page, never a fixed "min".
#[test]
fn the_time_under_an_episode_is_worded_in_the_apps_language() {
    let net = Script::new(|r| {
        r.url.path().ends_with("/Episodes").then(|| {
            r#"{"Items":[{"Id":"e1","Name":"One","Type":"Episode","IndexNumber":1,"RunTimeTicks":24600000000}],"TotalRecordCount":1}"#
                .to_owned()
        })
    });
    let detail = LegacyDetail::new(&Arc::clone(&net), &host(), &account("TOKEN-A")).unwrap();
    let answer = futures_executor::block_on(detail.episodes("s1", "se1")).unwrap();
    assert!(answer.contains("\"41 Min.\""), "{answer}");
}
