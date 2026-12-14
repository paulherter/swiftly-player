//! Live guards of the player view model (CORE-PLAN 5.3, places 3-9): a live channel never behaves like a film.
//! The film side of every place is pinned in `vod_unchanged.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use rig::{Rig, rig_of, spec};
use swiftly_livetv::{ChannelId, LiveLostCause, SeekInfo};
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::live_state::LivePlayback;
use swiftly_vm::{LiveInfo, Playback, PlayerEffect, PlayerIntent, PlayerPrefs};

fn live_rig(next: bool) -> Rig {
    let mut s = spec(0.0, next);
    s.playback = Playback::Live(LiveInfo {
        live_stream_id: None,
        channel: ChannelId("ch1".into()),
        handle_gen: 1,
        seek: SeekInfo::Window { seconds: 1800 },
        dvr_seconds: 1800,
    });
    s.request.runtime = 0.0;
    rig_of(s, PlayerPrefs::default())
}

fn playing(r: &Rig, start: f64, end: f64, position: f64, now: f64) {
    let e = |ev| r.vm.engine_event(ev, now);
    e(EngineEvent::LoadFinished { attempt: 1 });
    e(EngineEvent::State(EngineState::Playing));
    e(EngineEvent::FirstFrame);
    e(EngineEvent::Live {
        start,
        end,
        position,
        behind: end - position,
    });
}

fn effects(r: &Rig) -> Vec<PlayerEffect> {
    r.vm.take_effects()
}

#[test]
fn live_never_reports_duration() {
    let r = live_rig(false);
    r.vm.engine_event(EngineEvent::Duration(3600.0), 100.5);
    playing(&r, 0.0, 120.0, 100.0, 101.0);
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    let t = r.vm.transport();
    assert_eq!(t.duration, 0.0);
    let live = t.live.expect("live snapshot");
    assert_eq!(live.behind, 20.0);
    assert_eq!(live.window_secs, 120.0);
    assert_eq!(live.state, LivePlayback::Behind { secs: 20.0 });
}

#[test]
fn live_ended_is_lost_not_finished() {
    let r = live_rig(true);
    playing(&r, 0.0, 120.0, 119.0, 101.0);
    r.vm.engine_event(EngineEvent::State(EngineState::Ended), 102.0);
    r.vm.display_tick(102.25);
    r.vm.tick(102.5);
    let fx = effects(&r);
    assert!(
        fx.contains(&PlayerEffect::LiveLost(LiveLostCause::Ended)),
        "{fx:?}"
    );
    assert!(
        !fx.iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { .. } | PlayerEffect::Close)),
        "a channel never advances or closes at its end: {fx:?}"
    );
    assert_ne!(r.vm.transport().phase, swiftly_vm::Phase::Ended);
}

#[test]
fn live_never_counts_as_watched_and_never_offers_a_next_card() {
    let r = live_rig(true);
    playing(&r, 0.0, 120.0, 118.0, 101.0);
    r.vm.send(PlayerIntent::SeekTo(119.0), 102.0);
    let mut t = 102.0;
    while t < 140.0 {
        t += 0.5;
        r.vm.display_tick(t - 0.25);
        r.vm.tick(t);
    }
    let fx = effects(&r);
    assert!(
        !fx.iter().any(|e| matches!(
            e,
            PlayerEffect::Nudge(_)
                | PlayerEffect::PrepareNext(_)
                | PlayerEffect::StartEpisode { .. }
        )),
        "{fx:?}"
    );
    assert_eq!(r.vm.offer().view, swiftly_vm::OfferView::Hidden);
}

#[test]
fn live_scrub_clamps_to_window() {
    let r = live_rig(false);
    playing(&r, 10.0, 130.0, 125.0, 101.0);
    r.vm.send(PlayerIntent::Forward, 102.0);
    assert!(
        r.engine.has("seek 130"),
        "forward stops at the live edge: {:?}",
        r.engine.calls()
    );
    r.vm.send(PlayerIntent::SeekTo(5.0), 103.0);
    r.vm.send(PlayerIntent::Back, 104.0);
    let calls = r.engine.calls();
    assert!(
        calls.iter().filter(|c| c.starts_with("seek ")).all(|c| {
            let v: f64 = c[5..].parse().unwrap();
            (10.0..=130.0).contains(&v) || c == "seek 5"
        }),
        "{calls:?}"
    );
}

#[test]
fn live_teardown_retunes() {
    let r = live_rig(false);
    playing(&r, 0.0, 120.0, 60.0, 101.0);
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    let _ = effects(&r);
    r.vm.send(PlayerIntent::StreamTornDown, 105.0);
    let fx = effects(&r);
    assert!(
        fx.contains(&PlayerEffect::LiveLost(LiveLostCause::Network)),
        "{fx:?}"
    );
    assert!(
        !fx.iter()
            .any(|e| matches!(e, PlayerEffect::StreamRebuilt { .. })),
        "no VOD rebuild for a channel: {fx:?}"
    );
}

#[test]
fn live_sleep_at_end_of_episode_is_ignored() {
    let r = live_rig(false);
    playing(&r, 0.0, 120.0, 60.0, 101.0);
    r.vm.send(PlayerIntent::SleepEndOfEpisode, 102.0);
    let mut t = 102.0;
    while t < 400.0 {
        t += 0.5;
        r.vm.display_tick(t - 0.25);
        r.vm.tick(t);
    }
    assert!(!r.engine.has("pause"), "{:?}", r.engine.calls());
}

#[test]
fn live_start_never_resumes() {
    let mut s = spec(900.0, false);
    s.playback = Playback::Live(LiveInfo {
        live_stream_id: None,
        channel: ChannelId("ch1".into()),
        handle_gen: 1,
        seek: SeekInfo::None,
        dvr_seconds: 0,
    });
    let r = rig_of(s, PlayerPrefs::default());
    assert!(r.engine.has("load None"), "{:?}", r.engine.calls());
}

#[test]
fn live_teardown_marks_the_channel_lost() {
    let r = live_rig(false);
    playing(&r, 0.0, 120.0, 60.0, 101.0);
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    r.vm.send(PlayerIntent::StreamTornDown, 105.0);
    r.vm.display_tick(105.25);
    r.vm.tick(105.5);
    let live = r.vm.transport().live.expect("live snapshot");
    assert_eq!(
        live.state,
        LivePlayback::Lost,
        "the tear-down is a lost channel like any other"
    );
}

#[test]
fn live_reports_start_and_zero_progress_with_the_stream_id_and_never_a_stop() {
    let mut sp = spec(0.0, false);
    sp.playback = Playback::Live(LiveInfo {
        live_stream_id: Some("ls-1".into()),
        channel: ChannelId("ch1".into()),
        handle_gen: 1,
        seek: SeekInfo::Window { seconds: 1800 },
        dvr_seconds: 1800,
    });
    sp.request.runtime = 0.0;
    let r = rig_of(sp, PlayerPrefs::default());
    r.picture(101.0, 100.0, 0.0);
    r.run(101.0, 141.0, 100.0);
    r.vm.send(PlayerIntent::Close, 141.0);
    let all = r.reports.0.lock().unwrap().clone();
    assert!(!all.is_empty(), "a channel still reports its session");
    assert!(
        all.iter()
            .all(|m| m.live_stream_id.as_deref() == Some("ls-1") && m.seconds == 0.0),
        "{all:?}"
    );
    assert!(
        !all.iter()
            .any(|m| matches!(m.kind, swiftly_vm::ReportKind::Stop)),
        "the live session owns the close: {all:?}"
    );
}

#[test]
fn a_stale_stream_after_a_long_pause_is_a_lost_channel_not_an_error_screen() {
    let r = live_rig(true);
    playing(&r, 0.0, 120.0, 119.0, 101.0);
    r.vm.send(PlayerIntent::TogglePlay, 102.0);
    // Paused for 70 s: the server dropped the stream; the resume reload gets a 404.
    r.vm.send(PlayerIntent::TogglePlay, 172.0);
    let _ = effects(&r);
    r.vm.engine_event(
        EngineEvent::LoadFailed {
            attempt: 1,
            message: "HTTP error 404 Not Found".into(),
            kind: Some("http".into()),
        },
        172.5,
    );
    let fx = effects(&r);
    assert!(
        fx.contains(&PlayerEffect::LiveLost(LiveLostCause::StaleId)),
        "{fx:?}"
    );
    assert_ne!(r.vm.transport().phase, swiftly_vm::Phase::Failed);
}
