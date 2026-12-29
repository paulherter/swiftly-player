//! Closing a title waits for the server to take the stop. A title opened during that wait must stay open when the old
//! stop finally answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::account;
use common::script::{Script, host, wait_for};
use futures_executor::block_on;
use swiftly_downloads::{Art, DownloadItem};
use swiftly_vm::{LegacyPlayback, PendingReport, PendingSink, ReportDesk, account_client};

struct Sink;

impl PendingSink for Sink {
    fn record(&self, _: PendingReport) {}
}

/// A server that holds every stop until `release` is set; `asked` tells that the stop has arrived.
struct SlowStop {
    asked: Arc<AtomicBool>,
    release: Arc<AtomicBool>,
    core: Arc<LegacyPlayback<Script>>,
}

fn slow_stop() -> SlowStop {
    let asked = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let net = {
        let asked = Arc::clone(&asked);
        let release = Arc::clone(&release);
        Script::new(move |r| {
            if r.url.path().ends_with("/Sessions/Playing/Stopped") {
                asked.store(true, Ordering::SeqCst);
                let end = Instant::now() + Duration::from_secs(20);
                while !release.load(Ordering::SeqCst) && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            Some("{}".into())
        })
    };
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
    let core = Arc::new(LegacyPlayback::new(&net, &host, &acct, Arc::new(desk)).unwrap());
    SlowStop {
        asked,
        release,
        core,
    }
}

/// A stored file: it opens without asking the server and has no play session, so only the opening tells two of them apart.
fn open_stored(core: &LegacyPlayback<Script>, id: &str) {
    let mut item = DownloadItem::new(id, "u1", Art::Film, "Film", 500_000_000, 10.0);
    item.container = Some("mkv".into());
    item.runtime_ticks = Some(60_000_000_000);
    core.open_slab(&serde_json::to_string(&item).unwrap(), "/data/film.mkv", "")
        .unwrap();
}

/// The info rows exist only while a title is open.
fn is_open(core: &LegacyPlayback<Script>) -> bool {
    core.tech_fixed(false) != "[]"
}

fn close_and_open_meanwhile(next: &str) {
    let rig = slow_stop();
    open_stored(&rig.core, "m1");
    let closing = {
        let core = Arc::clone(&rig.core);
        std::thread::spawn(move || block_on(core.playback_end(100.0)))
    };
    wait_for("the stop of the first title", || {
        rig.asked.load(Ordering::SeqCst)
    });
    open_stored(&rig.core, next);
    rig.release.store(true, Ordering::SeqCst);
    closing.join().unwrap();
    assert!(is_open(&rig.core), "the late stop closed the new title");

    // The new title closes as usual.
    block_on(rig.core.playback_end(5.0));
    assert!(!is_open(&rig.core), "the new title stayed open");
}

#[test]
fn a_slow_stop_leaves_the_title_opened_meanwhile_alone() {
    close_and_open_meanwhile("m2");
}

#[test]
fn a_slow_stop_leaves_the_same_title_opened_again_alone() {
    close_and_open_meanwhile("m1");
}
