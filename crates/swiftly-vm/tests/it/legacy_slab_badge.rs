//! The tech badge of a stored file: a download has no server description, so the badge described nothing but "Direct Play"
//! (a converted 720p file read like the original). The engine reports the file's real tracks and the badge shows those.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use swiftly_downloads::{Art, DownloadItem};
use swiftly_vm::{LegacyPlayback, PendingReport, PendingSink, ReportDesk, account_client};

struct Sink;

impl PendingSink for Sink {
    fn record(&self, _: PendingReport) {}
}

fn core() -> LegacyPlayback<Script> {
    let net = Script::new(|_| Some("{}".into()));
    let host = host();
    let acct = account("T1");
    let client = Arc::new(account_client(&net, &host, &acct).unwrap());
    let desk = ReportDesk::jellyfin(
        client,
        &acct.user_id,
        Arc::clone(&host.spawner),
        Arc::clone(&host.clock),
        Arc::new(Sink),
    );
    LegacyPlayback::new(&net, &host, &acct, Arc::new(desk)).unwrap()
}

fn rows(core: &LegacyPlayback<Script>, measure: bool) -> Vec<(String, String)> {
    let all: Vec<serde_json::Value> = serde_json::from_str(&core.tech_fixed(measure)).unwrap();
    all.iter()
        .map(|r| {
            (
                r["schluessel"].as_str().unwrap_or("").to_owned(),
                r["text"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

fn open_stored(core: &LegacyPlayback<Script>) {
    let mut item = DownloadItem::new("m1", "u1", Art::Film, "Film", 500_000_000, 10.0);
    item.container = Some("mkv".into());
    item.runtime_ticks = Some(60_000_000_000);
    core.open_slab(
        &serde_json::to_string(&item).unwrap(),
        "/data/u1-m1.mkv",
        "",
    )
    .unwrap();
}

#[test]
fn a_stored_file_without_a_report_shows_only_the_delivery() {
    let core = core();
    open_stored(&core);
    let r = rows(&core, true);
    assert_eq!(r.len(), 1, "{r:?}");
    assert_eq!(r[0].1, "Direct Play");
}

#[test]
fn a_stored_file_shows_the_tracks_its_engine_reports() {
    let core = core();
    open_stored(&core);
    core.file_tracks_set("h264", 1280, 720, 23.976, "aac", 2, "eng", 500_000_000);
    let r = rows(&core, true);
    let of = |key: &str| r.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let picture = of("Bild").expect("a picture row");
    assert!(picture.starts_with("H.264"), "{picture}");
    assert!(
        picture.contains("1280") && picture.contains("720"),
        "{picture}"
    );
    assert!(picture.ends_with("23.976 fps"), "{picture}");
    assert!(of("Ton").expect("a sound row").starts_with("AAC"), "{r:?}");
    let file = of("Datei").expect("a file row");
    assert!(
        file.starts_with("MKV") && file.contains("500 MB") && file.contains("kbit/s"),
        "{file}"
    );
    // The frame rate is a measurement line: without the measure mode it stays off, as on a streamed title.
    assert!(!of_text(&rows(&core, false), "Bild").contains("fps"));
}

fn of_text(r: &[(String, String)], key: &str) -> String {
    r.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

#[test]
fn a_report_for_another_title_is_forgotten_when_the_next_one_opens() {
    let core = core();
    open_stored(&core);
    core.file_tracks_set("hevc", 3840, 2160, 60.0, "", 0, "", 0);
    assert!(of_text(&rows(&core, false), "Bild").starts_with("HEVC"));
    open_stored(&core);
    assert_eq!(
        rows(&core, false).len(),
        1,
        "the new title starts without the old file's tracks"
    );
}

#[test]
fn the_measurement_of_a_stored_file_knows_its_frame_rate_and_size() {
    let core = core();
    open_stored(&core);
    assert_eq!(
        core.tech_source(),
        (-1.0, -1.0),
        "nothing is known before the report"
    );
    core.file_tracks_set("h264", 1920, 1080, 60.0, "aac", 2, "eng", 600_000_000);
    // 600 MB over the 6000 s runtime of `open_stored`.
    assert_eq!(core.tech_source(), (60.0, 100_000.0));
}
