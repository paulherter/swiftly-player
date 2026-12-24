//! Switching the sound track on the legacy path (Android phone and TV): a file the server converts carries one sound track
//! only, so any other row of the menu has to reload the title with that track.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use futures_executor::block_on;
use swiftly_vm::{LegacyPlayback, PendingReport, PendingSink, ReportDesk, account_client};

struct Sink;

impl PendingSink for Sink {
    fn record(&self, _: PendingReport) {}
}

/// The film: two English AAC tracks (the film and a commentary) and a German one.
fn server(converts: bool) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path().to_owned();
        let streams = serde_json::json!([
            {"Index":0,"Type":"Video","Codec":"hevc","Width":3840,"Height":2160},
            {"Index":1,"Type":"Audio","Codec":"aac","Language":"eng","Channels":6,"IsDefault":true},
            {"Index":2,"Type":"Audio","Codec":"aac","Language":"eng","Title":"Commentary","Channels":2},
            {"Index":3,"Type":"Audio","Codec":"dts","Language":"ger","Channels":6}]);
        if p.ends_with("/Items/f1") {
            return Some(
                serde_json::json!({"Id":"f1","Name":"Film","Type":"Movie","RunTimeTicks":72_000_000_000_i64,
                    "MediaSources":[{"Id":"s0","Container":"mkv","MediaStreams":streams}]})
                .to_string(),
            );
        }
        if p.ends_with("/Items/f1/PlaybackInfo") {
            let body: serde_json::Value =
                serde_json::from_slice(r.body.as_ref().unwrap()).unwrap_or_default();
            let asked = body["AudioStreamIndex"].as_i64().unwrap_or(1);
            let mut source = serde_json::json!({"Id":"s0","Container":"mkv","SupportsDirectPlay":!converts,
                "SupportsDirectStream":!converts,"SupportsTranscoding":true,"DefaultAudioStreamIndex":1,"MediaStreams":streams});
            if converts {
                source["TranscodingUrl"] =
                    format!("/videos/f1/master.m3u8?MediaSourceId=s0&AudioStreamIndex={asked}")
                        .into();
                source["TranscodingSubProtocol"] = "hls".into();
            }
            return Some(
                serde_json::json!({"MediaSources":[source],"PlaySessionId":"ps1"}).to_string(),
            );
        }
        Some("{}".into())
    })
}

fn opened(converts: bool) -> LegacyPlayback<Script> {
    let (net, host) = (server(converts), host());
    let acct = account("T1");
    let client = Arc::new(account_client(&net, &host, &acct).unwrap());
    let desk = ReportDesk::jellyfin(
        client,
        &acct.user_id,
        Arc::clone(&host.spawner),
        Arc::clone(&host.clock),
        Arc::new(Sink),
    );
    let core = LegacyPlayback::new(&net, &host, &acct, Arc::new(desk)).unwrap();
    block_on(core.open("f1", "")).unwrap();
    core
}

/// What the player reports for the converted stream: one AAC track in English, whichever of the two it was made from.
const CONVERTED: &str = r#"[{"id":0,"name":"English","sprache":"en","kanaele":2}]"#;

fn select(core: &LegacyPlayback<Script>) {
    core.tracks_select(CONVERTED, "[]", 0, "", "", false, "{}", "{}", "en");
}

fn playing(core: &LegacyPlayback<Script>) -> i64 {
    let rows: serde_json::Value = serde_json::from_str(&core.audio_server_list()).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["current"] == true)
        .and_then(|r| r["index"].as_i64())
        .expect("one row is marked as playing")
}

/// Every row that does not play reloads (-1); after the switch to the commentary the film's own track reloads again.
#[test]
fn a_converted_title_reloads_for_every_other_track_and_back() {
    let core = opened(true);
    select(&core);
    assert_eq!(playing(&core), 1);
    assert_eq!(core.audio_player_track(CONVERTED, 1), 0, "it plays already");
    assert_eq!(core.audio_player_track(CONVERTED, 2), -1);
    assert_eq!(core.audio_player_track(CONVERTED, 3), -1);

    core.audio_reload_order(2, "{}");
    let answer = block_on(core.quality_switch(60.0));
    assert!(answer.contains("AudioStreamIndex=2"), "{answer}");
    select(&core);
    assert_eq!(playing(&core), 2);
    assert_eq!(core.audio_player_track(CONVERTED, 2), 0);
    assert_eq!(
        core.audio_player_track(CONVERTED, 1),
        -1,
        "the converted stream holds the commentary only"
    );
}

/// The file itself carries all its tracks: the player switches without a reload.
#[test]
fn the_file_itself_switches_in_the_player() {
    let core = opened(false);
    let all = r#"[{"id":0,"name":"English","sprache":"en"},{"id":1,"name":"Commentary","sprache":"en"},{"id":2,"name":"Deutsch","sprache":"de"}]"#;
    core.tracks_select(all, "[]", 0, "", "", false, "{}", "{}", "en");
    assert_eq!(core.audio_player_track(all, 1), 0);
    assert_eq!(core.audio_player_track(all, 2), 1);
    assert_eq!(core.audio_player_track(all, 3), 2);
}
