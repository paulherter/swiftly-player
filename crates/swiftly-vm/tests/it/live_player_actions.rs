//! The two actions of the live player capsule: "Einstellungen" (the options menu of a channel) and
//! "Übergeben an …" (handing a channel to another device). A film keeps its menus (`vod_unchanged`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::vod_rig as rig;

use rig::{Rig, rig_of, spec};
use swiftly_livetv::{ChannelId, SeekInfo, TuneRef};
use swiftly_support::subtitle::SubtitleLook;
use swiftly_vm::{
    HandoffInput, LiveHandoffEffect, LiveHandoffEvent, LiveHandoffSource, LiveHandoffState,
    LiveInfo, MenuInputs, Playback, PlayerPrefs, Words, live_handoff_next,
};

fn live_rig() -> Rig {
    let mut s = spec(0.0, false);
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

fn inputs() -> MenuInputs {
    MenuInputs {
        decimal_separator: ",".to_owned(),
        tech_badge: false,
        group: None,
        look: SubtitleLook::STANDARD,
        seasons: vec![],
        shown_season: None,
        handoff: HandoffInput::Loading,
        airplay: false,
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
    assert_eq!(
        titles(&live),
        vec![key("Schlafzeit"), key("Bild"), key("Qualität")]
    );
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
