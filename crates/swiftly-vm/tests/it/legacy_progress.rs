//! The thin line inside the Play button needs `fortschritt` in the title answer. A server that sends the resume
//! position and the runtime but no `PlayedPercentage` (the media fixture, simple proxies) must still get it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use swiftly_vm::LegacyDetail;

fn title_answer(user_data: serde_json::Value) -> serde_json::Value {
    let item = serde_json::json!({
        "Id": "m1", "Name": "Resume film", "Type": "Movie", "RunTimeTicks": 1_500_000_000_i64,
        "UserData": user_data,
    })
    .to_string();
    let net = Script::new(move |_| Some(item.clone()));
    let detail = LegacyDetail::new(&Arc::clone(&net), &host(), &account("TOKEN-A")).unwrap();
    let answer = futures_executor::block_on(detail.title("m1")).unwrap();
    serde_json::from_str(&answer).unwrap()
}

#[test]
fn a_started_title_without_a_server_percentage_still_has_its_progress() {
    let t = title_answer(
        serde_json::json!({"PlaybackPositionTicks": 800_000_000_i64, "Played": false}),
    );
    let p = t["fortschritt"]
        .as_f64()
        .expect("progress of the resume point");
    assert!((p - 800.0 / 1500.0).abs() < 1e-9, "{p}");
}

#[test]
fn the_servers_own_percentage_wins_and_an_unstarted_title_has_none() {
    let t = title_answer(
        serde_json::json!({"PlaybackPositionTicks": 800_000_000_i64, "PlayedPercentage": 25.0}),
    );
    assert!((t["fortschritt"].as_f64().unwrap() - 0.25).abs() < 1e-9);
    let t = title_answer(serde_json::json!({"PlaybackPositionTicks": 0, "Played": false}));
    assert!(
        t.get("fortschritt").is_none_or(serde_json::Value::is_null),
        "{t}"
    );
}

#[test]
fn the_viewers_carry_the_episode_counts_and_the_finished_text() {
    let net = Script::new(|r| {
        r.url.path().ends_with("/Watchers").then(|| {
            serde_json::json!([
                {"UserId": "a", "UserName": "anna", "PlayCount": 3, "WatchedCount": 3, "TotalCount": 10},
                {"UserId": "b", "UserName": "ben", "PlayCount": 10, "WatchedCount": 10, "TotalCount": 10},
                {"UserId": "c", "UserName": "cem", "ProgressPercent": 54.6},
                {"UserId": "d", "UserName": "dora", "PlayCount": 1},
            ])
            .to_string()
        })
    });
    let detail = LegacyDetail::new(&net, &host(), &account("TOKEN-A")).unwrap();
    let raw = futures_executor::block_on(detail.watchers("ser"));
    let list: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(list[0]["watchedCount"], 3);
    assert_eq!(list[0]["totalCount"], 10);
    assert_eq!(list[0]["progressText"], "3 von 10 Folgen");
    // Everything seen, or a film seen once: nothing more to say.
    assert!(list[1].get("progressText").is_none());
    assert_eq!(list[2]["progressText"], "55 %");
    assert!(list[2].get("watchedCount").is_none());
    assert!(list[3].get("progressText").is_none());
}
