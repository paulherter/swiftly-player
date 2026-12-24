//! SP-109, the quality choice on the legacy path (Android phone and TV): "it would only work on 4 Mbit/s, on the others it says
//! playing in original quality". What is asked of the server for every level the menu offers, and what its answer plays.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use futures_executor::block_on;
use swiftly_rules::playback_selection::BITRATE_LEVELS;
use swiftly_vm::{LegacyPlayback, PendingReport, PendingSink, ReportDesk, account_client};

struct Sink;

impl PendingSink for Sink {
    fn record(&self, _: PendingReport) {}
}

/// The film's own bitrate: above the 4 Mbit/s level, below all others.
const FILM: i64 = 7_000_000;

/// A server that converts only when the film does not fit the limit it is asked with.
fn server() -> Arc<Script> {
    Script::new(|r| {
        let p = r.url.path().to_owned();
        let streams = serde_json::json!([
            {"Index":0,"Type":"Video","Codec":"h264","Width":1920,"Height":1080},
            {"Index":1,"Type":"Audio","Codec":"aac","Language":"eng","Channels":2,"IsDefault":true}]);
        if p.ends_with("/Items/f1") {
            return Some(
                serde_json::json!({"Id":"f1","Name":"Film","Type":"Movie","RunTimeTicks":72_000_000_000_i64,
                    "MediaSources":[{"Id":"s0","Container":"mkv","Bitrate":FILM,"MediaStreams":streams}]})
                .to_string(),
            );
        }
        if p.ends_with("/Items/f1/PlaybackInfo") {
            let body: serde_json::Value =
                serde_json::from_slice(r.body.as_ref().unwrap()).unwrap_or_default();
            let converts = body["MaxStreamingBitrate"].as_i64().unwrap() < FILM;
            let mut source = serde_json::json!({"Id":"s0","Container":"mkv","Bitrate":FILM,"SupportsDirectPlay":!converts,
                "SupportsDirectStream":!converts,"SupportsTranscoding":true,"DefaultAudioStreamIndex":1,"MediaStreams":streams});
            if converts {
                source["TranscodingUrl"] = "/videos/f1/master.m3u8?MediaSourceId=s0".into();
                source["TranscodingSubProtocol"] = "hls".into();
            }
            return Some(
                serde_json::json!({"MediaSources":[source],"PlaySessionId":"ps1"}).to_string(),
            );
        }
        Some("{}".into())
    })
}

/// The body of the last `PlaybackInfo` request.
fn asked(net: &Script) -> serde_json::Value {
    let seen = net.seen.lock().unwrap();
    let last = seen
        .iter()
        .rfind(|r| r.url.path().ends_with("/PlaybackInfo"))
        .expect("a plan was asked for");
    serde_json::from_slice(last.body.as_ref().unwrap()).unwrap()
}

#[test]
fn every_offered_level_reaches_the_server_and_only_a_film_above_it_is_converted() {
    let (net, host) = (server(), host());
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
    for megabit in BITRATE_LEVELS.iter().copied().filter(|&n| n > 0) {
        core.playback_selection(false, megabit);
        let answer = block_on(core.quality_switch(60.0));
        let body = asked(&net);
        let limit = megabit * 1_000_000;
        assert_eq!(body["MaxStreamingBitrate"], limit, "{megabit}");
        let profile = &body["DeviceProfile"];
        assert_eq!(profile["MaxStreamingBitrate"], limit, "{megabit}");
        // No picture size is asked for: which one fits the limit is the server's choice.
        let sent = body.to_string();
        assert!(!sent.contains("MaxWidth") && !sent.contains("MaxHeight"));
        assert_eq!(
            answer.contains("master.m3u8"),
            limit < FILM,
            "{megabit}: {answer}"
        );
    }
}
