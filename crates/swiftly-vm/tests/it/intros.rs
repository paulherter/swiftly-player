//! The intros before a title: which ones are played and that a failing server only means "none".
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use futures_executor::block_on;
use swiftly_playback::device_profile::Flavour;
use swiftly_vm::intro_plans;

/// `kind`: the type of `f1`. The server names two intros; `convert` can only be transcoded.
fn server(kind: &'static str) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path().to_owned();
        if p.ends_with("/Items/f1/Intros") {
            return Some(
                r#"{"Items":[{"Id":"second","Name":"B"},{"Id":"convert","Name":"C"},{"Id":"first","Name":"A"}]}"#
                    .into(),
            );
        }
        if p.ends_with("/PlaybackInfo") {
            let direct = !p.contains("/convert/");
            return Some(
                serde_json::json!({"PlaySessionId": "ps", "MediaSources": [{
                    "Id": "s", "Container": "mp4", "SupportsDirectPlay": direct, "SupportsDirectStream": direct,
                    "SupportsTranscoding": true, "TranscodingUrl": if direct { None } else { Some("/videos/x/master.m3u8") },
                    "MediaStreams": [{"Index": 0, "Type": "Video", "Codec": "h264"}]
                }]})
                .to_string(),
            );
        }
        Some(serde_json::json!({"Id": "f1", "Name": "Film", "Type": kind}).to_string())
    })
}

fn ids(script: Arc<Script>) -> Vec<String> {
    block_on(intro_plans(
        script,
        &host(),
        &account("a"),
        "f1",
        Flavour::Aether,
        false,
        120_000_000,
    ))
    .unwrap()
    .into_iter()
    .map(|i| i.item_id)
    .collect()
}

#[test]
fn the_servers_order_without_what_it_would_have_to_transcode() {
    assert_eq!(ids(server("Movie")), ["second", "first"]);
    assert_eq!(ids(server("Episode")), ["second", "first"]);
}

#[test]
fn a_trailer_gets_none() {
    assert!(ids(server("Trailer")).is_empty());
}

#[test]
fn a_server_that_fails_means_none() {
    assert!(ids(Script::new(|_| None)).is_empty());
}
