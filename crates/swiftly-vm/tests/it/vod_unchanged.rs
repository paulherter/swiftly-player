//! Baseline for "VOD unchanged": pins today's behaviour of the view-model places that Live TV will guard
//! (CORE-PLAN 5.3, places 1-10). A normal movie or episode must keep behaving exactly like this once a
//! live branch exists. Test names start with the place number. Places 11 and 12 live in
//! `swiftly-playback/tests/vod_unchanged.rs`, places 22 and 23 in `swiftly-player-surface/tests/vod_unchanged.rs`.
//!
//! Large outputs are blessed snapshots in `tests/snapshots/` (`SWIFTLY_BLESS=1` writes them, otherwise they are
//! compared).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use rig::{Rig, rig_with};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_net::{HttpRequest, MockTransport};
use swiftly_playback::engine::{EngineEvent, EngineState};
use swiftly_playback::sections::{Art, Segment};
use swiftly_vm::{
    AfterPlay, ClientReporter, Clock, OfferView, PendingReport, PendingSink, Phase, PlayerEffect,
    PlayerIntent, PlayerPrefs, PlexReporter, ReportKind, ReportMessage, Reporter, Shared, Spawner,
};

fn started(r: &Rig) -> Vec<PlayerEffect> {
    r.vm.take_effects()
        .into_iter()
        .filter(|e| matches!(e, PlayerEffect::StartEpisode { .. }))
        .collect()
}

fn good_network() -> PlayerPrefs {
    PlayerPrefs {
        network_favorable: true,
        ..PlayerPrefs::default()
    }
}

// ------------------------------------------------------------------ place 1

#[test]
fn p01_duration_shows_the_runtime_before_the_engine_knows_and_the_engine_length_after() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    assert_eq!(r.vm.transport().duration, 3600.0, "runtime fallback");
    r.vm.engine_event(EngineEvent::Duration(0.0), 100.5);
    assert_eq!(r.vm.transport().duration, 3600.0, "zero is no length");
    r.vm.engine_event(EngineEvent::Duration(3590.0), 100.6);
    r.vm.display_tick(100.75);
    r.vm.tick(101.0);
    assert_eq!(r.vm.transport().duration, 3590.0);
}

// ------------------------------------------------------------------ place 2

#[test]
fn p02_the_end_puts_the_position_on_the_duration_and_the_phase_on_ended() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.picture(101.0, 3500.0, 3600.0);
    r.run(101.0, 103.0, 3500.0);
    r.vm.engine_event(EngineEvent::State(EngineState::Ended), 103.0);
    r.vm.display_tick(103.25);
    r.vm.tick(103.5);
    let t = r.vm.transport();
    assert_eq!(t.phase, Phase::Ended);
    assert_eq!(t.position, 3600.0);
    assert!(t.error.is_none() && t.failure.is_none());
    assert!(
        !started(&r).iter().any(|_| true),
        "no next episode, nothing starts"
    );
}

#[test]
fn p02_ended_with_a_next_episode_starts_it_and_reports_the_stop_at_the_end() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.picture(101.0, 3590.0, 3600.0);
    r.vm.engine_event(EngineEvent::State(EngineState::Ended), 101.5);
    let mut t = 101.5;
    let mut starts = Vec::new();
    for _ in 0..40 {
        t += 0.5;
        r.vm.display_tick(t - 0.25);
        r.vm.tick(t);
        starts.extend(started(&r));
    }
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!(matches!(&starts[0], PlayerEffect::StartEpisode { id, .. } if id == "ep2"));
    let stop = r
        .reports
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|m| m.kind == ReportKind::Stop)
        .cloned();
    assert_eq!(stop.map(|m| m.seconds), Some(3600.0));
}

#[test]
fn p02_a_stream_that_dies_near_the_end_is_not_a_failure_but_one_mid_title_is() {
    let near = rig_with(0.0, false, PlayerPrefs::default());
    near.picture(101.0, 3598.0, 3600.0);
    near.vm.engine_event(
        EngineEvent::State(EngineState::Error {
            message: "died".into(),
            kind: None,
        }),
        102.0,
    );
    near.vm.display_tick(102.25);
    near.vm.tick(102.5);
    assert!(near.vm.transport().error.is_none());
    assert_eq!(near.vm.transport().position, 3600.0);

    let mid = rig_with(0.0, false, PlayerPrefs::default());
    mid.picture(101.0, 1000.0, 3600.0);
    mid.vm.engine_event(
        EngineEvent::State(EngineState::Error {
            message: "died".into(),
            kind: None,
        }),
        102.0,
    );
    mid.vm.display_tick(102.25);
    mid.vm.tick(102.5);
    assert!(mid.vm.transport().error.is_some());
}

// ------------------------------------------------------------------ place 3

fn describe(r: &Rig) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let t = r.vm.transport();
    let _ = writeln!(
        s,
        "transport phase={:?} position={} duration={} running={} picture={} tempo={}",
        t.phase, t.position, t.duration, t.running, t.picture_shown, t.tempo
    );
    let _ = writeln!(s, "offer {:?}", r.vm.offer().view);
    let _ = writeln!(s, "stage {:?}", r.vm.stage());
    s
}

/// Place 3 (snapshot): the whole picture of a VOD run (what the engine is told, what is reported, what the
/// shells read) from start to the hand-over to the next episode, as a blessed text file.
#[test]
fn p03_a_full_vod_run_matches_the_blessed_snapshot() {
    let r = rig_with(61.0, true, good_network());
    r.vm.set_sections(vec![
        Segment::new(Art::IntroSegment, 70.0, 100.0),
        Segment::new(Art::Credits, 3500.0, 3600.0),
    ]);
    let mut out = String::new();
    out.push_str(&describe(&r));
    r.picture(101.0, 61.0, 3600.0);
    let mut t = r.run(101.0, 125.0, 61.0);
    out.push_str(&describe(&r));
    r.vm.send(PlayerIntent::SeekTo(3490.0), t);
    r.vm.send(PlayerIntent::TogglePlay, t + 0.5);
    r.vm.send(PlayerIntent::TogglePlay, t + 1.0);
    t += 1.0;
    t = r.run(t, t + 40.0, 3490.0);
    out.push_str(&describe(&r));
    r.vm.engine_event(EngineEvent::State(EngineState::Ended), t);
    for _ in 0..30 {
        t += 0.5;
        r.vm.display_tick(t - 0.25);
        r.vm.tick(t);
    }
    out.push_str(&describe(&r));
    out.push_str("engine calls:\n");
    for c in r.engine.calls() {
        out.push_str(&format!("  {c}\n"));
    }
    out.push_str("reports:\n");
    for m in r.reports.0.lock().unwrap().iter() {
        out.push_str(&format!(
            "  {:?} item={} seconds={} runtime_ms={:?} tracks={:?}\n",
            m.kind, m.item_id, m.seconds, m.runtime_ms, m.tracks
        ));
    }
    out.push_str("effects:\n");
    for e in r.vm.take_effects() {
        out.push_str(&format!("  {e:?}\n"));
    }
    snapshot("vod_run.txt", &out);
}

fn snapshot(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    if swiftly_test_support::golden_write(&path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, want, "snapshot {name} changed: VOD behaviour moved");
}

// ------------------------------------------------------------------ place 4

#[test]
fn p04_the_next_episode_is_prepared_once_and_the_end_advances_it_once() {
    let r = rig_with(0.0, true, good_network());
    r.picture(101.0, 3300.0, 3600.0);
    let mut prepared = 0;
    let mut starts = Vec::new();
    let mut t = 101.0;
    let mut p = 3300.0;
    for _ in 0..800 {
        let to = t + 0.5;
        p += 0.5;
        r.vm.engine_event(
            EngineEvent::Clock {
                position: p,
                source_time: p,
            },
            to,
        );
        r.vm.display_tick(to - 0.25);
        r.vm.tick(to);
        t = to;
        for e in r.vm.take_effects() {
            match e {
                PlayerEffect::PrepareNext(id) => {
                    assert_eq!(id, "ep2");
                    prepared += 1;
                }
                e @ PlayerEffect::StartEpisode { .. } => starts.push((e, p)),
                _ => {}
            }
        }
        if !starts.is_empty() {
            break;
        }
    }
    assert_eq!(prepared, 1, "prepared exactly once");
    assert_eq!(starts.len(), 1);
    assert!(
        starts[0].1 > 3500.0 && starts[0].1 <= 3601.0,
        "{:?}",
        starts[0]
    );
}

#[test]
fn p04_nothing_is_prepared_or_advanced_without_a_next_episode_or_off_a_good_network() {
    let none = rig_with(0.0, false, good_network());
    none.picture(101.0, 3490.0, 3600.0);
    none.run(101.0, 160.0, 3490.0);
    assert!(none.vm.take_effects().iter().all(|e| !matches!(
        e,
        PlayerEffect::PrepareNext(_) | PlayerEffect::StartEpisode { .. }
    )));
    let bad = rig_with(
        0.0,
        true,
        PlayerPrefs {
            network_favorable: false,
            ..PlayerPrefs::default()
        },
    );
    bad.picture(101.0, 3490.0, 3600.0);
    bad.run(101.0, 125.0, 3490.0);
    assert!(
        !bad.vm
            .take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::PrepareNext(_)))
    );
}

// ------------------------------------------------------------------ place 5

#[test]
fn p05_the_intro_button_is_offered_inside_the_intro_and_hidden_outside() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.vm.set_sections(vec![Segment::new(Art::IntroSegment, 10.0, 60.0)]);
    r.picture(101.0, 20.0, 3600.0);
    r.run(101.0, 103.0, 20.0);
    match r.vm.offer().view {
        OfferView::Button { next_episode, .. } => assert!(!next_episode),
        other => panic!("{other:?}"),
    }
    let out = rig_with(0.0, false, PlayerPrefs::default());
    out.vm
        .set_sections(vec![Segment::new(Art::IntroSegment, 10.0, 60.0)]);
    out.picture(101.0, 1000.0, 3600.0);
    out.run(101.0, 103.0, 1000.0);
    assert_eq!(out.vm.offer().view, OfferView::Hidden);
}

#[test]
fn p05_the_outro_shows_the_countdown_card_of_the_next_episode_and_counts_it_down() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_sections(vec![Segment::new(Art::Credits, 3500.0, 3600.0)]);
    r.picture(101.0, 3499.0, 3600.0);
    r.run(101.0, 103.0, 3499.0);
    r.run(103.0, 104.0, 3501.0);
    match r.vm.offer().view {
        OfferView::Card {
            title,
            seconds_left,
            ..
        } => {
            assert_eq!(title, "Second");
            assert!((1..=7).contains(&seconds_left));
        }
        other => panic!("{other:?}"),
    }
}

// ------------------------------------------------------------------ place 6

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

fn done_count(kv: &Kv) -> Option<String> {
    swiftly_library::KeyValue::get(kv, "bewertungFertig")
}

#[test]
fn p06_a_title_watched_to_the_end_counts_once_when_the_player_closes() {
    let kv = Arc::new(Kv::default());
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.vm.set_after_play(Some(Arc::new(AfterPlay::new(kv.clone(), "1.0.3", true))));
    r.picture(101.0, 3500.0, 3600.0);
    r.run(101.0, 103.0, 3500.0);
    r.vm.send(PlayerIntent::Close, 103.0);
    assert_eq!(done_count(&kv).as_deref(), Some("1"));
    r.vm.send(PlayerIntent::Close, 104.0);
    assert_eq!(done_count(&kv).as_deref(), Some("1"), "counted once");
}

#[test]
fn p06_a_title_left_early_does_not_count() {
    let kv = Arc::new(Kv::default());
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.vm.set_after_play(Some(Arc::new(AfterPlay::new(kv.clone(), "1.0.3", true))));
    r.picture(101.0, 600.0, 3600.0);
    r.run(101.0, 103.0, 600.0);
    r.vm.send(PlayerIntent::Close, 103.0);
    assert_eq!(done_count(&kv), None);
}

// ------------------------------------------------------------------ place 7

#[test]
fn p07_scrubbing_by_the_set_seconds_moves_the_position_and_clamps_to_zero_and_the_length() {
    let prefs = PlayerPrefs {
        back_seconds: 30,
        forward_seconds: 30,
        ..PlayerPrefs::default()
    };
    let r = rig_with(0.0, false, prefs);
    r.picture(101.0, 100.0, 3600.0);
    r.vm.tick(101.5);
    r.vm.send(PlayerIntent::Forward, 102.0);
    assert!(r.engine.has("seek 130"), "{:?}", r.engine.calls());
    assert_eq!(r.vm.transport().position, 130.0);
    r.vm.send(PlayerIntent::Back, 103.5);
    assert_eq!(r.vm.transport().position, 100.0);
    r.vm.send(PlayerIntent::SeekTo(20.0), 105.0);
    r.vm.send(PlayerIntent::Back, 106.0);
    assert_eq!(r.vm.transport().position, 0.0);
    assert!(r.engine.has("seek 0"));
    r.vm.send(PlayerIntent::SeekTo(3590.0), 108.0);
    r.vm.send(PlayerIntent::Forward, 109.0);
    assert_eq!(r.vm.transport().position, 3600.0, "clamped to the length");
    assert!(r.engine.has("seek 3600"), "{:?}", r.engine.calls());
}

// ------------------------------------------------------------------ place 8

#[test]
fn p08_a_stream_torn_down_mid_title_is_rebuilt_at_the_same_position() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.picture(101.0, 500.0, 3600.0);
    r.run(101.0, 103.0, 500.0);
    let _ = r.vm.take_effects();
    r.vm.send(PlayerIntent::StreamTornDown, 103.0);
    let effects = r.vm.take_effects();
    let rebuilt: Vec<_> = effects
        .iter()
        .filter_map(|e| match e {
            PlayerEffect::StreamRebuilt {
                position,
                paused,
                reason,
            } => Some((*position, *paused, reason.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(rebuilt.len(), 1, "{effects:?}");
    assert!((rebuilt[0].0 - 502.0).abs() < 1.5, "{rebuilt:?}");
    assert!(!rebuilt[0].1);
    assert_eq!(rebuilt[0].2, "Strom abgerissen, Versuch 1");
    assert!(
        r.engine
            .calls()
            .iter()
            .filter(|c| c.starts_with("load "))
            .count()
            >= 2,
        "the engine got a second load: {:?}",
        r.engine.calls()
    );
}

#[test]
fn p08_a_stream_torn_down_near_the_end_is_not_rebuilt() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.picture(101.0, 3595.0, 3600.0);
    let _ = r.vm.take_effects();
    r.vm.send(PlayerIntent::StreamTornDown, 102.0);
    assert!(
        !r.vm
            .take_effects()
            .iter()
            .any(|e| matches!(e, PlayerEffect::StreamRebuilt { .. }))
    );
}

// ------------------------------------------------------------------ place 9

#[test]
fn p09_sleep_at_the_end_of_the_episode_holds_the_hand_over_and_pauses_at_the_deadline() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.vm.set_sections(vec![Segment::new(Art::Credits, 3500.0, 3600.0)]);
    r.picture(101.0, 3590.0, 3600.0);
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    r.vm.send(PlayerIntent::SleepEndOfEpisode, 101.5);
    r.run(101.5, 113.0, 3590.0);
    assert_eq!(
        r.vm.transport().hint.as_deref(),
        Some("Schlafzeit abgelaufen.")
    );
    r.run(113.0, 125.0, 3601.0);
    assert!(
        r.engine.has("pause"),
        "the deadline paused the engine: {:?}",
        r.engine.calls()
    );
    assert!(started(&r).is_empty(), "no episode handed over");
}

#[test]
fn p09_a_new_sleep_choice_clears_the_end_of_episode_hold() {
    let r = rig_with(0.0, true, PlayerPrefs::default());
    r.picture(101.0, 3590.0, 3600.0);
    r.vm.display_tick(101.25);
    r.vm.tick(101.5);
    r.vm.send(PlayerIntent::SleepEndOfEpisode, 101.5);
    r.vm.send(PlayerIntent::Sleep(None), 101.5);
    r.run(101.5, 140.0, 3590.0);
    assert!(!started(&r).is_empty(), "without the hold the end advances");
}

// ----------------------------------------------------------------- place 10

#[test]
fn p10_the_player_reports_start_once_progress_every_ten_seconds_and_stop_with_the_position() {
    let r = rig_with(0.0, false, PlayerPrefs::default());
    r.picture(101.0, 5.0, 3600.0);
    r.run(101.0, 141.0, 5.0);
    r.vm.send(PlayerIntent::Close, 141.0);
    let msgs = r.reports.0.lock().unwrap().clone();
    let kinds: Vec<_> = msgs.iter().map(|m| m.kind).collect();
    assert_eq!(kinds.iter().filter(|k| **k == ReportKind::Start).count(), 1);
    assert_eq!(kinds.first(), Some(&ReportKind::Start));
    assert_eq!(kinds.last(), Some(&ReportKind::Stop));
    let progress = kinds
        .iter()
        .filter(|k| matches!(k, ReportKind::Progress { .. }))
        .count();
    assert!(
        (3..=5).contains(&progress),
        "about one per 10 s over 40 s: {kinds:?}"
    );
    assert!(msgs.iter().all(|m| m.item_id == "ep1"));
    assert!(msgs.iter().all(|m| m.runtime_ms == Some(3_600_000)));
    assert!(
        msgs.iter()
            .all(|m| m.plan.play_session_id.as_deref() == Some("s1"))
    );
    let stop = msgs.last().unwrap();
    assert!((stop.seconds - 45.0).abs() < 1.5, "{}", stop.seconds);
    // Progress advances with the clock.
    let secs: Vec<f64> = msgs.iter().map(|m| m.seconds).collect();
    assert!(secs.windows(2).all(|w| w[0] <= w[1]), "{secs:?}");
}

struct Inline;
impl Spawner for Inline {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        futures_executor::block_on(task);
    }
}
struct Fixed;
impl Clock for Fixed {
    fn now(&self) -> f64 {
        42.0
    }
}
#[derive(Default)]
struct Kept;
impl PendingSink for Kept {
    fn record(&self, _report: PendingReport) {}
}

fn message(kind: ReportKind, seconds: f64) -> ReportMessage {
    ReportMessage {
        live_stream_id: None,
        kind,
        item_id: "ep1".into(),
        plan: ReportPlan {
            play_session_id: Some("s1".into()),
            media_source_id: Some("m1".into()),
            method: PlayMethod::DirectPlay,
        },
        seconds,
        tracks: swiftly_jellyfin::TrackIndices {
            audio: Some(1),
            subtitle: Some(-1),
        },
        runtime_ms: Some(3_600_000),
    }
}

fn body(r: &HttpRequest) -> serde_json::Value {
    serde_json::from_slice(r.body.as_ref().expect("a body")).unwrap()
}

/// The Jellyfin wire: paths and the whole JSON body of Start, Progress (playing and paused) and Stopped.
#[test]
fn p10_jellyfin_bodies_carry_position_ticks_and_no_live_fields() {
    let mock = Arc::new(MockTransport::new());
    let config = swiftly_jellyfin::ClientConfig::new("dev", "Test", "1.0");
    let c = swiftly_jellyfin::JellyfinClient::new(
        Shared(mock.clone()),
        "https://tv.example.test",
        config,
    )
    .unwrap();
    c.set_session(Some(swiftly_jellyfin::Session {
        access_token: "T".into(),
        user_id: "u".into(),
        user_name: String::new(),
        server_url: "https://tv.example.test".into(),
        kind: swiftly_jellyfin::ServerKind::Jellyfin,
    }));
    let reporter = ClientReporter::new(
        Arc::new(c),
        "acc",
        Arc::new(Inline),
        Arc::new(Fixed),
        Arc::new(Kept),
    );
    reporter.report(message(ReportKind::Start, 0.0));
    reporter.report(message(ReportKind::Progress { paused: false }, 10.0));
    reporter.report(message(ReportKind::Progress { paused: true }, 20.5));
    reporter.report(message(ReportKind::Stop, 30.0));
    let reqs = mock.requests();
    let mut text = String::new();
    for r in &reqs {
        let b = if r.body.is_some() {
            body(r).to_string()
        } else {
            String::new()
        };
        text.push_str(&format!("{:?} {} {}\n", r.method, r.url.path(), b));
    }
    let ticks: Vec<i64> = reqs
        .iter()
        .filter(|r| r.url.path().starts_with("/Sessions/Playing"))
        .map(|r| body(r)["PositionTicks"].as_i64().unwrap())
        .collect();
    assert_eq!(ticks, vec![0, 100_000_000, 205_000_000, 300_000_000]);
    assert!(!text.contains("LiveStreamId"), "{text}");
    snapshot("jellyfin_report_bodies.txt", &text);
}

/// The Plex wire: one timeline POST per report with state, time, ratingKey and the title's duration.
#[test]
fn p10_plex_timeline_reports_carry_time_state_and_duration_and_no_live_fields() {
    let mock = Arc::new(MockTransport::new());
    let identity = swiftly_plex::PlexIdentity::new("client-1", "1.0", "macOS", "Mac", "Test");
    let client = Arc::new(swiftly_plex::PlexClient::new(
        "https://plex.example.test".parse().unwrap(),
        "TOKEN",
        identity,
        Arc::new(Shared(mock.clone())),
    ));
    let reporter = PlexReporter::new(
        client,
        "acc",
        None,
        Arc::new(Inline),
        Arc::new(Fixed),
        Arc::new(Kept),
    );
    reporter.report(message(ReportKind::Start, 0.0));
    reporter.report(message(ReportKind::Progress { paused: false }, 10.0));
    reporter.report(message(ReportKind::Progress { paused: true }, 20.5));
    reporter.report(message(ReportKind::Stop, 30.0));
    let reqs = mock.requests();
    let mut text = String::new();
    for r in &reqs {
        let mut q: Vec<String> = r
            .url
            .query_pairs()
            .filter(|(k, _)| !k.to_lowercase().contains("token"))
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        q.sort();
        text.push_str(&format!(
            "{:?} {} {}\n",
            r.method,
            r.url.path(),
            q.join("&")
        ));
    }
    assert_eq!(reqs.len(), 4);
    assert!(reqs.iter().all(|r| r.url.path() == "/:/timeline"));
    assert!(!text.to_lowercase().contains("live"), "{text}");
    snapshot("plex_report_timelines.txt", &text);
}

// ----------------------------------------------------------------- place 11

#[test]
fn p11_the_resume_point_is_the_first_load_position_and_shows_from_the_first_frame() {
    let r = rig_with(80.0, false, PlayerPrefs::default());
    assert_eq!(r.vm.transport().position, 80.0);
    let loads: Vec<_> = r
        .engine
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("load "))
        .collect();
    assert_eq!(loads, vec!["load Some(80.0)".to_owned()]);
    let fresh = rig_with(0.0, false, PlayerPrefs::default());
    let loads: Vec<_> = fresh
        .engine
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("load "))
        .collect();
    assert_eq!(loads.len(), 1, "{loads:?}");
    assert_eq!(fresh.vm.transport().position, 0.0);
}
