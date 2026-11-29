//! u1-9: the core hands the shells the sleep deadline as a fixed point in time; the shells only subtract their clock.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{rig_with, spec};
use swiftly_vm::{PlayerIntent, PlayerPrefs, sleep_remaining_text};

fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[test]
fn the_deadline_matches_the_set_minutes_and_does_not_move() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.picture(10.0, 100.0, 1800.0);
    assert_eq!(r.vm.controls().sleep_deadline_ms, None, "off: no deadline");
    let (before, after);
    {
        before = wall_ms();
        r.vm.send(PlayerIntent::Sleep(Some(14)), 10.0);
        after = wall_ms();
    }
    let d = r.vm.controls().sleep_deadline_ms.unwrap();
    assert!((before + 14 * 60_000..=after + 14 * 60_000).contains(&d));
    // Time on the run clock (and a pause) does not move a fixed point.
    r.picture(300.0, 400.0, 1800.0);
    assert_eq!(r.vm.controls().sleep_deadline_ms, Some(d));
    // It survives the switch to the next episode like the minutes do.
    let mut next = spec(0.0, false);
    next.item_id = "ep2".into();
    r.vm.load_title(next, 301.0);
    assert_eq!(r.vm.controls().sleep_deadline_ms, Some(d));
    r.vm.send(PlayerIntent::Sleep(None), 302.0);
    assert_eq!(r.vm.controls().sleep_deadline_ms, None);
}

#[test]
fn the_remaining_text_rounds_up_and_ends_with_the_deadline() {
    swiftly_l10n::set_device_locale(Some("de"));
    assert_eq!(
        sleep_remaining_text(14 * 60_000, 0).as_deref(),
        Some("noch 14 Min.")
    );
    assert_eq!(
        sleep_remaining_text(60_001, 0).as_deref(),
        Some("noch 2 Min.")
    );
    assert_eq!(sleep_remaining_text(1, 0).as_deref(), Some("noch 1 Min."));
    assert_eq!(sleep_remaining_text(1000, 1000), None);
}
