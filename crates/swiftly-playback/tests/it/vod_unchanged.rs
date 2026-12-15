//! Baseline for "VOD unchanged": pins today's behaviour of the playback-crate places that Live TV will guard
//! (CORE-PLAN 5.3, places 1, 2, 8, 11, 12). A normal movie or episode must keep behaving exactly like this
//! once a live branch exists. Test names start with the place number.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_model::MediaStream;
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::player_state::{Command, EngineRequest, Intent, PlayerState};
use swiftly_playback::prebuffer;
use swiftly_playback::resume_point;
use swiftly_playback::stream_watch::{END_MARGIN, MAX_TEARDOWNS, RebuildReason, StreamCheck};
use swiftly_rules::buffer_level::BufferLevel;

fn state(runtime: f64) -> PlayerState {
    PlayerState::new(
        EngineRequest {
            item_id: "movie".into(),
            streams: vec![MediaStream {
                index: Some(1),
                type_: Some("Audio".into()),
                language: Some("eng".into()),
                codec: Some("ac3".into()),
                ..MediaStream::default()
            }],
            runtime,
            subtitle_files: Vec::new(),
            url: "https://tv.example.test/v".into(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        Some(1),
        -1,
    )
}

fn playing(runtime: f64) -> PlayerState {
    let mut s = state(runtime);
    s.intent(Intent::Start(0.0));
    s.apply(EngineEvent::Duration(runtime));
    s.apply(EngineEvent::State(EngineState::Playing));
    s.apply(EngineEvent::FirstFrame);
    s
}

fn clock(s: &mut PlayerState, p: f64) {
    s.apply(EngineEvent::Clock {
        position: p,
        source_time: p,
    });
}

fn error() -> EngineEvent {
    EngineEvent::State(EngineState::Error {
        message: "died".into(),
        kind: None,
    })
}

// ------------------------------------------------------------------ place 1

#[test]
fn p01_duration_is_the_runtime_until_the_engine_knows_it() {
    let mut s = state(3600.0);
    s.intent(Intent::Start(0.0));
    assert_eq!(s.duration_seconds(), 3600.0, "runtime stands in");
    s.apply(EngineEvent::Duration(0.0));
    assert_eq!(s.duration_seconds(), 3600.0, "a zero length is no length");
    s.apply(EngineEvent::Duration(f64::NAN));
    assert_eq!(s.duration_seconds(), 3600.0, "NaN is no length");
    s.apply(EngineEvent::Duration(3590.5));
    assert_eq!(s.duration_seconds(), 3590.5, "the engine's length wins");
}

#[test]
fn p01_a_short_engine_length_does_not_replace_a_known_runtime() {
    let mut s = state(2002.98);
    s.set_growing_duration(true);
    s.intent(Intent::Start(0.0));
    s.apply(EngineEvent::Duration(15.0));
    assert_eq!(
        s.duration_seconds(),
        2002.98,
        "a growing transcode length is no length"
    );
    s.apply(EngineEvent::Duration(1999.0));
    assert_eq!(
        s.duration_seconds(),
        1999.0,
        "a plausible engine length wins"
    );
}

#[test]
fn p01_a_direct_files_short_length_is_real() {
    let mut s = state(3600.0);
    s.intent(Intent::Start(0.0));
    s.apply(EngineEvent::Duration(150.0));
    assert_eq!(
        s.duration_seconds(),
        150.0,
        "no conversion, no growing length"
    );
}

#[test]
fn p01_without_runtime_and_without_engine_length_the_duration_is_zero() {
    let s = state(0.0);
    assert_eq!(s.duration_seconds(), 0.0);
}

// ------------------------------------------------------------------ place 2

#[test]
fn p02_position_is_the_clock_while_playing_and_jumps_to_the_duration_after_the_end() {
    let mut s = playing(1800.0);
    clock(&mut s, 1700.0);
    assert_eq!(s.position(), 1700.0);
    clock(&mut s, 1799.0);
    s.apply(EngineEvent::State(EngineState::Ended));
    assert_eq!(s.position(), 1800.0, "ended: the position sits on the end");
    assert!(!s.is_playing());
}

#[test]
fn p02_ended_marks_the_title_over_and_logs_it() {
    let mut s = playing(1800.0);
    let cmds = s.apply(EngineEvent::State(EngineState::Ended));
    assert!(cmds.contains(&Command::Running(false)), "{cmds:?}");
    assert!(
        cmds.contains(&Command::Log("[Aether] Ende".to_owned())),
        "{cmds:?}"
    );
    assert!(!cmds.iter().any(|c| matches!(c, Command::Failed(_))));
}

#[test]
fn p02_a_clock_after_the_end_does_not_move_the_position() {
    let mut s = playing(1800.0);
    s.apply(EngineEvent::State(EngineState::Ended));
    clock(&mut s, 5.0);
    assert_eq!(s.position(), 1800.0);
}

#[test]
fn p02_a_stream_that_dies_in_the_last_seconds_is_the_end_not_a_failure() {
    let mut s = playing(1800.0);
    clock(&mut s, 1800.0 - 2.0);
    let cmds = s.apply(error());
    assert!(
        !cmds.iter().any(|c| matches!(c, Command::Failed(_))),
        "{cmds:?}"
    );
    assert_eq!(s.position(), 1800.0, "treated as ended");
}

#[test]
fn p02_a_stream_that_dies_mid_title_is_a_failure_once() {
    let mut s = playing(1800.0);
    clock(&mut s, 900.0);
    let cmds = s.apply(error());
    assert!(
        cmds.contains(&Command::Failed("died".to_owned())),
        "{cmds:?}"
    );
    let again = s.apply(error());
    assert!(
        !again.iter().any(|c| matches!(c, Command::Failed(_))),
        "reported once: {again:?}"
    );
    assert_eq!(s.position(), 900.0, "the clock stays");
}

#[test]
fn p02_a_stream_that_dies_just_outside_the_end_window_is_a_failure() {
    let mut s = playing(1800.0);
    clock(&mut s, 1800.0 - 3.5);
    let cmds = s.apply(error());
    assert!(
        cmds.iter().any(|c| matches!(c, Command::Failed(_))),
        "{cmds:?}"
    );
}

#[test]
fn p02_replay_after_the_end_loads_again_from_the_start() {
    let mut s = playing(1800.0);
    s.apply(EngineEvent::State(EngineState::Ended));
    let cmds = s.intent(Intent::Resume);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Load(l) if l.start.is_none_or(|t| t == 0.0))),
        "{cmds:?}"
    );
    assert!(!cmds.contains(&Command::Play));
}

// ------------------------------------------------------------------ place 8

fn shown_check() -> StreamCheck {
    StreamCheck::new()
}

#[test]
fn p08_torn_down_mid_title_rebuilds_at_the_same_position() {
    let mut c = shown_check();
    let r = c.torn_down(500.0, 3600.0, true).expect("rebuild");
    assert_eq!(r.position, 500.0);
    assert!(!r.paused);
    assert_eq!(r.reason, RebuildReason::TornDown(1));
}

#[test]
fn p08_torn_down_is_not_rebuilt_near_the_end_before_a_picture_or_at_the_start() {
    let mut c = shown_check();
    assert!(
        c.torn_down(3600.0 - END_MARGIN, 3600.0, true).is_none(),
        "within the end margin"
    );
    assert!(
        c.torn_down(500.0, 3600.0, false).is_none(),
        "no picture yet"
    );
    assert!(c.torn_down(1.0, 3600.0, true).is_none(), "first second");
    assert!(c.torn_down(500.0, 0.0, true).is_none(), "unknown length");
    assert!(
        c.torn_down(500.0, 3600.0, true).is_some(),
        "still counts from 0"
    );
}

#[test]
fn p08_torn_down_rebuilds_at_most_max_teardowns_times_per_title() {
    let mut c = shown_check();
    for n in 1..=MAX_TEARDOWNS {
        let r = c.torn_down(500.0, 3600.0, true).expect("rebuild");
        assert_eq!(r.reason, RebuildReason::TornDown(n));
    }
    assert!(c.torn_down(500.0, 3600.0, true).is_none());
}

// ----------------------------------------------------------------- place 11

#[test]
fn p11_resume_point_rules() {
    assert_eq!(resume_point::since(None, Some(3600.0)), None);
    assert_eq!(resume_point::since(Some(60.0), Some(3600.0)), None);
    assert_eq!(resume_point::since(Some(61.0), Some(3600.0)), Some(61.0));
    assert_eq!(resume_point::since(Some(3540.0), Some(3600.0)), None);
    assert_eq!(
        resume_point::since(Some(3539.0), Some(3600.0)),
        Some(3539.0)
    );
    assert_eq!(resume_point::since(Some(4000.0), Some(3600.0)), None);
    assert_eq!(resume_point::since(Some(3707.0), None), Some(3707.0));
    assert_eq!(resume_point::since(Some(3707.0), Some(0.0)), Some(3707.0));
}

// ----------------------------------------------------------------- place 12

#[test]
fn p12_prebuffer_starts_in_the_last_three_minutes_on_a_free_network_only() {
    let d = 3600.0;
    assert!(!prebuffer::now(100.0, d, None, true));
    assert!(prebuffer::now(d - prebuffer::SECONDS_LEFT, d, None, true));
    assert!(!prebuffer::now(d - prebuffer::SECONDS_LEFT, d, None, false));
    assert!(
        !prebuffer::now(0.0, d, None, true),
        "not before the first second"
    );
    assert!(
        !prebuffer::now(100.0, 200.0, None, true),
        "a clip is not prepared"
    );
    assert!(
        prebuffer::now(3500.0, d, Some(3400.0), true),
        "from the credits on"
    );
    assert!(!prebuffer::now(3300.0, d, Some(3400.0), true));
}

// ------------------------------------------------- extra: finite clock and subtitle cues

#[test]
fn x_a_clock_that_is_not_finite_never_moves_the_position() {
    let mut s = playing(1800.0);
    clock(&mut s, 100.0);
    s.apply(EngineEvent::Clock {
        position: f64::NAN,
        source_time: f64::NAN,
    });
    s.apply(EngineEvent::Clock {
        position: f64::INFINITY,
        source_time: f64::INFINITY,
    });
    assert_eq!(s.position(), 100.0);
}

#[test]
fn x_subtitle_cues_chain_over_short_gaps_and_leave_non_finite_spans_alone() {
    use swiftly_playback::subtitle_cues::{SubtitleCue, SubtitleCues, chain_ends};
    // 2 s cue, 0.1 s gap (chains), then a 5 s gap (fades).
    let ends = chain_ends(&[(0.0, 2.0), (2.1, 4.0), (9.0, 10.0)]);
    assert_eq!(ends, vec![2.1, 4.0, 10.0]);
    let odd = chain_ends(&[(f64::NAN, 2.0), (0.0, f64::INFINITY), (3.0, 3.0)]);
    assert!(
        odd[0] == 2.0 && odd[1].is_infinite() && odd[2] == 3.0,
        "{odd:?}"
    );
    let cues = SubtitleCues::new(vec![
        SubtitleCue::new(2.1, 4.0, "b"),
        SubtitleCue::new(0.0, 2.0, "a"),
    ]);
    assert_eq!(
        cues.text_at(2.05).as_deref(),
        Some("a"),
        "held through the short gap"
    );
    assert_eq!(cues.text_at(3.0).as_deref(), Some("b"));
    assert_eq!(cues.text_at(4.5), None);
}
