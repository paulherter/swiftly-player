//! Class guard for u8: "3 automatic episodes, then still-watching" must come out the same whatever the shell is.
//!
//! Each shell's recorded intent sequence for one episode with nobody there is replayed against the core:
//! - Apple: a fresh player per episode, `setAutoplayRun(run)`, `start`, the carried delays as `Carried*` intents
//!   (`Sources/Shared/CorePlaybackBackend.swift`), the run copied back at the switch.
//! - Android: the player page sends `present()` only on a pointer or key event (`PlayerPage.kt`, `TvPlayer.kt`),
//!   so an unattended episode sends nothing.
//! - Desktop: nothing while the window is in front; `Background { paused }` (`player_screen.rs`) when it loses the
//!   foreground, which is "screen lost" (the chain is held: no automatic episode at all), never "someone is there".
//!
//! A shell that would send a plain `SubtitleDelay`/`AudioDelay`/`Background`-as-input in the unattended sequence
//! breaks the count, and so does a core that counts a carried setting as a person.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
#[path = "u1_rig/mod.rs"]
mod rig;
use rig::{Rig, rig_with};
use swiftly_rules::delay::Delay;
use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};

type Sequence = fn(&Rig);

fn apple(r: &Rig) {
    r.vm.send(
        PlayerIntent::CarriedSubtitleDelay(Delay::from_milliseconds(250)),
        100.5,
    );
    r.vm.send(
        PlayerIntent::CarriedAudioDelay(Delay::from_milliseconds(120)),
        100.5,
    );
}

fn android(_: &Rig) {}

fn desktop(r: &Rig) {
    r.vm.send(PlayerIntent::Background { paused: false }, 100.5);
}

/// Automatic episodes in a row, a fresh player per episode that takes the run number over.
fn automatic_switches(unattended: Sequence) -> u32 {
    let mut run = 0;
    let mut automatic = 0;
    for _ in 0..8 {
        let r = rig_with(0.0, true, PlayerPrefs::default());
        r.vm.set_autoplay_run(run);
        unattended(&r);
        r.picture(101.0, 1775.0, 1800.0);
        r.run(101.0, 161.0, 1775.0);
        let started =
            r.vm.take_effects()
                .iter()
                .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
        if !started {
            break;
        }
        automatic += 1;
        run = r.vm.autoplay_run();
    }
    automatic
}

#[test]
fn every_shell_gets_three_automatic_episodes_then_still_watching() {
    let limit = u32::from(swiftly_vm::LIMIT);
    for (shell, sequence, expected) in [
        ("apple", apple as Sequence, limit),
        ("android", android as Sequence, limit),
        ("desktop in front", android as Sequence, limit),
        ("desktop in the background", desktop as Sequence, 0),
    ] {
        assert_eq!(
            automatic_switches(sequence),
            expected,
            "{shell}: the chain must stop after the limit (held: at once)"
        );
    }
}

#[test]
fn the_outside_start_decision_matches_the_chain() {
    let mut run = 0;
    let mut starts = 0;
    while let Some(next) = swiftly_vm::run_after_automatic(run) {
        run = next;
        starts += 1;
    }
    assert_eq!(starts, u32::from(swiftly_vm::LIMIT));
}

/// "Sleep: end of this episode" chosen in the menu, with `unattended` as the shell's own intents around it.
/// Whether an automatic episode started over the closing minute. Every shell only forwards the choice
/// (`PlayerIntent::SleepEndOfEpisode`); none keeps a timer of its own (`Werkzeuge/lint-shell-timers.py`).
fn next_episode_starts(unattended: Sequence, sleep_end_of_episode: bool) -> bool {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    unattended(&r);
    r.picture(101.0, 1775.0, 1800.0);
    if sleep_end_of_episode {
        r.vm.send(PlayerIntent::SleepEndOfEpisode, 101.0);
    }
    r.run(101.0, 161.0, 1775.0);
    r.vm.take_effects()
        .iter()
        .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }))
}

#[test]
fn sleep_end_of_episode_starts_no_next_episode_on_any_shell() {
    for (shell, sequence) in [
        ("apple", apple as Sequence),
        ("desktop in front", android as Sequence),
        ("desktop in the background", desktop as Sequence),
    ] {
        if shell != "desktop in the background" {
            assert!(
                next_episode_starts(sequence, false),
                "{shell}: without the sleep choice the next episode starts (the check would prove nothing otherwise)"
            );
        }
        assert!(
            !next_episode_starts(sequence, true),
            "{shell}: sleep at the end of the episode, and the next episode started"
        );
    }
}

/// What the screen says when the chain is held: the line, the same for every shell that reads the
/// player's view (Apple, desktop). Android's player reads the same line from the legacy tick
/// (`legacy_switch.rs`, "the held chain hands the shell the still-watching question"): that test asserts the tick's
/// `schaustDuNoch` equals `STILL_WATCHING_HINT`, the constant asserted here, so all shells say the same words.
fn held_screen(unattended: Sequence) -> Option<String> {
    let mut run = 0;
    while let Some(next) = swiftly_vm::run_after_automatic(run) {
        run = next;
    }
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_autoplay_run(run);
    unattended(&r);
    r.picture(101.0, 1775.0, 1800.0);
    // The line stays up for a few seconds only: look at every second.
    let mut said = None;
    for i in 0..60 {
        let from = 101.0 + f64::from(i);
        r.run(from, from + 1.0, 1775.0 + f64::from(i));
        said = said.or(r.vm.transport().hint);
    }
    said
}

#[test]
fn every_shell_shows_the_still_watching_line_when_the_chain_is_held() {
    for (shell, sequence) in [
        ("apple", apple as Sequence),
        ("android", android as Sequence),
        ("desktop in front", android as Sequence),
    ] {
        let hint = held_screen(sequence);
        assert_eq!(
            hint.as_deref(),
            Some(swiftly_vm::STILL_WATCHING_HINT),
            "{shell}: the held chain says nothing"
        );
    }
}
