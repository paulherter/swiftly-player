//! The two actions of the live player capsule: "Einstellungen" (the options menu of a channel) and
//! "Übergeben an …" (handing a channel to another device). A film keeps its menus (`vod_unchanged`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use rig::{Rig, rig_of, spec};
use swiftly_jellyfin::PlayMethod;
use swiftly_livetv::{ChannelId, SeekInfo, TuneRef};
use swiftly_model::MediaStream;
use swiftly_playback::engine::{EngineEvent, EngineState, EngineTrack};
use swiftly_support::subtitle::SubtitleLook;
use swiftly_vm::{
    HandoffInput, LiveHandoffEffect, LiveHandoffEvent, LiveHandoffSource, LiveHandoffState,
    LiveInfo, MenuAction, MenuInputs, MenuLevel, Playback, PlayerEffect, PlayerIntent, PlayerPrefs,
    PlayerStage, ReportKind, Words, live_handoff_next,
};

fn channel_spec() -> swiftly_vm::PlayerSpec {
    let mut s = spec(0.0, false);
    s.playback = Playback::Live(LiveInfo {
        live_stream_id: None,
        channel: ChannelId("ch1".into()),
        handle_gen: 1,
        seek: SeekInfo::Window { seconds: 1800 },
        dvr_seconds: 1800,
    });
    s.request.runtime = 0.0;
    s
}

fn live_rig() -> Rig {
    rig_of(channel_spec(), PlayerPrefs::default())
}

fn inputs() -> MenuInputs {
    MenuInputs {
        language: "de".to_owned(),
        tech_badge: false,
        group: None,
        look: SubtitleLook::STANDARD,
        seasons: vec![],
        shown_season: None,
        handoff: HandoffInput::Loading,
        system: swiftly_vm::MenuSystem::Android,
    }
}

fn titles(m: &swiftly_vm::PlayerMenus) -> Vec<Words> {
    m.options.rows.iter().map(|r| r.title.clone()).collect()
}

#[test]
fn a_channel_offers_only_the_settings_that_make_sense_live() {
    let live = live_rig().vm.menus(&inputs());
    let film = rig_of(spec(0.0, false), PlayerPrefs::default())
        .vm
        .menus(&inputs());
    let key = |t: &'static str| Words::Key(t);
    // No quality either: the stream of a channel never follows it, and the choice is the stored one of films.
    assert_eq!(titles(&live), vec![key("Schlafzeit"), key("Bild")]);
    assert!(titles(&film).contains(&key("Qualität")));
    assert!(
        titles(&film).contains(&key("Geschwindigkeit"))
            && titles(&film).contains(&key("Gemeinsam schauen")),
        "a film keeps speed and watch-together"
    );
    // No "end of this episode" for a channel; the footer stays.
    assert!(
        live.sleep
            .choices
            .iter()
            .all(|c| c.label != key("Ende dieser Folge"))
    );
    assert_eq!(live.options.footer.len(), 2);
    // Subtitles cannot be searched online for a channel.
    assert!(live.tracks.subtitles.search.is_none());
    assert!(film.tracks.subtitles.search.is_some());
}

/// F-120: the account's right decides, for the film and for the player that carries the overlay's switch.
#[test]
fn a_film_of_an_account_that_may_not_convert_has_no_quality_row() {
    let rows = |convert_allowed: bool| {
        let prefs = PlayerPrefs {
            convert_allowed,
            ..PlayerPrefs::default()
        };
        rig_of(spec(0.0, false), prefs).vm.menus(&inputs())
    };
    let quality = Words::Key("Qualität");
    assert!(titles(&rows(true)).contains(&quality));
    let film = rows(false);
    assert!(!titles(&film).contains(&quality));
    let page = film.with_badge_page();
    assert!(!titles(&page).contains(&quality));
    assert!(titles(&page).contains(&Words::Key("Technikschild")));
}

#[test]
fn a_channel_keeps_the_page_of_the_technical_overlay_where_the_player_has_it() {
    let key = |t: &'static str| Words::Key(t);
    let r = live_rig();
    for (on, value) in [(true, "An"), (false, "Aus")] {
        let menus = r.vm.menus(&MenuInputs {
            tech_badge: on,
            ..inputs()
        });
        let page = menus.with_badge_page();
        assert_eq!(
            titles(&page),
            vec![key("Schlafzeit"), key("Bild"), key("Technikschild")]
        );
        let row = page.options.rows.last().unwrap();
        assert_eq!(row.value, key(value));
        assert_eq!(row.action, MenuAction::Open(MenuLevel::Quality));
        // The switch alone, and it turns the overlay the other way; no quality to choose.
        assert_eq!(page.quality.title, key("Technikschild"));
        assert!(!page.quality.offered && page.quality.bitrates.is_empty());
        assert_eq!(page.quality.badge_action, MenuAction::TechBadge(!on));
    }
    // A film has its quality page already.
    let film = rig_of(spec(0.0, false), PlayerPrefs::default())
        .vm
        .menus(&inputs());
    assert_eq!(film.clone().with_badge_page(), film);
}

/// A channel with its picture up; `spec` is changed by `change` before the start.
fn running_channel(change: impl FnOnce(&mut swiftly_vm::PlayerSpec)) -> Rig {
    let mut s = channel_spec();
    change(&mut s);
    let r = rig_of(s, PlayerPrefs::default());
    r.vm.engine_event(EngineEvent::LoadFinished { attempt: 1 }, 101.0);
    r.vm.engine_event(EngineEvent::State(EngineState::Playing), 101.0);
    r.vm.engine_event(EngineEvent::FirstFrame, 101.0);
    let window = EngineEvent::Live {
        start: 0.0,
        end: 120.0,
        position: 118.0,
        behind: 2.0,
    };
    r.vm.engine_event(window, 101.0);
    r.vm.tick(101.5);
    assert_eq!(r.vm.stage(), PlayerStage::Playing, "the picture is up");
    r.vm.take_effects();
    r
}

/// The stream still runs: no stop to the engine or the server, nothing asked of the host.
fn assert_untouched(r: &Rig, what: &str) {
    assert!(
        !r.engine.calls().iter().any(|c| c.starts_with("stop")),
        "{what}: the engine was stopped"
    );
    assert!(
        !r.reports.kinds().contains(&ReportKind::Stop),
        "{what}: the end was reported"
    );
}

#[test]
fn a_quality_choice_never_ends_a_channel_nor_changes_the_setting_of_films() {
    for choice in [Some(8), Some(0), None] {
        let r = running_channel(|_| {});
        assert_eq!(r.vm.controls().quality, None, "no quality to offer");
        r.vm.send(PlayerIntent::Quality(choice), 103.0);
        // `QualityChosen` is what a host stores.
        assert_eq!(r.vm.take_effects(), vec![], "{choice:?}");
        assert_untouched(&r, "quality");
    }
}

/// A transcoded channel whose server lists the bitmap subtitle 3.
fn transcoded_channel() -> Rig {
    running_channel(|s| {
        s.plan.method = PlayMethod::Transcode;
        s.request.url = "https://tv.example.test/videos/ch1/master.m3u8?VideoCodec=h264&TranscodeReasons=VideoCodecNotSupported".into();
        for m in &mut s.request.streams {
            if m.index == Some(3) {
                m.codec = Some("dvb_subtitle".into());
            }
        }
    })
}

/// The engine's own track list, as it arrives while the stream runs.
fn engine_lists(r: &Rig, subtitles: &[i64], now: f64) {
    let track = |id: i64, codec: &str| EngineTrack {
        id,
        codec: codec.into(),
        language: None,
        name: String::new(),
        channels: 2,
        is_default: false,
        is_forced: false,
    };
    r.vm.engine_event(
        EngineEvent::Tracks {
            audio: vec![track(1, "ac3"), track(2, "eac3")],
            subtitles: subtitles
                .iter()
                .map(|i| track(*i, "dvb_subtitle"))
                .collect(),
            active_audio: Some(1),
            active_subtitle: None,
        },
        now,
    );
}

/// Nothing asked of the host that no live host answers, and the picture is not behind a loading screen.
fn assert_runs_on(r: &Rig, what: &str) {
    let effects = r.vm.take_effects();
    assert!(
        !effects.iter().any(|e| matches!(
            e,
            PlayerEffect::ReloadForSubtitle { .. }
                | PlayerEffect::StartEpisode { .. }
                | PlayerEffect::HandOver { .. }
        )),
        "{what}: {effects:?}"
    );
    assert_untouched(r, what);
    assert_eq!(r.vm.stage(), PlayerStage::Playing, "{what}");
}

#[test]
fn a_subtitle_on_a_transcoded_channel_goes_to_the_engine() {
    // The same choice on a film asks for a new plan (`player_vm`); for a channel nobody answers that.
    let r = transcoded_channel();
    engine_lists(&r, &[3], 102.0);
    r.vm.send(PlayerIntent::SelectSubtitle(3), 103.0);
    assert_runs_on(&r, "subtitle");
    assert!(r.engine.has("subtitle 3"), "{:?}", r.engine.calls());
}

#[test]
fn a_subtitle_the_engine_lacks_leaves_the_channel_running_and_comes_with_a_later_list() {
    let r = transcoded_channel();
    engine_lists(&r, &[], 102.0);
    r.vm.send(PlayerIntent::SelectSubtitle(3), 103.0);
    assert_runs_on(&r, "missing subtitle");
    assert!(!r.engine.has("subtitle 3"));
    engine_lists(&r, &[3], 104.0);
    assert!(r.engine.has("subtitle 3"), "{:?}", r.engine.calls());
}

/// A channel whose server counts the video as 0, so its first sound is 1; `server` = `(index, kind, language, codec)`.
fn numbered_channel(server: &[(i64, &str, &str, &str)], container: Option<i64>) -> Rig {
    running_channel(|s| {
        s.request.streams = server
            .iter()
            .enumerate()
            .map(|(place, (index, kind, language, codec))| MediaStream {
                index: Some(*index),
                container_index: container.map(|first| first + place as i64),
                type_: Some((*kind).into()),
                language: Some((*language).into()),
                codec: Some((*codec).into()),
                ..MediaStream::default()
            })
            .collect();
        s.audio_index = None;
    })
}

/// The engine's list under its own numbers, `(id, language, codec)`; the first sound plays.
fn engine_numbers(r: &Rig, audio: &[(i64, &str, &str)], subtitles: &[(i64, &str, &str)]) {
    let list = |l: &[(i64, &str, &str)]| {
        l.iter()
            .map(|(id, language, codec)| EngineTrack {
                id: *id,
                codec: (*codec).into(),
                language: Some((*language).into()).filter(|l: &String| !l.is_empty()),
                name: String::new(),
                channels: 2,
                is_default: false,
                is_forced: false,
            })
            .collect::<Vec<_>>()
    };
    r.vm.engine_event(
        EngineEvent::Tracks {
            audio: list(audio),
            subtitles: list(subtitles),
            active_audio: audio.first().map(|t| t.0),
            active_subtitle: None,
        },
        102.0,
    );
}

fn picked_audio(r: &Rig) -> Vec<i64> {
    r.vm.tracks()
        .audio
        .iter()
        .filter(|t| t.selected)
        .map(|t| t.index)
        .collect()
}

const SERVER: [(i64, &str, &str, &str); 4] = [
    (1, "Audio", "deu", "ac3"),
    (2, "Audio", "eng", "ac3"),
    (3, "Subtitle", "deu", "dvb_subtitle"),
    (4, "Subtitle", "eng", "dvb_subtitle"),
];

#[test]
fn menu_and_player_mean_the_same_track_of_a_channel() {
    // Per engine: what it counts for the two sounds and the two subtitles.
    type Numbers = [i64; 4];
    let engines: [(&str, Option<i64>, Numbers); 4] = [
        ("counts from 0 over all", None, [0, 1, 2, 3]),
        ("counts from 0 per kind", None, [0, 1, 0, 1]),
        ("numbers of its own", None, [10_000, 10_001, 10_000, 10_001]),
        ("counts as the server", None, [1, 2, 3, 4]),
    ];
    for (name, container, n) in engines {
        let r = numbered_channel(&SERVER, container);
        engine_numbers(
            &r,
            &[(n[0], "de", "ac3"), (n[1], "en", "ac3")],
            &[(n[2], "de", "dvbsub"), (n[3], "en", "dvbsub")],
        );
        assert_eq!(
            picked_audio(&r),
            vec![1],
            "{name}: the playing sound is marked"
        );
        r.vm.send(PlayerIntent::SelectAudio(2), 103.0);
        r.vm.send(PlayerIntent::SelectSubtitle(3), 103.0);
        assert!(
            r.engine.has(&format!("audio {}", n[1])),
            "{name}: {:?}",
            r.engine.calls()
        );
        assert!(
            r.engine.has(&format!("subtitle {}", n[2])),
            "{name}: {:?}",
            r.engine.calls()
        );
        assert_eq!(picked_audio(&r), vec![2], "{name}");
        r.vm.send(PlayerIntent::SelectAudio(1), 104.0);
        assert!(
            r.engine.has(&format!("audio {}", n[0])),
            "{name}: {:?}",
            r.engine.calls()
        );
        assert_runs_on(&r, name);
    }
}

#[test]
fn a_plex_channel_goes_by_the_place_in_the_file() {
    let server = SERVER.map(|(i, k, l, c)| (413_100 + i, k, l, c));
    let r = numbered_channel(&server, Some(1));
    engine_numbers(
        &r,
        &[(1, "deu", "ac3"), (2, "eng", "ac3")],
        &[(3, "deu", "dvb_subtitle"), (4, "eng", "dvb_subtitle")],
    );
    assert_eq!(picked_audio(&r), vec![413_101]);
    r.vm.send(PlayerIntent::SelectSubtitle(413_104), 103.0);
    assert!(r.engine.has("subtitle 4"), "{:?}", r.engine.calls());
}

#[test]
fn a_converted_or_shorter_list_never_picks_a_wrong_track() {
    // Converted: other codecs, no languages, as many tracks: the order decides.
    let r = numbered_channel(&SERVER, None);
    engine_numbers(&r, &[(10_000, "", "aac"), (10_001, "", "aac")], &[]);
    r.vm.send(PlayerIntent::SelectAudio(2), 103.0);
    assert!(r.engine.has("audio 10001"), "{:?}", r.engine.calls());
    // Only one sound came through and nothing says which: no pick is sent under a number that means something else.
    let r = numbered_channel(&SERVER, None);
    engine_numbers(&r, &[(1, "", "aac")], &[(10_000, "en", "dvbsub")]);
    r.vm.send(PlayerIntent::SelectAudio(1), 103.0);
    assert!(
        !r.engine.calls().iter().any(|c| c.starts_with("audio ")),
        "{:?}",
        r.engine.calls()
    );
    // The one subtitle is told by its language.
    r.vm.send(PlayerIntent::SelectSubtitle(4), 104.0);
    assert!(r.engine.has("subtitle 10000"), "{:?}", r.engine.calls());
}

fn choose(device: &str) -> LiveHandoffEvent {
    LiveHandoffEvent::Choose {
        channel_id: "ch1".into(),
        device_id: device.into(),
    }
}

#[test]
fn only_a_jellyfin_channel_can_be_handed_over() {
    use LiveHandoffState as S;
    let jf = TuneRef::Jellyfin {
        item_id: "x".into(),
    };
    let plex = TuneRef::Plex {
        dvr_key: "d".into(),
        channel_key: "c".into(),
    };
    assert_eq!(LiveHandoffSource::of(&jf), LiveHandoffSource::Jellyfin);
    assert_eq!(LiveHandoffSource::of(&plex), LiveHandoffSource::Plex);
    let tuned = |s| LiveHandoffEvent::Tuned(Some(s));
    assert_eq!(
        live_handoff_next(&S::Unavailable, tuned(LiveHandoffSource::Jellyfin)).0,
        S::Idle
    );
    assert_eq!(
        live_handoff_next(&S::Idle, tuned(LiveHandoffSource::Plex)).0,
        S::Unavailable
    );
    assert_eq!(
        live_handoff_next(&S::Idle, LiveHandoffEvent::Tuned(None)).0,
        S::Unavailable
    );
    // Nothing to choose while unavailable.
    assert_eq!(
        live_handoff_next(&S::Unavailable, choose("d1")),
        (S::Unavailable, None)
    );
}

#[test]
fn a_handoff_runs_one_device_at_a_time_and_ends_sent_or_failed() {
    use LiveHandoffState as S;
    let (s, e) = live_handoff_next(&S::Idle, choose("d1"));
    assert_eq!(
        s,
        S::Handing {
            device_id: "d1".into()
        }
    );
    assert_eq!(
        e,
        Some(LiveHandoffEffect::Deliver {
            channel_id: "ch1".into(),
            device_id: "d1".into()
        })
    );
    // A second press while one device takes over does nothing.
    assert_eq!(live_handoff_next(&s, choose("d2")), (s.clone(), None));
    // A channel change while handing does not end it.
    assert_eq!(
        live_handoff_next(
            &s,
            LiveHandoffEvent::Tuned(Some(LiveHandoffSource::Jellyfin))
        )
        .0,
        s
    );
    let (sent, _) = live_handoff_next(&s, LiveHandoffEvent::Delivered { name: "TV".into() });
    assert_eq!(sent, S::Sent { name: "TV".into() });
    let (failed, _) = live_handoff_next(
        &s,
        LiveHandoffEvent::Refused {
            reason: "weg".into(),
        },
    );
    assert_eq!(
        failed,
        S::Failed {
            reason: "weg".into()
        }
    );
    // An answer nobody waits for is ignored.
    assert_eq!(
        live_handoff_next(&S::Idle, LiveHandoffEvent::Delivered { name: "TV".into() }),
        (S::Idle, None)
    );
    // Dismiss and a new tune go back to Idle; a retry is possible from Failed.
    assert_eq!(
        live_handoff_next(&sent, LiveHandoffEvent::Dismiss).0,
        S::Idle
    );
    assert_eq!(
        live_handoff_next(
            &failed,
            LiveHandoffEvent::Tuned(Some(LiveHandoffSource::Jellyfin))
        )
        .0,
        S::Idle
    );
    assert!(matches!(
        live_handoff_next(&failed, choose("d1")).0,
        S::Handing { .. }
    ));
}

#[test]
fn the_handoff_state_feeds_the_menu_input() {
    use LiveHandoffState as S;
    let d = |id: &str| swiftly_vm::HandoffDevice {
        id: id.into(),
        name: id.into(),
        kind: swiftly_playback::takeover::DevicesKind::Tv,
        detail: None,
    };
    let devices = vec![d("a"), d("b")];
    assert_eq!(
        S::Idle.menu_input(devices.clone()),
        HandoffInput::Devices(devices.clone())
    );
    assert_eq!(
        S::Handing {
            device_id: "b".into()
        }
        .menu_input(devices.clone()),
        HandoffInput::Handing {
            devices,
            busy: "b".into()
        }
    );
}
