//! The legacy player core when the switch to the next episode fails: the host (iOS, tvOS, macOS, Android) reads `advance`
//! from every 500 ms tick and calls the switch; a failed switch must not be repeated by the next ticks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;
use crate::u1_rig as rig;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::account;
use common::script::{Script, host, wait_for};
use futures_executor::block_on;
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_vm::{
    LegacyPlayback, PendingReport, PendingSink, ReportDesk, ViewCache, account_client,
};

struct Sink;

impl PendingSink for Sink {
    fn record(&self, _: PendingReport) {}
}

const SOURCES: &str = r#"[{"Id": "s0", "Name": "Fassung", "Container": "mkv", "Size": 1000000000,
 "SupportsDirectPlay": true, "DefaultAudioStreamIndex": 1, "DefaultSubtitleStreamIndex": -1,
 "MediaStreams": [
  {"Index":0,"Type":"Video","Codec":"h264","Width":1920,"Height":1080},
  {"Index":1,"Type":"Audio","Codec":"aac","Language":"eng","Channels":2,"IsDefault":true}]}]"#;

/// An episode with a successor whose plan the server cannot give (a 500 on everything about `e2` and `e5`, the
/// episode a user picks). `on_next_plan` runs when the plan of `e2` is asked for, `play_session` names each open.
fn server(
    on_next_plan: impl Fn() + Send + Sync + 'static,
    play_session: impl Fn() -> String + Send + Sync + 'static,
) -> Arc<Script> {
    server_with_segments("{}", on_next_plan, play_session)
}

/// As [`server`], with `segments` as the answer to `/MediaSegments/e1`.
fn server_with_segments(
    segments: &'static str,
    on_next_plan: impl Fn() + Send + Sync + 'static,
    play_session: impl Fn() -> String + Send + Sync + 'static,
) -> Arc<Script> {
    server_of_series(
        segments,
        r#"{"Items": [
            {"Id": "e1", "Name": "Folge 1", "Type": "Episode", "SeriesId": "sr"},
            {"Id": "e2", "Name": "Folge 2", "Type": "Episode", "SeriesId": "sr"}
        ], "TotalRecordCount": 2}"#,
        on_next_plan,
        play_session,
    )
}

/// As [`server_with_segments`], with `episodes` as the answer to `/Shows/sr/Episodes`.
fn server_of_series(
    segments: &'static str,
    episodes: &'static str,
    on_next_plan: impl Fn() + Send + Sync + 'static,
    play_session: impl Fn() -> String + Send + Sync + 'static,
) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path().to_owned();
        if p.contains("/MediaSegments/e1") {
            return Some(segments.to_owned());
        }
        let sources: serde_json::Value = serde_json::from_str(SOURCES).unwrap();
        if p.ends_with("/Items/e1") {
            return Some(
                serde_json::json!({
                    "Id": "e1", "Name": "Folge 1", "Type": "Episode", "SeriesId": "sr",
                    "RunTimeTicks": 15_000_000_000_i64, "MediaSources": sources
                })
                .to_string(),
            );
        }
        if p.ends_with("/Items/e1/PlaybackInfo") {
            return Some(
                serde_json::json!({"MediaSources": sources, "PlaySessionId": play_session()})
                    .to_string(),
            );
        }
        if p.ends_with("/Shows/sr/Episodes") {
            return Some(episodes.to_owned());
        }
        if p.contains("/Items/e2") {
            on_next_plan();
            return None;
        }
        if p.contains("/Items/e5") {
            return None;
        }
        Some("{}".into())
    })
}

fn server_without_the_next_plan() -> Arc<Script> {
    server(|| {}, || "ps1".to_owned())
}

/// The core on `net`, with `host`'s cache if it has one.
fn core_on(net: &Arc<Script>, host: &swiftly_vm::Host) -> LegacyPlayback<Script> {
    let acct = account("T1");
    let client = Arc::new(account_client(net, host, &acct).unwrap());
    let desk = ReportDesk::jellyfin(
        client,
        &acct.user_id,
        Arc::clone(&host.spawner),
        Arc::clone(&host.clock),
        Arc::new(Sink),
    );
    LegacyPlayback::new(net, host, &acct, Arc::new(desk)).unwrap()
}

/// The core's own clock (`Run::now`) is real time: the end-of-file advance waits five seconds after opening.
/// The test moves that clock on instead of sleeping through the ramp.
fn after_the_ramp(core: &LegacyPlayback<Script>) {
    core.advance_clock(5200);
}

fn posts(net: &Script, suffix: &str) -> usize {
    net.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|q| q.url.path().ends_with(suffix))
        .count()
}

/// The host's side of one tick of the 25-minute file at `position`: the picture runs.
fn tick_at(core: &LegacyPlayback<Script>, position: f64) -> bool {
    let out: serde_json::Value =
        serde_json::from_str(&core.playback_tick(1500.0, position, true, true, true, false, false))
            .unwrap();
    out["weiterschalten"].as_bool().unwrap_or(false)
}

/// A tick at the end of the file.
fn tick(core: &LegacyPlayback<Script>) -> bool {
    tick_at(core, 1499.5)
}

/// The card runs out at the end of the file, the host switches, and the switch fails; the next ticks do not ask again.
fn fail_the_switch_at_the_end(core: &LegacyPlayback<Script>) {
    assert!((0..400).any(|_| tick(core)), "the countdown never ran out");
    let answer = block_on(core.episode_switch("", 1499.5));
    assert!(answer.contains("gescheitert"), "no plan: {answer}");
    assert!((0..20).all(|_| !tick(core)), "a failed attempt is repeated");
}

#[test]
fn a_failed_switch_is_not_repeated_by_the_ticks_that_follow() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);

    // The card counts down at the end of the file; when it runs out the tick says "advance" and the host switches.
    let mut attempts = 0;
    let mut failed_at = None;
    for n in 0..400 {
        if tick(&core) {
            attempts += 1;
            let answer = block_on(core.episode_switch("", 1499.5));
            assert!(answer.contains("gescheitert"), "no plan: {answer}");
            failed_at = Some(n);
            break;
        }
    }
    assert!(failed_at.is_some(), "the countdown never ran out");

    // The next twenty ticks (ten seconds) at the end of the same file: a host that follows `advance` must not try again.
    for _ in 0..20 {
        if tick(&core) {
            attempts += 1;
            block_on(core.episode_switch("", 1499.5));
        }
    }
    wait_for("the re-reported start", || {
        posts(&net, "/Sessions/Playing") >= 2
    });
    assert_eq!(attempts, 1, "one attempt per title end");
    assert_eq!(
        net.urls()
            .iter()
            .filter(|u| u.contains("/Items/e2/PlaybackInfo"))
            .count()
            + posts(&net, "/Items/e2"),
        1,
        "the next episode's plan was asked for once"
    );
    assert_eq!(posts(&net, "/Sessions/Playing/Stopped"), 1, "one stop");
    // The old episode runs on after the failed switch, so it reports its start once more (the server saw it stopped);
    // that happens once, not on every tick.
    assert_eq!(
        posts(&net, "/Sessions/Playing"),
        2,
        "start, and one start after the failure"
    );

    // The user can still press Next: a deliberate switch is tried (and fails again, with its notice).
    let again = block_on(core.episode_switch("", 1499.5));
    assert!(again.contains("gescheitert"));
    assert_eq!(posts(&net, "/Sessions/Playing/Stopped"), 2);
}

/// A pick of the user's own that fails is not the switch the tick asks for: the end of the file and the card still
/// advance afterwards (the first version of the latch blocked them for the rest of the title).
#[test]
fn a_failed_pick_of_the_user_leaves_the_advance_at_the_end_alone() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);

    let answer = block_on(core.episode_switch("e5", 1400.0));
    assert!(answer.contains("gescheitert"), "no plan for e5: {answer}");

    assert!(
        (0..400).any(|_| tick(&core)),
        "the title ends and the tick never asks to advance"
    );
}

/// A switch that fails late belongs to the title it started on: a title opened meanwhile must not carry its mark.
#[test]
fn a_late_failure_does_not_mark_a_title_opened_meanwhile() {
    let asked = Arc::new(AtomicBool::new(false));
    let opens = Arc::new(AtomicUsize::new(0));
    let net = {
        let asked = Arc::clone(&asked);
        let opens = Arc::clone(&opens);
        server(
            move || {
                asked.store(true, Ordering::SeqCst);
                // The plan request is slow, and then it fails.
                std::thread::sleep(std::time::Duration::from_millis(600));
            },
            move || format!("ps{}", opens.fetch_add(1, Ordering::SeqCst)),
        )
    };
    let core = Arc::new(core_on(&net, &host()));
    block_on(core.open("e1", "")).unwrap();
    let switch = {
        let core = Arc::clone(&core);
        std::thread::spawn(move || block_on(core.episode_switch("", 1499.5)))
    };
    wait_for("the plan request of the next episode", || {
        asked.load(Ordering::SeqCst)
    });
    // The user opens the title again (a new play session) while the switch still waits for its plan.
    block_on(core.open("e1", "")).unwrap();
    let answer = switch.join().unwrap();
    assert!(answer.contains("gescheitert"), "no plan for e2: {answer}");
    after_the_ramp(&core);

    assert!(
        (0..400).any(|_| tick(&core)),
        "the new title was marked by the failure of the old one"
    );
}

/// After a failed switch the end of the file does not ask again, but a seek back well before the end is a new run
/// up to the end: it advances then.
#[test]
fn playing_to_the_end_again_after_a_seek_back_advances_again() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    fail_the_switch_at_the_end(&core);

    // The user seeks two minutes back (the host reports the jump), and plays on to the end, half a second per tick.
    core.jump_reported(1380.0);
    for _ in 0..4 {
        assert!(!tick_at(&core, 1380.0));
    }
    let second_run = (0..640).map(|n| (1380.0 + 0.5 * f64::from(n)).min(1499.5));
    assert!(
        second_run
            .into_iter()
            .any(|position| tick_at(&core, position)),
        "the second run to the end never asks to advance"
    );
}

/// The link to the server comes back after a real outage: the failure may have been the outage's, so the end of the
/// file asks again.
#[test]
fn an_advance_asks_again_when_the_server_link_comes_back() {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let mut host = host();
    host.cache = Some(cache.clone());
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host);
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    fail_the_switch_at_the_end(&core);

    cache.link_came_back();
    assert!(
        (0..400).any(|_| tick(&core)),
        "the end of the file never asks again after the link came back"
    );
}

// MARK: The end of an episode that no outro reaches the end of the file of (17.11.).

/// One tick of a `duration` file at `position`: the picture runs until the end of the file, then it stands there.
fn tick_of(core: &LegacyPlayback<Script>, duration: f64, position: f64) -> (bool, bool) {
    let running = position < duration;
    let out: serde_json::Value = serde_json::from_str(
        &core.playback_tick(duration, position, true, running, true, false, false),
    )
    .unwrap();
    (
        out["einblendung"].as_str() == Some("karte"),
        out["weiterschalten"].as_bool().unwrap_or(false),
    )
}

/// Ticks of 500 ms from `from` to the end of the file and `after` seconds beyond it. Returns the position at which the
/// card first showed and the first position at which the tick asked the host to advance (the end of the file counts
/// as `duration`).
fn walk_to_the_end(
    core: &LegacyPlayback<Script>,
    duration: f64,
    from: f64,
    after: f64,
) -> (Option<f64>, Option<f64>) {
    let (mut card, mut advance) = (None, None);
    let mut position = from;
    let mut beyond = 0.0;
    while beyond < after {
        position = (position + 0.5).min(duration);
        if position >= duration {
            beyond += 0.5;
        }
        let (shows, asks) = tick_of(core, duration, position);
        if shows && card.is_none() {
            card = Some(position);
        }
        if asks && advance.is_none() {
            advance = Some(position + beyond);
        }
    }
    (card, advance)
}

#[test]
fn a_short_episode_without_markers_shows_the_card_in_its_last_seconds_and_then_advances() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    // Two minutes: the long-file rules (over five minutes) offered nothing here before.
    let (card, advance) = walk_to_the_end(&core, 120.0, 100.0, 20.0);
    assert!(
        card.is_some_and(|c| (c - 113.0).abs() <= 0.5),
        "card at {card:?}"
    );
    assert!(
        advance.is_some_and(|a| (a - 121.0).abs() <= 1.0),
        "advance at {advance:?}"
    );
}

#[test]
fn a_long_episode_without_markers_shows_the_short_card_and_not_the_thirty_second_one() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    // Twenty-five minutes, no marker: the card used to open 30 s before the end and count to the end of the file.
    let (card, advance) = walk_to_the_end(&core, 1500.0, 1450.0, 20.0);
    assert!(
        card.is_some_and(|c| (c - 1493.0).abs() <= 0.5),
        "card at {card:?}"
    );
    assert!(
        advance.is_some_and(|a| (a - 1501.0).abs() <= 1.0),
        "advance at {advance:?}"
    );
}

#[test]
fn an_outro_that_ends_a_minute_early_shows_the_card_in_the_last_seconds_and_then_advances() {
    // Outro 1300-1440 s of a 1500 s file.
    let net = server_with_segments(
        r#"{"Items":[{"Type":"Outro","StartTicks":13000000000,"EndTicks":14400000000}]}"#,
        || {},
        || "ps1".to_owned(),
    );
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    let (card, advance) = walk_to_the_end(&core, 1500.0, 1450.0, 20.0);
    // The same short card as a file without markers: no 30 second card for either.
    assert!(
        card.is_some_and(|c| (c - 1493.0).abs() <= 0.5),
        "card at {card:?}"
    );
    assert!(
        advance.is_some_and(|a| (a - 1501.0).abs() <= 1.0),
        "advance at {advance:?}"
    );
}

#[test]
fn cancelling_the_closing_card_leaves_the_end_of_the_file_without_an_advance() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    let mut position = 100.0;
    while position < 114.0 {
        position += 0.5;
        tick_of(&core, 120.0, position);
    }
    assert!(
        tick_of(&core, 120.0, position).0,
        "no card in the last seconds"
    );
    assert!(core.offering_close(), "Back found no card");
    let (card, advance) = walk_to_the_end(&core, 120.0, position, 30.0);
    assert_eq!(card, None, "the card came back");
    assert_eq!(advance, None, "a cancelled card still advanced");
}

#[test]
fn a_last_episode_gets_no_closing_card() {
    let net = server_of_series(
        "{}",
        r#"{"Items": [{"Id": "e1", "Name": "Folge 1", "Type": "Episode", "SeriesId": "sr"}],
            "TotalRecordCount": 1}"#,
        || {},
        || "ps1".to_owned(),
    );
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    let (card, advance) = walk_to_the_end(&core, 120.0, 100.0, 20.0);
    assert_eq!((card, advance), (None, None));
}

/// A quality change (or a decoder retry, or a new subtitle from the search) replans the same title. The host loads the
/// new stream without starting it exactly when the old one was paused: the core says so in the answer (`pausiert`), and
/// it keeps saying so for the next reload until the host reports that the title plays again.
#[test]
fn a_reload_of_a_paused_title_says_paused_and_a_playing_one_does_not() {
    fn says_paused(answer: &str) -> bool {
        let o: serde_json::Value = serde_json::from_str(answer).unwrap();
        assert_eq!(o["ergebnis"], "gewechselt", "the switch failed: {answer}");
        o["pausiert"].as_bool().unwrap_or(false)
    }
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    tick_at(&core, 2.0);

    // Playing: the reload plays on.
    assert!(!says_paused(&block_on(core.quality_switch(3.0))));

    // Paused, then a reload: the new stream is to stay paused, and so is the one after it.
    core.run_state_reported(false, 3.2);
    assert!(says_paused(&block_on(core.quality_switch(3.2))));
    assert!(says_paused(&block_on(core.decoder_retry(3.2))));

    // Played again, then reloaded: playing.
    core.run_state_reported(true, 3.4);
    assert!(!says_paused(&block_on(core.quality_switch(3.4))));
}

// MARK: The sleep timer is the core's on the legacy (Android) path too (u1-7).

/// "Sleep at the end of the episode": the card runs out and the end of the file is reached, and the tick never asks
/// the host to advance; the host (Android) only sent the choice.
#[test]
fn sleep_at_the_end_of_the_episode_holds_the_automatic_advance_on_the_legacy_path() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    tick_at(&core, 1400.0);
    core.sleep_end_of_episode(1.0);
    assert!(core.sleep_is_end());
    assert!(core.sleep_minutes().is_some());
    assert!(
        (0..400).all(|_| !tick(&core)),
        "the episode handed over although sleep at the end was chosen"
    );
    // The choice off again: the end of the file advances as before.
    core.sleep_set(None);
    assert!(!core.sleep_is_end());
    assert!(
        (0..400).any(|_| tick(&core)),
        "without the sleep choice the end of the file advances"
    );
}

/// Minutes: the deadline passes on a tick (reported once, the minutes cleared), and the shell has no timer of its own.
#[test]
fn the_sleep_deadline_is_reported_by_the_tick_once_on_the_legacy_path() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    core.sleep_set(Some(0));
    let fired = |c: &LegacyPlayback<Script>| {
        let out: serde_json::Value =
            serde_json::from_str(&c.playback_tick(1500.0, 100.0, true, true, true, false, false))
                .unwrap();
        out["schlafAbgelaufen"].as_bool().unwrap_or(false)
    };
    assert!(
        fired(&core),
        "the deadline passed and the tick did not say so"
    );
    assert!(!fired(&core), "the deadline is reported once");
    assert_eq!(core.sleep_minutes(), None);
}

/// After process death the restored Android player (and any shell that lost its screen) must not hand over to the next
/// episode by itself until someone is there again: the legacy bridge has the same `ScreenLost` as the player's chain.
#[test]
fn a_lost_screen_holds_the_automatic_advance_until_someone_is_there() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    tick_at(&core, 1400.0);
    core.playback_screen_lost();
    assert!(
        (0..400).all(|_| !tick(&core)),
        "the episode handed over although the screen was lost"
    );
    core.playback_present();
    assert!(
        (0..400).any(|_| tick(&core)),
        "someone is there again: the end of the file advances"
    );
}

// MARK: The held chain on the legacy (Android) path (u1-1b): the question comes from the core.

/// A tick at the end of the file, as JSON.
fn end_tick(core: &LegacyPlayback<Script>) -> serde_json::Value {
    serde_json::from_str(&core.playback_tick(1500.0, 1499.5, true, true, true, false, false))
        .unwrap()
}

/// Three automatic episodes in a row with nobody there (each one opened again, the end of the file advances).
fn three_automatic_episodes(core: &LegacyPlayback<Script>) {
    for round in 0..3 {
        block_on(core.open("e1", "")).unwrap();
        after_the_ramp(&core);
        assert!(
            (0..400).any(|_| tick(core)),
            "automatic episode {round} did not advance"
        );
    }
}

/// After three automatic episodes the end of the fourth does not advance and the tick says the one-time line itself (the
/// Android player showed a frozen frame and nothing else), in the catalog's words; the regular progress report stays
/// quiet while it waits; a touch lets the chain go on.
#[test]
fn the_held_chain_hands_the_shell_the_still_watching_question_and_stays_quiet() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    three_automatic_episodes(&core);
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    let first = (0..400)
        .map(|_| end_tick(&core))
        .find(|t| t.get("schaustDuNoch").is_some())
        .expect("the held chain says nothing: the player shows a frozen frame");
    // One line, the same one the player core says on Apple and desktop (`STILL_WATCHING_HINT`), no button texts.
    assert_eq!(first["schaustDuNoch"], swiftly_vm::STILL_WATCHING_HINT);
    assert!(
        (0..40).all(|_| !end_tick(&core)["weiterschalten"].as_bool().unwrap_or(false)),
        "the held chain advanced by itself"
    );
    // Ten seconds of wall time pass while it waits: no progress report goes out for them.
    core.advance_clock(300);
    let before = posts(&net, "/Sessions/Playing/Progress");
    core.advance_clock(10_500);
    assert!(end_tick(&core).get("schaustDuNoch").is_some());
    core.advance_clock(300);
    assert_eq!(
        posts(&net, "/Sessions/Playing/Progress"),
        before,
        "a progress report repeats while the chain is held"
    );
    // A touch: someone is there, the chain goes on and the question is gone.
    core.playback_present();
    assert!(
        (0..400).any(|_| end_tick(&core)["weiterschalten"].as_bool().unwrap_or(false)),
        "a touch does not let the chain go on"
    );
    assert!(end_tick(&core).get("schaustDuNoch").is_none());
}

/// Ticks of 500 ms through a whole file of `duration` seconds and `after` seconds beyond its end; returns whether the
/// tick asked the host to advance and the first `schaustDuNoch` line it said.
fn play_through(
    core: &LegacyPlayback<Script>,
    duration: f64,
    after: f64,
) -> (bool, Option<String>) {
    let (mut asked, mut said) = (false, None);
    let mut position: f64 = 0.0;
    let mut beyond = 0.0;
    while beyond < after {
        position = (position + 0.5).min(duration);
        if position >= duration {
            beyond += 0.5;
        }
        let out: serde_json::Value = serde_json::from_str(&core.playback_tick(
            duration,
            position,
            true,
            position < duration,
            true,
            false,
            false,
        ))
        .unwrap();
        asked |= out["weiterschalten"].as_bool().unwrap_or(false);
        if said.is_none() {
            said = out["schaustDuNoch"].as_str().map(str::to_owned);
        }
    }
    (asked, said)
}

/// u1-1b, the run the Android phone failed: twelve-second episodes (the fixture's clips) hand over through the card's
/// countdown, never through the long-file end rule. After three automatic ones the fourth must hold the chain and say
/// the question in its tick; the hold only looked at the long-file rule, so the player stopped on a frozen last frame.
#[test]
fn a_short_episode_at_the_chain_limit_holds_and_asks_instead_of_stopping_silently() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    for round in 0..3 {
        block_on(core.open("e1", "")).unwrap();
        let (asked, said) = play_through(&core, 12.0, 6.0);
        assert!(asked, "automatic short episode {round} did not advance");
        assert!(said.is_none(), "episode {round} asked too early");
    }
    block_on(core.open("e1", "")).unwrap();
    let (asked, said) = play_through(&core, 12.0, 20.0);
    assert!(!asked, "the held chain advanced by itself");
    assert_eq!(
        said.as_deref(),
        Some(swiftly_vm::STILL_WATCHING_HINT),
        "the held chain says nothing: the player shows a frozen frame"
    );
    // Play: someone is there, the held episode hands over and the question is gone.
    core.playback_present();
    let out: serde_json::Value =
        serde_json::from_str(&core.playback_tick(12.0, 12.0, true, false, true, false, false))
            .unwrap();
    assert_eq!(
        out["weiterschalten"].as_bool(),
        Some(true),
        "Play does not hand over: {out}"
    );
    assert!(out.get("schaustDuNoch").is_none());
}

/// Holds the chain on a twelve-second episode (three automatic ones before it); returns the first held tick.
fn hold_a_short_episode(core: &LegacyPlayback<Script>) -> serde_json::Value {
    for _ in 0..3 {
        block_on(core.open("e1", "")).unwrap();
        assert!(play_through(core, 12.0, 6.0).0);
    }
    block_on(core.open("e1", "")).unwrap();
    assert!(
        play_through(core, 12.0, 10.0).1.is_some(),
        "the chain did not hold"
    );
    serde_json::from_str(&core.playback_tick(12.0, 12.0, true, false, true, false, false)).unwrap()
}

/// The core says which hint stays: the held chain's question stays until an answer (`hinweisBleibt`), so phone and TV
/// follow one rule instead of each shell's own five-second timer (the TV cleared it after five seconds).
#[test]
fn the_held_question_is_marked_as_a_hint_that_stays_and_other_ticks_are_not() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    let plain: serde_json::Value =
        serde_json::from_str(&core.playback_tick(12.0, 2.0, true, true, true, false, false))
            .unwrap();
    assert!(
        plain.get("hinweisBleibt").is_none(),
        "a plain tick keeps a hint: {plain}"
    );
    let held = hold_a_short_episode(&core);
    assert_eq!(
        held["hinweisBleibt"].as_bool(),
        Some(true),
        "the held question may time out: {held}"
    );
}

/// A seek while held is someone there: the hold ends, the core tells the shell to play on from the new point
/// (`weiterspielen`, once), the question is gone and the chain starts again (the phone stayed paused on a still).
#[test]
fn a_seek_while_held_ends_the_hold_and_plays_on() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    hold_a_short_episode(&core);
    let jumped: serde_json::Value = serde_json::from_str(&core.jump_reported(6.0)).unwrap();
    assert_eq!(
        jumped["weiterspielen"].as_bool(),
        Some(true),
        "the seek leaves a paused still: {jumped}"
    );
    assert!(jumped.get("schaustDuNoch").is_none());
    let next: serde_json::Value =
        serde_json::from_str(&core.playback_tick(12.0, 6.5, true, true, true, false, false))
            .unwrap();
    assert!(
        next.get("schaustDuNoch").is_none() && next.get("weiterspielen").is_none(),
        "{next}"
    );
    // Someone was there: the chain starts again, so playing to the end does not hold and ask a second time (the card
    // counts down again after the seek and hands over, see the u1-1b round 4 test below).
    let (_, said) = play_through_from(&core, 12.0, 6.5, 10.0);
    assert!(said.is_none(), "after the seek the chain stays held");
}

fn play_through_from(
    core: &LegacyPlayback<Script>,
    duration: f64,
    from: f64,
    after: f64,
) -> (bool, Option<String>) {
    let (mut asked, mut said) = (false, None);
    let (mut position, mut beyond) = (from, 0.0);
    while beyond < after {
        position = (position + 0.5).min(duration);
        if position >= duration {
            beyond += 0.5;
        }
        let out: serde_json::Value = serde_json::from_str(&core.playback_tick(
            duration,
            position,
            true,
            position < duration,
            true,
            false,
            false,
        ))
        .unwrap();
        asked |= out["weiterschalten"].as_bool().unwrap_or(false);
        if said.is_none() {
            said = out["schaustDuNoch"].as_str().map(str::to_owned);
        }
    }
    (asked, said)
}

/// What a seek back after a held chain leads to on a twelve-second episode: whether the end hands over again, and
/// whether the question comes back.
#[derive(Debug, PartialEq)]
struct AfterTheSeek {
    advanced_at_the_end: bool,
    asked_again: bool,
}

/// The legacy path (Android): chain held, a seek back, play to the end.
fn legacy_after_the_seek() -> AfterTheSeek {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    hold_a_short_episode(&core);
    let jumped: serde_json::Value = serde_json::from_str(&core.jump_reported(6.0)).unwrap();
    assert_eq!(jumped["weiterspielen"].as_bool(), Some(true), "{jumped}");
    let (asked, said) = play_through_from(&core, 12.0, 6.0, 10.0);
    AfterTheSeek {
        advanced_at_the_end: asked,
        asked_again: said.is_some(),
    }
}

/// The player core (Apple, desktop): the chain at its limit holds the same short episode, the user seeks back, play to
/// the end.
fn player_after_the_seek(held: bool) -> AfterTheSeek {
    use swiftly_playback::engine::EngineEvent;
    use swiftly_vm::{PlayerEffect, PlayerIntent, PlayerPrefs};
    let r = rig::rig_with(0.0, true, PlayerPrefs::default());
    let mut run = 0;
    while held && let Some(next) = swiftly_vm::run_after_automatic(run) {
        run = next;
    }
    r.vm.set_autoplay_run(run);
    r.picture(101.0, 0.0, 12.0);
    let clock = |now: f64, position: f64| {
        r.vm.engine_event(
            EngineEvent::Clock {
                position,
                source_time: position,
            },
            now,
        );
        r.vm.display_tick(now - 0.25);
        r.vm.tick(now);
    };
    let (mut now, mut position) = (101.0, 0.0_f64);
    let walk = |to_end_and: f64, from: f64, now: &mut f64, position: &mut f64| {
        *position = from;
        let mut beyond = 0.0;
        let (mut started, mut said) = (false, false);
        while beyond < to_end_and {
            *now += 0.5;
            *position = (*position + 0.5).min(12.0);
            if *position >= 12.0 {
                beyond += 0.5;
            }
            clock(*now, *position);
            started |=
                r.vm.take_effects()
                    .iter()
                    .any(|e| matches!(e, PlayerEffect::StartEpisode { .. }));
            said |= r.vm.transport().hint.as_deref() == Some(swiftly_vm::STILL_WATCHING_HINT);
        }
        (started, said)
    };
    let (started, said) = walk(10.0, 0.0, &mut now, &mut position);
    if !held {
        return AfterTheSeek {
            advanced_at_the_end: started,
            asked_again: said,
        };
    }
    assert!(
        !started && said,
        "the chain at its limit did not hold on a short episode (started {started}, said {said})"
    );
    // Someone seeks back; the bar and the keys are input.
    r.vm.send(PlayerIntent::SeekTo(6.0), now);
    let (started, said) = walk(10.0, 6.0, &mut now, &mut position);
    AfterTheSeek {
        advanced_at_the_end: started,
        asked_again: said,
    }
}

/// The class guard for u1-1b: the same sequence (chain held, a seek back, play to the end of a 12 s episode) comes out
/// the same on the player core (Apple, desktop) and on the legacy path (Android). Both hand over at the end now: a seek
/// arms the card again (`OfferingLayer::jumped` clears `triggered`), because the end-of-file rule only covers files
/// over a minute (`episodes_end::advance`) and a twelve-second clip only hands over through its card. A real episode
/// (over a minute) hands over after a seek back too (`playing_to_the_end_again_after_a_seek_back_advances_again`).
#[test]
fn a_seek_back_after_the_hold_comes_out_the_same_on_both_paths() {
    let legacy = legacy_after_the_seek();
    // Control: with nobody-chain not at its limit the same walk does hand over (else the check below proves nothing).
    assert!(
        player_after_the_seek(false).advanced_at_the_end,
        "the control episode does not hand over"
    );
    let player = player_after_the_seek(true);
    eprintln!("legacy {legacy:?} player {player:?}");
    assert_eq!(
        legacy, player,
        "the two paths decide differently after the seek"
    );
}

/// u1-1b round 4 (pruefer3, Android phone): the question is held on a twelve-second episode, the user taps the seek bar,
/// playback goes on and reaches the end of the file. It must hand over to the next episode or ask again, on both paths;
/// it stayed paused on the last frame, without a card and without a question.
#[test]
fn a_seek_during_the_hold_on_a_short_episode_then_the_end_hands_over_or_asks() {
    let legacy = legacy_after_the_seek();
    assert!(
        legacy.advanced_at_the_end || legacy.asked_again,
        "legacy path (Android): a frozen still at the end ({legacy:?})"
    );
    let player = player_after_the_seek(true);
    assert!(
        player.advanced_at_the_end || player.asked_again,
        "player core (Apple, desktop): a frozen still at the end ({player:?})"
    );
}

/// A seek while a hand-over is running (the plan of the next episode is being fetched) must not arm the closing card
/// again: the player core skips its card tick while the switch is busy (`offering_catch_up`, player.rs), and the legacy
/// path (Android) must come out the same (`jump_reported` had no such guard). Otherwise the card of the title that is
/// about to be replaced counts down a second time, and when the hand-over fails the card hands over twice.
#[test]
fn a_seek_during_a_running_handover_does_not_re_arm_the_card() {
    let net = server_without_the_next_plan();
    let core = core_on(&net, &host());
    block_on(core.open("e1", "")).unwrap();
    after_the_ramp(&core);
    // The card counts down at the end of the file and runs out: the host starts the hand-over.
    assert!((0..400).any(|_| tick(&core)), "the countdown never ran out");
    let spent: serde_json::Value = end_tick(&core);
    let rest_before = spent["countdownRest"]
        .as_f64()
        .or(spent["countdown_rest"].as_f64());
    let asked = net.count("e2");
    net.gate.close();
    std::thread::scope(|scope| {
        let switch = scope.spawn(|| block_on(core.episode_switch("", 1499.5)));
        wait_for("the hand-over to ask for the plan of e2", || {
            net.count("e2") > asked
        });
        // The user seeks while the plan is out: the tick is answered `{}` (the switch is busy).
        assert_eq!(
            core.playback_tick(1500.0, 1499.5, true, true, true, false, false),
            "{}"
        );
        let jumped: serde_json::Value = serde_json::from_str(&core.jump_reported(1480.0)).unwrap();
        net.gate.open();
        let _ = switch.join().unwrap();
        let after = jumped["countdownRest"]
            .as_f64()
            .or(jumped["countdown_rest"].as_f64());
        assert_eq!(
            after, rest_before,
            "the seek re-armed the card during the hand-over: {jumped} (before: {spent})"
        );
    });
}

/// The player core (Apple, desktop) twin of `a_seek_during_a_running_handover_does_not_re_arm_the_card`: the closing card ran
/// out and the hand-over is under way (the host has not answered with the next plan). A seek then must leave the card alone:
/// `PlayerVm::jumped` called `OfferingLayer::jumped` unconditionally and only the tick was blocked by the busy switch.
#[test]
fn a_seek_during_a_running_handover_does_not_re_arm_the_card_on_the_player_core() {
    use swiftly_playback::sections::{Art, Segment};
    use swiftly_vm::{OfferView, PlayerEffect, PlayerIntent, PlayerPrefs};
    let r = rig::rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_sections(vec![Segment::new(Art::Credits, 3500.0, 3600.0)]);
    r.picture(101.0, 3499.0, 3600.0);
    r.run(101.0, 103.0, 3499.0);
    r.run(103.0, 104.0, 3501.0);
    let counting = |v: &OfferView| matches!(v, OfferView::Card { .. });
    assert!(counting(&r.vm.offer().view), "the card never showed");
    let now = r.run(104.0, 113.0, 3502.0);
    assert!(
        r.vm.take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { .. })),
        "the hand-over did not start"
    );
    let before = r.vm.offer().view;
    r.vm.send(PlayerIntent::SeekTo(3490.0), now);
    let after = r.vm.offer().view;
    assert_eq!(
        before, after,
        "the seek re-armed the closing card during the hand-over"
    );
    let now = r.run(now, now + 10.0, 3490.0);
    assert!(
        !r.vm
            .take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::StartEpisode { .. })),
        "the card handed over a second time (now {now})"
    );
}
