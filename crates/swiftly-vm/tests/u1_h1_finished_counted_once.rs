//! u1-h1: one finished title counts once for the rating prompt, even if the player is closed while the next
//! episode is being fetched.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::rig_with;
use std::sync::{Arc, Mutex};
use swiftly_vm::{AfterPlay, PlayerEffect, PlayerIntent, PlayerPrefs};

#[derive(Default)]
struct Kv(Mutex<std::collections::HashMap<String, String>>);
impl swiftly_library::KeyValue for Kv {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        self.0.lock().unwrap().insert(key.into(), value.into());
    }
}

#[test]
fn closing_during_the_switch_counts_the_finished_title_once() {
    let kv = Arc::new(Kv::default());
    swiftly_library::KeyValue::set(&*kv, "bewertungFertig", "1"); // one title finished before
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_after_play(Some(Arc::new(AfterPlay::new(kv.clone(), "1.0.3", true))));
    r.picture(101.0, 3500.0, 3600.0);
    r.run(101.0, 103.0, 3500.0);
    r.vm.send(PlayerIntent::NextEpisode, 103.0); // the switch begins: this title is finished
    assert_eq!(
        swiftly_library::KeyValue::get(&*kv, "bewertungFertig").as_deref(),
        Some("2"),
        "the premise: the switch counted the title once"
    );
    r.vm.send(PlayerIntent::Close, 103.5); // back while the plan is fetched
    assert_eq!(
        swiftly_library::KeyValue::get(&*kv, "bewertungFertig").as_deref(),
        Some("2"),
        "the same title must not be counted a second time"
    );
    assert!(
        !r.vm
            .take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::Nudge(_))),
        "no rating prompt after only two finished titles"
    );
}
