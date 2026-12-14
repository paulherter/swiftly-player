//! `channels_vm` lessons from the channel-list research: previous channel, number entry across
//! groups, sub-channels, reloads that change the lineup, in-flight favourite toggles, big lineups.

#![allow(clippy::unwrap_used)]

use swiftly_livetv::{Channel, ChannelId, NowNext, Program, TuneRef, UtcMs};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsState, Effect, FavouriteMode, ListView, Msg,
    reduce,
};

const NOW: UtcMs = 1_000_000_000_000;
const MIN: i64 = 60_000;

fn id(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}

fn channel(id: &str, number: &str, name: &str, groups: &[&str]) -> Channel {
    let mut c = Channel::new(
        id,
        number,
        name,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    );
    c.groups = groups.iter().map(|g| (*g).to_owned()).collect();
    c
}

fn lineup() -> Vec<Channel> {
    let mut hub = channel("20", "20", "Hidden Hub", &["news"]);
    hub.hidden = true;
    vec![
        channel("12", "12", "Delta Movies", &["movies", "tag:Cinema"]),
        channel("2", "2", "Beta Sports", &["sports"]),
        channel("1", "1", "Alpha News", &["news"]),
        hub,
        channel("3", "3", "Gamma Kids", &["kids"]),
    ]
}

fn ready(mode: FavouriteMode) -> ChannelsState {
    let mut s = ChannelsState::new(mode);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(&mut s, In::Loaded(lineup()));
    s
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

fn names(s: &ChannelsState) -> Vec<String> {
    s.rows(0, 10_000)
        .into_iter()
        .map(|r| r.channel.name)
        .collect()
}

fn program(ch: &str, title: &str, from: i64, to: i64) -> Program {
    Program::new(
        &format!("{ch}-{from}"),
        ch,
        NOW + from * MIN,
        NOW + to * MIN,
        title,
    )
}

fn now_next(ch: &str, now: Option<(&str, i64, i64)>, next: Option<(&str, i64, i64)>) -> NowNext {
    NowNext {
        channel: id(ch),
        now: now.map(|(t, a, b)| program(ch, t, a, b)),
        next: next.map(|(t, a, b)| program(ch, t, a, b)),
        progress: None,
        at: NOW,
    }
}

fn prev_name(s: &ChannelsState) -> Option<String> {
    s.prev_channel().map(|c| c.name)
}

fn last_name(s: &ChannelsState) -> Option<String> {
    s.last_channel().map(|c| c.name)
}

#[test]
fn previous_toggles_between_the_last_two_channels() {
    let mut s = ready(FavouriteMode::Local);
    apply(&mut s, In::Tuned(id("1")));
    apply(&mut s, In::Tuned(id("2")));
    assert_eq!(prev_name(&s).as_deref(), Some("Alpha News"));
    assert_eq!(
        send(&mut s, Do::PreviousChannel),
        vec![Effect::Tune(id("1"))]
    );
    apply(&mut s, In::Tuned(id("1")));
    assert_eq!(
        send(&mut s, Do::PreviousChannel),
        vec![Effect::Tune(id("2"))]
    );
    apply(&mut s, In::Tuned(id("2")));
    assert_eq!(
        send(&mut s, Do::PreviousChannel),
        vec![Effect::Tune(id("1"))]
    );
}

#[test]
fn retuning_the_same_channel_keeps_previous_and_none_is_a_no_op() {
    let mut s = ready(FavouriteMode::Local);
    assert!(
        send(&mut s, Do::PreviousChannel).is_empty(),
        "nothing tuned yet"
    );
    apply(&mut s, In::Tuned(id("1")));
    assert!(
        send(&mut s, Do::PreviousChannel).is_empty(),
        "only one channel so far"
    );
    assert_eq!(prev_name(&s), None);
    apply(&mut s, In::Tuned(id("2")));
    apply(&mut s, In::Tuned(id("2")));
    assert_eq!(
        prev_name(&s).as_deref(),
        Some("Alpha News"),
        "same channel again"
    );
    assert_eq!(last_name(&s).as_deref(), Some("Beta Sports"));
}

#[test]
fn previous_that_is_hidden_or_gone_is_none_and_does_nothing() {
    let mut s = ready(FavouriteMode::Local);
    apply(&mut s, In::Tuned(id("1")));
    apply(&mut s, In::Tuned(id("2")));
    send(&mut s, Do::Hide(id("1"), true));
    assert_eq!(prev_name(&s), None);
    assert!(send(&mut s, Do::PreviousChannel).is_empty());
    send(&mut s, Do::Hide(id("1"), false));
    assert_eq!(prev_name(&s).as_deref(), Some("Alpha News"));
    let mut without = lineup();
    without.retain(|c| c.id != id("1"));
    apply(&mut s, In::Loaded(without));
    assert_eq!(prev_name(&s), None, "vanished");
    assert!(send(&mut s, Do::PreviousChannel).is_empty());
}

#[test]
fn last_channel_follows_tuned_and_goes_when_hidden() {
    let mut s = ready(FavouriteMode::Local);
    assert_eq!(last_name(&s), None);
    apply(&mut s, In::Tuned(id("3")));
    assert_eq!(last_name(&s).as_deref(), Some("Gamma Kids"));
    send(&mut s, Do::Hide(id("3"), true));
    assert_eq!(last_name(&s), None);
}

#[test]
fn the_channel_now_playing_is_never_the_previous_one() {
    let mut s = ready(FavouriteMode::Local);
    for ch in ["1", "2", "2", "3", "1", "1", "2"] {
        apply(&mut s, In::Tuned(id(ch)));
        if let (Some(last), Some(prev)) = (s.last_channel(), s.prev_channel()) {
            assert_ne!(last.id, prev.id, "after tuning {ch}");
        }
    }
}

#[test]
fn a_typed_number_outside_the_group_is_found_and_switches_to_all() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("news".into()));
    send(&mut s, Do::Digit(2, NOW));
    assert_eq!(s.entry().candidate.unwrap().name, "Beta Sports");
    let fx = apply(&mut s, In::Clock(NOW + 1_500));
    assert_eq!(fx, vec![Effect::Tune(id("2"))]);
    assert_eq!(s.active_group(), "all");
}

#[test]
fn a_typed_number_that_matches_nothing_anywhere_is_no_such_channel() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("news".into()));
    send(&mut s, Do::Digit(9, NOW));
    send(&mut s, Do::Digit(9, NOW));
    let fx = apply(&mut s, In::Clock(NOW + 1_500));
    assert_eq!(fx, vec![Effect::NoSuchChannel("99".into())]);
    assert_eq!(s.active_group(), "news", "no switch without a match");
    // A hidden channel is no match either.
    send(&mut s, Do::Digit(2, NOW + 2_000));
    send(&mut s, Do::Digit(0, NOW + 2_000));
    let fx = apply(&mut s, In::Clock(NOW + 3_500));
    assert_eq!(fx, vec![Effect::NoSuchChannel("20".into())]);
}

#[test]
fn sub_channels_are_reachable_with_the_separator_key() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(
        &mut s,
        In::Loaded(vec![
            channel("a", "5", "Five", &[]),
            channel("b", "5.1", "Five One", &[]),
            channel("c", "51", "Fifty-one", &[]),
        ]),
    );
    send(&mut s, Do::Digit(5, NOW));
    send(&mut s, Do::Separator(NOW + 100));
    send(&mut s, Do::Digit(1, NOW + 200));
    assert_eq!(s.entry().digits, "5.1");
    let fx = apply(&mut s, In::Clock(NOW + 1_700));
    assert_eq!(fx, vec![Effect::Tune(id("b"))]);
}

#[test]
fn a_vanished_active_group_falls_back_to_all_after_a_reload() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("tag:Cinema".into()));
    assert_eq!(names(&s), vec!["Delta Movies"]);
    let mut without = lineup();
    without[0].groups = vec!["movies".into()];
    apply(&mut s, In::Loaded(without));
    assert_eq!(s.active_group(), "all");
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn a_reload_while_a_server_toggle_is_in_flight_does_not_flip_it_back() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    apply(&mut s, In::Loaded(lineup())); // the old server state lands first
    assert_eq!(names(&s)[0], "Beta Sports", "the pending toggle wins");
    apply(&mut s, In::FavouriteConfirmed(id("2"), 1));
    let mut fresh = lineup();
    fresh[1].favourite = false;
    apply(&mut s, In::Loaded(fresh));
    assert_eq!(
        names(&s)[0],
        "Alpha News",
        "after the answer the server wins again"
    );
}

#[test]
fn a_refused_toggle_after_a_reload_rolls_back_with_an_event() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    apply(&mut s, In::Loaded(lineup()));
    let fx = apply(&mut s, In::FavouriteRejected(id("2"), 1));
    assert_eq!(fx, vec![Effect::FavouriteRolledBack(id("2"))]);
    assert_eq!(names(&s)[0], "Alpha News");
    // A later reload is not held back by the finished toggle.
    let mut fresh = lineup();
    fresh[1].favourite = true;
    apply(&mut s, In::Loaded(fresh));
    assert_eq!(names(&s)[0], "Beta Sports");
}

#[test]
fn local_ids_of_vanished_channels_stay_and_return_with_the_channel() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::ToggleFavourite(id("3")));
    send(&mut s, Do::Hide(id("2"), true));
    let mut without = lineup();
    without.retain(|c| c.id != id("3") && c.id != id("2"));
    apply(&mut s, In::Loaded(without));
    assert!(
        !names(&s)
            .iter()
            .any(|n| n == "Gamma Kids" || n == "Beta Sports")
    );
    // Another toggle saves the vanished id too.
    let fx = send(&mut s, Do::ToggleFavourite(id("1")));
    assert_eq!(
        fx,
        vec![Effect::SaveLocalFavourites(vec![id("3"), id("1")])]
    );
    apply(&mut s, In::Loaded(lineup()));
    let rows = s.rows(0, 10);
    let gamma = rows
        .iter()
        .find(|r| r.channel.name == "Gamma Kids")
        .unwrap();
    assert!(gamma.channel.favourite);
    assert!(
        !names(&s).iter().any(|n| n == "Beta Sports"),
        "still hidden"
    );
}

#[test]
fn duplicate_ids_in_one_loaded_keep_the_first() {
    let mut s = ready(FavouriteMode::Local);
    let mut list = lineup();
    list.push(channel("1", "99", "Alpha Again", &[]));
    list.insert(0, channel("3", "50", "Gamma First", &[]));
    apply(&mut s, In::Loaded(list));
    let n = names(&s);
    assert_eq!(n.iter().filter(|x| x.starts_with("Alpha")).count(), 1);
    assert!(n.contains(&"Gamma First".to_owned()));
    assert!(!n.contains(&"Gamma Kids".to_owned()));
    assert!(!n.contains(&"Alpha Again".to_owned()));
}

#[test]
fn the_on_now_shelf_stops_at_the_limit() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    let list: Vec<Channel> = (1..=45)
        .map(|n| channel(&format!("c{n}"), &n.to_string(), &format!("Chan {n}"), &[]))
        .collect();
    apply(&mut s, In::Loaded(list));
    apply(
        &mut s,
        In::NowNext(
            (1..=45)
                .map(|n| now_next(&format!("c{n}"), Some(("Show", -5, 30)), None))
                .collect(),
        ),
    );
    let shelf = s.on_now();
    assert_eq!(shelf.len(), swiftly_vm::channels_vm::SHELF_LIMIT);
    assert_eq!(shelf[0].channel.name, "Chan 1");
}

#[test]
fn a_channel_without_a_logo_carries_its_fallback_tile() {
    let s = ready(FavouriteMode::Local);
    let row = &s.rows(0, 10)[0];
    assert!(row.channel.logo.is_none());
    let want = swiftly_livetv::LogoFallback::from_name("Alpha News");
    assert_eq!(row.channel.initials, want.initials);
    assert_eq!(row.channel.hue, want.hue);
}

#[test]
fn a_changed_logo_tag_reaches_the_card() {
    let mut s = ready(FavouriteMode::Local);
    let with_tag = |tag: &str| {
        let mut l = lineup();
        l[2].logo = Some(swiftly_livetv::ImageRef {
            path: "Items/1/Images/Primary".into(),
            tag: Some(tag.into()),
        });
        l
    };
    apply(&mut s, In::Loaded(with_tag("old")));
    let logo = s.rows(0, 1)[0].channel.logo.clone().unwrap();
    assert_eq!(logo.tag.as_deref(), Some("old"));
    apply(&mut s, In::Loaded(with_tag("new")));
    let logo = s.rows(0, 1)[0].channel.logo.clone().unwrap();
    assert_eq!(logo.tag.as_deref(), Some("new"));
}

#[test]
fn two_thousand_channels_group_search_lookup_and_window_under_two_seconds() {
    let started = std::time::Instant::now();
    let list: Vec<Channel> = (0..2_000)
        .rev()
        .map(|n| {
            let groups: &[&str] = match n % 4 {
                0 => &["news"],
                1 => &["sports"],
                2 => &["tag:Regional"],
                _ => &[],
            };
            channel(
                &format!("c{n}"),
                &n.to_string(),
                &format!("Channel {n}"),
                groups,
            )
        })
        .collect();
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    apply(&mut s, In::Loaded(list));
    assert_eq!(
        s.rows(0, 3)
            .iter()
            .map(|r| r.channel.number.as_str())
            .collect::<Vec<_>>(),
        ["0", "1", "2"]
    );
    assert_eq!(s.zap_order().len(), 2_000);
    send(&mut s, Do::Group("news".into()));
    assert_eq!(s.zap_order().len(), 500);
    send(&mut s, Do::Group("all".into()));
    send(&mut s, Do::Search("channel 1999".into()));
    assert_eq!(s.search_hits().channels.first(), Some(&1_999));
    send(&mut s, Do::Digit(1, NOW));
    send(&mut s, Do::Digit(9, NOW));
    send(&mut s, Do::Digit(9, NOW));
    send(&mut s, Do::Digit(9, NOW));
    assert_eq!(s.entry().candidate.unwrap().name, "Channel 1999");
    let fx = send(
        &mut s,
        Do::Window {
            first: 100,
            count: 12,
        },
    );
    let Effect::FetchNowNext(ids) = &fx[0] else {
        panic!("expected a now/next fetch, got {fx:?}");
    };
    assert_eq!(ids.len(), 12, "only the visible rows are fetched");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}
