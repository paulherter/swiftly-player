//! "Jump to live" reaches the engine for a channel and is dropped for a film.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use rig::{rig_of, rig_with, spec};
use swiftly_livetv::{ChannelId, SeekInfo};
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_vm::{LiveInfo, Playback, PlayerIntent, PlayerPrefs};

#[test]
fn live_edge_reaches_the_engine_for_a_channel() {
    let mut s = spec(0.0, false);
    s.playback = Playback::Live(LiveInfo {
        live_stream_id: None,
        channel: ChannelId("ch1".into()),
        handle_gen: 1,
        seek: SeekInfo::Window { seconds: 1800 },
        dvr_seconds: 1800,
    });
    s.request.runtime = 0.0;
    let r = rig_of(s, PlayerPrefs::default());
    r.vm.engine_event(EngineEvent::LoadFinished { attempt: 1 }, 100.5);
    r.vm.engine_event(EngineEvent::State(EngineState::Playing), 100.6);
    r.vm.send(PlayerIntent::LiveEdge, 101.0);
    assert!(r.engine.has("live-edge"), "{:?}", r.engine.calls());
}

#[test]
fn a_film_ignores_jump_to_live() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.vm.send(PlayerIntent::LiveEdge, 101.0);
    assert!(!r.engine.has("live-edge"), "{:?}", r.engine.calls());
}
