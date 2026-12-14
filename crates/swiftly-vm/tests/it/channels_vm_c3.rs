//! Channel list completeness (C3): sort order, favourite request ids, offline and back online,
//! program cards, program search.

#![allow(clippy::unwrap_used)]

use swiftly_livetv::groups::ChannelSort;
use swiftly_livetv::{Channel, ChannelId, GuideFailure, NowNext, Program, TuneRef, UtcMs};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsState, Effect, FavouriteMode, ListView, Msg,
    reduce,
};

const NOW: UtcMs = 1_000_000_000_000;
const MIN: i64 = 60_000;

fn id(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}

fn channel(id: &str, number: &str, name: &str) -> Channel {
    Channel::new(
        id,
        number,
        name,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    )
}

fn step(s: &mut ChannelsState, msg: Msg) -> Vec<Effect> {
    let (next, effects) = reduce(s.clone(), msg);
    *s = next;
    effects
}

fn send(s: &mut ChannelsState, i: Do) -> Vec<Effect> {
    step(s, Msg::Intent(i))
}

fn apply(s: &mut ChannelsState, i: In) -> Vec<Effect> {
    step(s, Msg::Input(i))
}

fn ids(s: &ChannelsState) -> Vec<String> {
    s.rows(0, 100).into_iter().map(|r| r.channel.id.0).collect()
}

fn loaded(list: Vec<Channel>) -> ChannelsState {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(&mut s, In::Loaded(list));
    s
}

fn mixed() -> Vec<Channel> {
    vec![
        channel("n", "", "No Number"),
        channel("b", "2", "bravo"),
        channel("a2", "2", "Alpha"),
        channel("a1", "2", "Alpha"),
        channel("z", "10", "Zulu"),
        channel("c", "1", "Charlie"),
    ]
}

#[test]
fn number_sort_is_stable_ties_by_name_then_id_and_numberless_last() {
    let mut s = loaded(mixed());
    assert_eq!(ids(&s), ["c", "a1", "a2", "b", "z", "n"]);
    send(&mut s, Do::Sort(ChannelSort::Number));
    assert_eq!(ids(&s), ["c", "a1", "a2", "b", "z", "n"]);
}

#[test]
fn name_sort_ignores_case_and_ties_by_id() {
    let mut s = loaded(mixed());
    let fx = send(&mut s, Do::Sort(ChannelSort::Name));
    assert_eq!(fx, vec![Effect::SaveSort(ChannelSort::Name)]);
    assert_eq!(ids(&s), ["a1", "a2", "b", "c", "n", "z"]);
}

#[test]
fn recent_sort_puts_the_last_tuned_first_then_by_name() {
    let mut s = loaded(mixed());
    apply(&mut s, In::Tuned(id("z")));
    apply(&mut s, In::Tuned(id("c")));
    apply(&mut s, In::Tuned(id("z")));
    send(&mut s, Do::Sort(ChannelSort::Recent));
    assert_eq!(ids(&s), ["z", "c", "a1", "a2", "b", "n"]);
}

#[test]
fn favourites_stay_first_in_every_sort() {
    let mut s = loaded(mixed());
    send(&mut s, Do::ToggleFavourite(id("z")));
    for sort in [ChannelSort::Number, ChannelSort::Name, ChannelSort::Recent] {
        send(&mut s, Do::Sort(sort));
        assert_eq!(ids(&s)[0], "z", "{sort:?}");
    }
}

#[test]
fn sort_keys_round_trip_and_unknown_means_number() {
    for sort in [ChannelSort::Number, ChannelSort::Name, ChannelSort::Recent] {
        assert_eq!(ChannelSort::from_key(sort.key()), sort);
    }
    assert_eq!(ChannelSort::from_key("nummer"), ChannelSort::Number);
    assert_eq!(ChannelSort::from_key("zuletzt"), ChannelSort::Recent);
    assert_eq!(ChannelSort::from_key("???"), ChannelSort::Number);
}

fn server_state() -> ChannelsState {
    let mut s = ChannelsState::new(FavouriteMode::Server);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(&mut s, In::Loaded(mixed()));
    s
}

fn request_of(fx: &[Effect]) -> u64 {
    let writes: Vec<u64> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SetServerFavourite { request, .. } => Some(*request),
            _ => None,
        })
        .collect();
    match writes[..] {
        [r] => r,
        _ => panic!("expected one favourite write, got {fx:?}"),
    }
}

fn is_fav(s: &ChannelsState, c: &str) -> bool {
    s.rows(0, 100)
        .iter()
        .any(|r| r.channel.id == id(c) && r.channel.favourite)
}

// Adjusted for r12's design (one request in flight per channel): a second toggle while the first
// is unanswered is queued, so the second write is sent after the first one's answer.
#[test]
fn every_favourite_write_has_its_own_request_id() {
    let mut s = server_state();
    let a = request_of(&send(&mut s, Do::ToggleFavourite(id("z"))));
    let queued = send(&mut s, Do::ToggleFavourite(id("z")));
    assert!(
        queued.is_empty(),
        "queued behind the write in flight: {queued:?}"
    );
    let b = request_of(&apply(&mut s, In::FavouriteConfirmed(id("z"), a)));
    assert_ne!(a, b);
}

#[test]
fn a_stale_answer_of_an_older_request_is_ignored() {
    let mut s = server_state();
    let first = request_of(&send(&mut s, Do::ToggleFavourite(id("z"))));
    send(&mut s, Do::ToggleFavourite(id("z")));
    // On is confirmed; off is sent as the second request.
    let second = request_of(&apply(&mut s, In::FavouriteConfirmed(id("z"), first)));
    assert!(!is_fav(&s, "z"), "the flag shows the newest wish (off)");
    // A late, repeated refusal of the first request must not touch the second.
    let fx = apply(&mut s, In::FavouriteRejected(id("z"), first));
    assert!(fx.is_empty(), "{fx:?}");
    assert!(!is_fav(&s, "z"), "still off");
    // The answer of the request in flight counts and goes back to the confirmed value (on).
    let fx = apply(&mut s, In::FavouriteRejected(id("z"), second));
    assert_eq!(fx, vec![Effect::FavouriteRolledBack(id("z"))]);
    assert!(is_fav(&s, "z"));
}

#[test]
fn an_answer_for_a_request_that_never_existed_is_ignored() {
    let mut s = server_state();
    let r = request_of(&send(&mut s, Do::ToggleFavourite(id("z"))));
    assert!(apply(&mut s, In::FavouriteRejected(id("z"), r + 7)).is_empty());
    assert!(is_fav(&s, "z"), "the write in flight is untouched");
    apply(&mut s, In::FavouriteConfirmed(id("z"), r));
    assert!(is_fav(&s, "z"));
}

#[test]
fn an_accepted_write_cannot_be_refused_afterwards() {
    let mut s = server_state();
    let r = request_of(&send(&mut s, Do::ToggleFavourite(id("z"))));
    apply(&mut s, In::FavouriteConfirmed(id("z"), r));
    apply(&mut s, In::FavouriteRejected(id("z"), r));
    assert!(is_fav(&s, "z"));
}

fn offline_with_rows() -> ChannelsState {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(&mut s, In::Cached(mixed()));
    apply(&mut s, In::Clock(NOW + 5 * MIN));
    apply(&mut s, In::LoadFailed(GuideFailure::Offline));
    s
}

#[test]
fn offline_with_a_cache_keeps_the_rows_and_says_since_when() {
    let s = offline_with_rows();
    assert_eq!(
        s.view(),
        ListView::Offline {
            since: NOW + 5 * MIN
        }
    );
    assert_eq!(ids(&s).len(), 6, "rows stay");
    assert_eq!(s.banner().as_deref(), Some("Kein Netz"));
}

#[test]
fn other_failures_with_a_cache_stay_stale() {
    let mut s = offline_with_rows();
    apply(&mut s, In::LoadFailed(GuideFailure::Server));
    assert_eq!(s.view(), ListView::Stale(GuideFailure::Server));
}

#[test]
fn the_next_load_says_back_online_once_then_rows() {
    let mut s = offline_with_rows();
    send(&mut s, Do::Refresh);
    let fx = apply(&mut s, In::Loaded(mixed()));
    assert_eq!(s.view(), ListView::BackOnline);
    assert_eq!(s.banner().as_deref(), Some("Wieder online."));
    let until = fx
        .iter()
        .find_map(|e| match e {
            Effect::WakeAt(t) => Some(*t),
            _ => None,
        })
        .expect("a wake-up to take the notice away");
    apply(&mut s, In::Clock(until));
    assert_eq!(s.view(), ListView::Rows);
    assert_eq!(s.banner(), None);
    // A later load does not announce it again.
    send(&mut s, Do::Refresh);
    apply(&mut s, In::Loaded(mixed()));
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn offline_without_a_cache_is_still_a_failure() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::LoadFailed(GuideFailure::Offline));
    assert_eq!(s.view(), ListView::Failed(GuideFailure::Offline));
}

fn programs_state() -> ChannelsState {
    let mut s = loaded(vec![
        channel("1", "1", "Erstes"),
        channel("2", "2", "Zweites"),
        channel("3", "3", "Drittes"),
        channel("4", "4", "Viertes"),
    ]);
    let mut tatort = Program::new("p1", "1", NOW - 10 * MIN, NOW + 50 * MIN, "Tatort");
    tatort.episode_title = Some("Der stille Gast".to_owned());
    tatort.season = Some(1);
    tatort.episode = Some(2);
    tatort.is_premiere = true;
    tatort.is_hd = true;
    tatort.rating = Some("FSK 12".to_owned());
    let later = Program::new("p2", "2", NOW + 20 * MIN, NOW + 80 * MIN, "Tatort Spezial");
    let other = Program::new("p3", "3", NOW - 5 * MIN, NOW + 25 * MIN, "Nachrichten");
    let tat_episode = {
        let mut p = Program::new("p4", "3", NOW + 25 * MIN, NOW + 85 * MIN, "Krimi am Abend");
        p.episode_title = Some("Tatsachen".to_owned());
        p
    };
    let hidden_tat = Program::new("p5", "4", NOW - 5 * MIN, NOW + 25 * MIN, "Tatort Archiv");
    for (ch, now, next) in [
        ("1", Some(tatort), None),
        ("2", None, Some(later)),
        ("3", Some(other), Some(tat_episode)),
        ("4", Some(hidden_tat), None),
    ] {
        apply(
            &mut s,
            In::NowNext(vec![NowNext {
                channel: id(ch),
                now,
                next,
                progress: None,
                at: NOW,
            }]),
        );
    }
    send(&mut s, Do::Hide(id("4"), true));
    s
}

#[test]
fn the_program_card_carries_episode_label_flags_and_rating() {
    let s = programs_state();
    let card = s.rows(0, 1)[0].now.clone().unwrap();
    assert_eq!(card.title, "Tatort");
    assert_eq!(card.episode_title.as_deref(), Some("Der stille Gast"));
    assert_eq!(card.episode_label.as_deref(), Some("S1 · F2"));
    assert_eq!(card.flags, ["Neu", "HD"]);
    assert_eq!(card.rating.as_deref(), Some("FSK 12"));
    let plain = s.rows(2, 1)[0].now.clone().unwrap();
    assert_eq!(plain.episode_title, None);
    assert_eq!(plain.episode_label, None);
    assert!(plain.flags.is_empty());
}

#[test]
fn program_search_splits_airing_and_later_and_skips_hidden_channels() {
    let mut s = programs_state();
    send(&mut s, Do::Search("Tat".to_owned()));
    let hits = s.search_hits();
    assert!(hits.channels.is_empty(), "no channel is named Tat");
    let airing: Vec<_> = hits
        .airing
        .iter()
        .map(|h| h.program.title.as_str())
        .collect();
    let later: Vec<_> = hits
        .later
        .iter()
        .map(|h| h.program.title.as_str())
        .collect();
    assert_eq!(
        airing,
        ["Tatort"],
        "the hidden channel's Tatort is not found"
    );
    assert_eq!(
        later,
        ["Tatort Spezial", "Krimi am Abend"],
        "by start, episode titles count"
    );
    assert_eq!(hits.airing[0].channel, id("1"));
}

#[test]
fn program_search_folds_case_and_finds_nothing_for_nothing() {
    let mut s = programs_state();
    send(&mut s, Do::Search("  NACHRICHT ".to_owned()));
    assert_eq!(s.search_hits().airing.len(), 1);
    send(&mut s, Do::Search("zzz".to_owned()));
    let hits = s.search_hits();
    assert!(hits.channels.is_empty() && hits.airing.is_empty() && hits.later.is_empty());
    send(&mut s, Do::Search(String::new()));
    assert!(s.search_hits().airing.is_empty());
}

#[allow(dead_code)]
fn unused(_: ListView, _: GuideFailure, _: NowNext, _: Program) {
    let _ = MIN;
}

#[test]
fn every_failure_kind_has_its_own_core_text() {
    use swiftly_l10n::{Locale, Translator};
    use swiftly_vm::channels_vm::failure_text;
    let de = Translator::new(Locale::parse("de"));
    let en = Translator::new(Locale::parse("en"));
    let kinds = [
        (
            GuideFailure::Offline,
            "Live TV ist gerade nicht erreichbar.",
        ),
        (
            GuideFailure::Server,
            "Der Server hat einen Fehler gemeldet.",
        ),
        (
            GuideFailure::Unreadable,
            "Die Antwort des Servers war unverständlich.",
        ),
        (GuideFailure::NoLiveTv, "Dieser Server hat kein Live TV."),
        (GuideFailure::NeedsPremiere, "Live TV braucht Emby Premiere"),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (kind, text) in kinds {
        assert_eq!(failure_text(&de, kind), text);
        assert!(
            seen.insert(failure_text(&en, kind)),
            "{kind:?} shares its English text"
        );
    }
}
