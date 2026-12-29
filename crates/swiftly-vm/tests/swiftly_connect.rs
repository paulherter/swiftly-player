//! Swiftly Connect off ([`swiftly_jellyfin::set_swiftly_connect`]): the report the player sends before every film and channel
//! says so too, or the first film would bring the device back to the others. A test binary of its own: the switch counts for
//! the whole process.
//!
//! Green: `cargo test -p swiftly-vm --test swiftly_connect`. Red, undone afterwards: `"SupportsMediaControl": true` in
//! `crates/swiftly-jellyfin/src/sessions.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use swiftly_jellyfin::{PlayMethod, ReportPlan, TrackIndices, set_swiftly_connect};
use swiftly_net::MockTransport;
use swiftly_vm::{
    ClientReporter, Clock, PendingReport, PendingSink, ReportKind, ReportMessage, Reporter, Shared,
    Spawner,
};

struct Inline;
impl Spawner for Inline {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        futures_executor::block_on(task);
    }
}

struct Fixed;
impl Clock for Fixed {
    fn now(&self) -> f64 {
        42.0
    }
}

struct Kept;
impl PendingSink for Kept {
    fn record(&self, _report: PendingReport) {}
}

fn start(item: &str, channel: Option<&str>) -> ReportMessage {
    ReportMessage {
        kind: ReportKind::Start,
        item_id: item.into(),
        plan: ReportPlan {
            play_session_id: Some(format!("session-{item}")),
            media_source_id: Some("m1".into()),
            method: PlayMethod::DirectPlay,
        },
        seconds: 0.0,
        tracks: TrackIndices {
            audio: None,
            subtitle: None,
        },
        runtime_ms: None,
        live_stream_id: channel.map(Into::into),
    }
}

#[test]
fn the_start_of_a_film_and_of_a_channel_says_what_the_switch_says() {
    let mock = Arc::new(MockTransport::new());
    let client = swiftly_jellyfin::JellyfinClient::new(
        Shared(Arc::clone(&mock)),
        "https://tv.example.test",
        swiftly_jellyfin::ClientConfig::new("dev", "Test", "1.0"),
    )
    .unwrap();
    client.set_session(Some(swiftly_jellyfin::Session {
        access_token: "T".into(),
        user_id: "u".into(),
        user_name: String::new(),
        server_url: "https://tv.example.test".into(),
        kind: swiftly_jellyfin::ServerKind::Jellyfin,
    }));
    let reporter = ClientReporter::new(
        Arc::new(client),
        "acc",
        Arc::new(Inline),
        Arc::new(Fixed),
        Arc::new(Kept),
    );
    // Untouched, then off, then on again.
    reporter.report(start("film-1", None));
    set_swiftly_connect(false);
    reporter.report(start("film-2", None));
    reporter.report(start("channel-1", Some("live-1")));
    set_swiftly_connect(true);
    reporter.report(start("film-3", None));
    reporter.report(start("channel-2", Some("live-2")));

    let told: Vec<bool> = mock
        .requests()
        .iter()
        .filter(|r| r.url.path() == "/Sessions/Capabilities/Full")
        .map(|r| {
            let body: serde_json::Value =
                serde_json::from_slice(r.body.as_ref().expect("a body")).unwrap();
            body["SupportsMediaControl"].as_bool().unwrap()
        })
        .collect();
    assert_eq!(told, [true, false, false, true, true]);
}
