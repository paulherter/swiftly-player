//! Baseline for "VOD unchanged" in the mpv engine (CORE-PLAN 5.3, places 22 and 23). The EOF gate is pure and
//! tested directly. The mpv option tables live inside `MpvEngine::load` / `open` (no accessor, libmpv is loaded at
//! run time), so those two places are pinned by reading the source lines that set them; a change to the VOD
//! profile fails here and has to be made on purpose.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_player_surface::translate::{EofGate, EofInput};

const MPV_SOURCE: &str = include_str!("../../src/mpv.rs");

// ----------------------------------------------------------------- place 22

#[test]
fn p22_keep_open_yes_stays_the_vod_end_of_file_mode() {
    assert!(
        MPV_SOURCE.contains("(\"keep-open\", \"yes\"),"),
        "VOD profile sets keep-open=yes"
    );
}

#[test]
fn p22_eof_flag_ends_the_file_once_after_it_is_loaded() {
    let (g, ended) = EofGate::Running.step(EofInput::Flag(true), true);
    assert_eq!((g, ended), (EofGate::Ended, true));
    let (g, ended) = g.step(EofInput::Flag(true), true);
    assert_eq!((g, ended), (EofGate::Ended, false), "exactly once");
}

#[test]
fn p22_a_flag_queued_by_the_previous_file_does_not_end_a_file_that_is_not_loaded() {
    assert_eq!(
        EofGate::Running.step(EofInput::Flag(true), false),
        (EofGate::Running, false)
    );
}

#[test]
fn p22_end_file_eof_ends_without_the_flag_and_a_seek_or_new_file_reopens_the_gate() {
    assert_eq!(
        EofGate::Running.step(EofInput::EndFile, false),
        (EofGate::Ended, true)
    );
    assert_eq!(
        EofGate::Ended.step(EofInput::Reset, true),
        (EofGate::Running, false)
    );
    assert_eq!(
        EofGate::Ended.step(EofInput::Flag(false), true),
        (EofGate::Running, false)
    );
    assert_eq!(
        EofGate::Running.step(EofInput::Reset, true),
        (EofGate::Running, false)
    );
}

// ----------------------------------------------------------------- place 23

#[test]
fn p23_the_vod_cache_table_follows_the_buffer_level() {
    for line in [
        "BufferLevel::Normal => (\"30\", \"150MiB\"),",
        "BufferLevel::Bad => (\"90\", \"300MiB\"),",
        "BufferLevel::VeryBad => (\"240\", \"600MiB\"),",
        "self.set_prop(\"cache-secs\", secs);",
        "self.set_prop(\"demuxer-max-bytes\", bytes);",
    ] {
        assert!(MPV_SOURCE.contains(line), "missing: {line}");
    }
}

// ------------------------------------------------------- extra: mpv Duration event

#[test]
fn x_mpv_reports_every_duration_property_change_as_a_duration_event() {
    assert!(
        MPV_SOURCE.contains("EngineEvent::Duration(d)"),
        "the engine forwards `duration` as EngineEvent::Duration"
    );
    assert!(MPV_SOURCE.contains("\"duration\" => {"));
}
