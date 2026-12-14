//! Class guard (u9a-3): a player that is paused or idle does no periodic work. Every shell takes its tick
//! pace from the core (`playback_tick::tick_after`, `is_idle`), so one property over the rules covers them all:
//! playing is the only state that may be polled at the display tick, a paused title is polled slowly, and a title
//! paused for the idle timeout is idle and polled slower still.

use std::time::Duration;

use proptest::prelude::*;
use swiftly_rules::playback_tick::{
    self, DISPLAY_TICK, IDLE_TICK, PAUSED_HEARTBEAT, PAUSED_IDLE_AFTER, PAUSED_TICK, Reading,
    Snapshot,
};

fn reading(running: bool) -> Reading {
    Reading {
        duration: 3600.0,
        position: 100.0,
        good_point: 100.0,
        shows_image: true,
        seeks_to_start: false,
        running,
        has_audio_tracks: true,
    }
}

proptest! {
    /// Any history of play/pause readings and tick gaps: the pace depends on the state only.
    #[test]
    fn only_a_playing_title_is_polled_fast(steps in proptest::collection::vec((any::<bool>(), 0.2f64..30.0), 1..200)) {
        let mut snap = Snapshot { first_image_present: true, tracks_set: true, start_reported: true, duration: 3600.0, ..Snapshot::default() };
        let mut now = 1.0e6_f64;
        for (running, gap) in steps {
            now += gap;
            playback_tick::compute(&mut snap, &reading(running), false, false, 60.0, now);
            let pace = playback_tick::tick_after(&snap, now);
            if running {
                prop_assert_eq!(pace, DISPLAY_TICK);
                prop_assert!(!playback_tick::is_idle(&snap, now));
            } else {
                prop_assert!(pace >= PAUSED_TICK, "paused title polled every {:?}", pace);
                prop_assert!(pace >= Duration::from_secs(1));
                let since = snap.paused_since.expect("paused has a start");
                prop_assert_eq!(playback_tick::is_idle(&snap, now), now - since >= PAUSED_IDLE_AFTER);
                if playback_tick::is_idle(&snap, now) {
                    prop_assert_eq!(pace, IDLE_TICK);
                }
            }
        }
    }
}

// Otherwise a title would report while it is still "just paused", every few minutes, for nothing.
const _: () = assert!(PAUSED_HEARTBEAT > PAUSED_IDLE_AFTER);
