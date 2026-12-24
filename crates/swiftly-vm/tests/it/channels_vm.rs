//! `channels_vm`: groups, favourites, hidden channels, search, number entry, the on-now shelf and
//! the offline rows, over plain data (no transport).

#![allow(clippy::unwrap_used)]

use swiftly_livetv::favourites::{FavouriteStore, LocalFavourites};
use swiftly_livetv::{Channel, ChannelId, GuideFailure, NowNext, Program, TuneRef, UtcMs};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsState, ChannelsVm, Effect, FavouriteMode,
    ListView, Msg, reduce,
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

/// 1 Alpha News, 2 Beta Sports, 3 Gamma Kids, 12 Delta Movies, 20 Hidden Hub (hidden by the server).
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
    s.rows(0, 100).into_iter().map(|r| r.channel.name).collect()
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

#[test]
fn open_reads_the_cache_then_fetches() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    assert_eq!(s.view(), ListView::Idle);
    let fx = send(&mut s, Do::Open);
    assert_eq!(fx, vec![Effect::LoadCached, Effect::FetchChannels]);
    assert_eq!(s.view(), ListView::Loading);
    apply(&mut s, In::Loaded(lineup()));
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn rows_are_in_number_order() {
    let s = ready(FavouriteMode::Local);
    assert_eq!(
        names(&s),
        ["Alpha News", "Beta Sports", "Gamma Kids", "Delta Movies"]
    );
    assert_eq!(s.rows(1, 2).len(), 2);
    assert_eq!(s.rows(1, 2)[0].channel.name, "Beta Sports");
    assert!(s.rows(9, 3).is_empty());
}

#[test]
fn group_filter_is_a_pure_filter() {
    let mut s = ready(FavouriteMode::Local);
    let ids: Vec<_> = s.groups().into_iter().map(|g| g.id).collect();
    assert_eq!(
        ids,
        ["all", "movies", "sports", "news", "kids", "tag:Cinema"]
    );
    let fx = send(&mut s, Do::Group("news".into()));
    assert_eq!(
        names(&s),
        ["Alpha News"],
        "the hidden news channel stays out"
    );
    assert_eq!(s.active_group(), "news");
    assert!(
        !fx.contains(&Effect::FetchChannels),
        "no refetch for a filter"
    );
    send(&mut s, Do::Group("tag:Cinema".into()));
    assert_eq!(names(&s), ["Delta Movies"]);
    send(&mut s, Do::Group("all".into()));
    assert_eq!(names(&s).len(), 4);
}

#[test]
fn an_empty_group_shows_the_empty_state_and_stays_selected() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("favourites".into()));
    assert!(names(&s).is_empty());
    assert_eq!(s.view(), ListView::EmptyGroup);
    assert!(
        s.groups()
            .iter()
            .any(|g| g.id == "favourites" && g.count == 0)
    );
    send(&mut s, Do::Group("no-such-group".into()));
    assert_eq!(
        s.active_group(),
        "favourites",
        "an unknown group id is ignored"
    );
    send(&mut s, Do::Group("all".into()));
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn favourites_add_remove_and_order() {
    let mut s = ready(FavouriteMode::Local);
    let fx = send(&mut s, Do::ToggleFavourite(id("2")));
    assert_eq!(fx, vec![Effect::SaveLocalFavourites(vec![id("2")])]);
    assert_eq!(
        names(&s),
        ["Beta Sports", "Alpha News", "Gamma Kids", "Delta Movies"],
        "favourites first"
    );
    let fx = send(&mut s, Do::ToggleFavourite(id("12")));
    assert_eq!(
        fx,
        vec![Effect::SaveLocalFavourites(vec![id("2"), id("12")])]
    );
    assert_eq!(
        names(&s)[..2],
        ["Beta Sports", "Delta Movies"],
        "by number among favourites"
    );
    assert!(s.rows(0, 1)[0].channel.favourite);

    send(&mut s, Do::Group("favourites".into()));
    assert_eq!(names(&s), ["Beta Sports", "Delta Movies"]);

    let fx = send(&mut s, Do::ToggleFavourite(id("2")));
    assert_eq!(fx, vec![Effect::SaveLocalFavourites(vec![id("12")])]);
    assert_eq!(
        names(&s),
        ["Delta Movies"],
        "gone from the filter without a refetch"
    );
    send(&mut s, Do::ToggleFavourite(id("12")));
    assert_eq!(s.view(), ListView::EmptyGroup);

    send(&mut s, Do::Group("all".into()));
    send(&mut s, Do::ToggleFavourite(id("3")));
    send(&mut s, Do::FavouritesFirst(false));
    assert_eq!(names(&s)[..3], ["Alpha News", "Beta Sports", "Gamma Kids"]);
}

#[test]
fn local_favourites_survive_a_reload() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::ToggleFavourite(id("3")));
    apply(&mut s, In::Loaded(lineup()));
    assert_eq!(names(&s)[0], "Gamma Kids");
}

#[test]
fn server_favourites_write_back_and_revert_when_refused() {
    let mut s = ready(FavouriteMode::Server);
    let fx = send(&mut s, Do::ToggleFavourite(id("2")));
    assert_eq!(
        fx,
        vec![
            Effect::SetServerFavourite {
                channel: id("2"),
                on: true,
                request: 1
            },
            Effect::WakeAt(NOW + 15_000),
        ],
        "the host wakes the core when the server has not answered in 15 s"
    );
    assert_eq!(names(&s)[0], "Beta Sports");
    apply(&mut s, In::FavouriteRejected(id("2"), 1));
    assert_eq!(names(&s)[0], "Alpha News");
    // The server's own flag in a fresh list wins in Server mode.
    let mut fresh = lineup();
    fresh[2].favourite = true;
    apply(&mut s, In::Loaded(fresh));
    assert_eq!(names(&s)[0], "Alpha News");
    assert!(s.rows(0, 1)[0].channel.favourite);
}

#[test]
fn hidden_channels_never_show() {
    let mut s = ready(FavouriteMode::Local);
    assert!(
        !names(&s).contains(&"Hidden Hub".to_owned()),
        "hidden by the server"
    );
    let fx = send(&mut s, Do::Hide(id("3"), true));
    assert_eq!(fx, vec![Effect::SaveHidden(vec![id("3")])]);
    assert!(!names(&s).contains(&"Gamma Kids".to_owned()));
    assert!(!s.zap_order().contains(&id("3")));
    assert!(s.mini_list("all").iter().all(|c| c.id != id("3")));
    assert!(
        s.groups().iter().all(|g| g.id != "kids"),
        "a group of hidden channels is gone"
    );
    send(&mut s, Do::Search("gamma".into()));
    assert!(s.search_hits().channels.is_empty());

    // Number entry: the hidden channel's number is unknown.
    send(&mut s, Do::Digit(3, NOW));
    let fx = apply(&mut s, In::Clock(NOW + 2_000));
    assert_eq!(fx, vec![Effect::NoSuchChannel("3".into())]);

    // Hidden channels are not on the shelf either.
    apply(
        &mut s,
        In::NowNext(vec![now_next("3", Some(("Cartoons", -10, 20)), None)]),
    );
    assert!(s.on_now().is_empty());

    // The choice survives a reload; showing it again brings it back.
    apply(&mut s, In::Loaded(lineup()));
    assert!(!names(&s).contains(&"Gamma Kids".to_owned()));
    let fx = send(&mut s, Do::Hide(id("3"), false));
    assert_eq!(fx, vec![Effect::SaveHidden(Vec::new())]);
    assert!(names(&s).contains(&"Gamma Kids".to_owned()));
}

#[test]
fn search_rows_find_channels_outside_the_chosen_group() {
    let found = |s: &ChannelsState| -> Vec<String> {
        s.search_rows()
            .into_iter()
            .map(|r| r.channel.id.0)
            .collect()
    };
    let mut s = ready(FavouriteMode::Local);
    assert!(found(&s).is_empty(), "no query, no rows");
    send(&mut s, Do::Search("beta".into()));
    assert_eq!(found(&s), vec!["2".to_owned()]);
    send(&mut s, Do::Group("kids".into()));
    assert!(
        s.search_hits().channels.is_empty(),
        "the group's own rows do not hold it"
    );
    assert_eq!(found(&s), vec!["2".to_owned()], "the group changes nothing");
    send(&mut s, Do::Search("hidden".into()));
    assert!(found(&s).is_empty(), "hidden channels are not found");
}

#[test]
fn search_finds_programmes_of_channels_outside_the_chosen_group() {
    let mut s = ready(FavouriteMode::Local);
    apply(
        &mut s,
        In::NowNext(vec![now_next(
            "2",
            Some(("Cup Final", -10, 50)),
            Some(("Cup Talk", 50, 80)),
        )]),
    );
    send(&mut s, Do::Group("kids".into()));
    send(&mut s, Do::Search("cup".into()));
    let hits = s.search_hits();
    assert_eq!(hits.airing.len(), 1);
    assert_eq!(hits.later.len(), 1);
}

#[test]
fn a_found_channel_outside_the_rows_on_screen_gets_its_programme() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("kids".into()));
    let fx = send(&mut s, Do::Search("beta".into()));
    assert_eq!(fx, vec![Effect::FetchNowNext(vec![id("2")])]);
    assert!(
        send(&mut s, Do::Search("beta s".into())).is_empty(),
        "asked once"
    );
    apply(
        &mut s,
        In::NowNext(vec![now_next("2", Some(("Cup Final", -10, 50)), None)]),
    );
    assert_eq!(s.search_rows()[0].now.as_ref().unwrap().title, "Cup Final");
}

#[test]
fn search_by_name_and_number() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Search("beta".into()));
    assert_eq!(s.search_hits().channels, vec![1]);
    send(&mut s, Do::Search("MOV".into()));
    assert_eq!(
        s.search_hits().channels,
        vec![3],
        "case-insensitive substring of a word"
    );
    send(&mut s, Do::Search("12".into()));
    assert_eq!(s.search_hits().channels, vec![3], "exact number");
    send(&mut s, Do::Search("1".into()));
    assert_eq!(
        s.search_hits().channels,
        vec![0, 3],
        "exact number first, then the prefix"
    );
    send(&mut s, Do::Search("zzz".into()));
    assert!(s.search_hits().channels.is_empty());
    send(&mut s, Do::Search(String::new()));
    assert!(s.search_hits().channels.is_empty(), "no query, no hits");
    send(&mut s, Do::Search("hidden".into()));
    assert!(
        s.search_hits().channels.is_empty(),
        "hidden channels are not found"
    );
}

#[test]
fn number_entry_times_out_and_tunes() {
    let mut s = ready(FavouriteMode::Local);
    let fx = send(&mut s, Do::Digit(1, NOW));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 1_500)]);
    assert_eq!(s.entry().digits, "1");
    assert_eq!(s.entry().candidate.unwrap().name, "Alpha News");

    apply(&mut s, In::Clock(NOW + 500));
    let fx = send(&mut s, Do::Digit(2, NOW + 500));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 2_000)]);
    assert_eq!(s.entry().digits, "12");
    assert_eq!(s.entry().candidate.unwrap().name, "Delta Movies");

    assert!(
        apply(&mut s, In::Clock(NOW + 1_999)).is_empty(),
        "the pause restarts at each digit"
    );
    let fx = apply(&mut s, In::Clock(NOW + 2_000));
    assert_eq!(fx, vec![Effect::Tune(id("12"))]);
    assert_eq!(s.entry().digits, "");
    assert!(
        apply(&mut s, In::Clock(NOW + 9_000)).is_empty(),
        "tunes once"
    );
}

#[test]
fn number_entry_runs_on_the_time_of_the_key_not_the_last_clock() {
    // The host clock ticks every 60 s; the user types 59 s after the last tick.
    let mut s = ready(FavouriteMode::Local);
    let fx = send(&mut s, Do::Digit(1, NOW + 59_000));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 60_500)]);
    let fx = send(&mut s, Do::Digit(2, NOW + 59_500));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 61_000)]);
    let fx = apply(&mut s, In::Clock(NOW + 60_000));
    assert!(
        fx.is_empty(),
        "the pause is counted from the last digit: {fx:?}"
    );
    assert_eq!(s.entry().digits, "12");
    let fx = apply(&mut s, In::Clock(NOW + 61_000));
    assert_eq!(fx, vec![Effect::Tune(id("12"))]);
}

#[test]
fn number_entry_works_before_the_first_clock() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Loaded(lineup()));
    let fx = send(&mut s, Do::Digit(1, NOW));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 1_500)]);
    let fx = send(&mut s, Do::Digit(2, NOW + 400));
    assert_eq!(fx, vec![Effect::WakeAt(NOW + 1_900)]);
    assert_eq!(s.entry().digits, "12");
}

#[test]
fn number_entry_with_an_unknown_number() {
    let mut s = ready(FavouriteMode::Local);
    apply(&mut s, In::Clock(NOW));
    send(&mut s, Do::Digit(9, NOW));
    send(&mut s, Do::Digit(9, NOW));
    assert!(s.entry().candidate.is_none());
    let fx = apply(&mut s, In::Clock(NOW + 1_500));
    assert_eq!(fx, vec![Effect::NoSuchChannel("99".into())]);
    assert_eq!(s.entry().digits, "");
}

#[test]
fn number_entry_prefix_clear_and_limit() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Digit(1, NOW));
    send(&mut s, Do::ClearDigits);
    assert_eq!(s.entry().digits, "");
    assert!(
        apply(&mut s, In::Clock(NOW + 5_000)).is_empty(),
        "a cleared entry never tunes"
    );

    for d in [1, 2, 3, 4, 5, 6] {
        send(&mut s, Do::Digit(d, NOW));
    }
    assert_eq!(s.entry().digits, "12345", "five digits at most");
    send(&mut s, Do::Digit(11, NOW));
    assert_eq!(s.entry().digits, "12345", "not a digit");
}

#[test]
fn number_entry_follows_the_active_group() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Group("news".into()));
    send(&mut s, Do::Digit(2, NOW));
    let fx = apply(&mut s, In::Clock(NOW + 1_500));
    assert_eq!(
        fx,
        vec![Effect::Tune(id("2"))],
        "2 is not in the news group: found over all channels, the group switches to All"
    );
    assert_eq!(s.active_group(), "all");
}

#[test]
fn on_now_shelf_order_and_expiry() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::ToggleFavourite(id("12")));
    apply(
        &mut s,
        In::NowNext(vec![
            now_next(
                "1",
                Some(("Morning News", -30, 15)),
                Some(("Weather", 20, 30)),
            ),
            now_next("2", Some(("Match", -5, 90)), None),
            now_next("3", None, Some(("Cartoons", 30, 40))),
            now_next("12", Some(("Film", -60, 60)), None),
            now_next("20", Some(("Hidden show", -5, 5)), None),
        ]),
    );
    let shelf: Vec<_> = s.on_now().into_iter().map(|c| c.channel.name).collect();
    assert_eq!(
        shelf,
        ["Delta Movies", "Alpha News", "Beta Sports"],
        "favourites first, then by number; no gap channel, no hidden one"
    );
    let card = &s.on_now()[1];
    assert_eq!(card.program.title, "Morning News");
    assert!((card.progress - 30.0 / 45.0).abs() < 0.01);

    // Alpha's program ends: it leaves the shelf and one refetch is asked for, not one per tick.
    let fx = apply(&mut s, In::Clock(NOW + 16 * MIN));
    assert_eq!(fx.iter().filter(|e| **e == Effect::FetchOnNow).count(), 1);
    let shelf: Vec<_> = s.on_now().into_iter().map(|c| c.channel.name).collect();
    assert_eq!(shelf, ["Delta Movies", "Beta Sports"]);
    let fx = apply(&mut s, In::Clock(NOW + 17 * MIN));
    assert!(!fx.contains(&Effect::FetchOnNow), "in flight already");
}

#[test]
fn rows_carry_now_next_progress_and_shift_when_a_program_ends() {
    let mut s = ready(FavouriteMode::Local);
    apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("Morning News", -30, 30)),
            Some(("Weather", 30, 45)),
        )]),
    );
    let row = &s.rows(0, 1)[0];
    assert_eq!(row.now.as_ref().unwrap().title, "Morning News");
    assert_eq!(row.next.as_ref().unwrap().title, "Weather");
    assert!((row.progress.unwrap() - 0.5).abs() < 0.01);
    assert!(row.label.contains("Alpha News") && row.label.contains("Morning News"));
    assert!(s.rows(1, 1)[0].now.is_none(), "no data, no program");

    apply(&mut s, In::Clock(NOW + 35 * MIN));
    let row = &s.rows(0, 1)[0];
    assert_eq!(row.now.as_ref().unwrap().title, "Weather");
    assert!(row.next.is_none());
}

#[test]
fn a_row_is_found_by_its_channel_in_a_long_list_and_outside_the_group() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Clock(NOW));
    let list = (1..=1000).map(|n: u32| {
        let group = if n == 1 { "news" } else { "sports" };
        channel(
            &n.to_string(),
            &n.to_string(),
            &format!("Channel {n}"),
            &[group],
        )
    });
    apply(&mut s, In::Loaded(list.collect()));
    apply(
        &mut s,
        In::NowNext(vec![now_next("900", Some(("Match", -30, 30)), None)]),
    );
    assert_eq!(s.rows(0, u32::MAX).len(), 1000);
    let row = s.row_of(&id("900")).unwrap();
    assert_eq!(row.channel.name, "Channel 900");
    assert_eq!(row.now.unwrap().title, "Match");

    send(&mut s, Do::Group("favourites".into()));
    assert!(s.rows(0, u32::MAX).is_empty());
    assert_eq!(s.row_of(&id("900")).unwrap().channel.number, "900");
    assert!(s.row_of(&id("1001")).is_none());
}

/// F-444: the player shows what airs on the channel it plays, also when the chosen group does not list it.
#[test]
fn the_playing_channel_outside_the_group_gets_its_programme_and_is_asked_for_once() {
    let mut s = ready(FavouriteMode::Local);
    apply(&mut s, In::NowNextFailed);
    send(&mut s, Do::ToggleFavourite(id("1")));
    send(&mut s, Do::Group("favourites".into()));
    let on_now = |s: &ChannelsState| s.row_of(&id("2")).unwrap().now.map(|p| p.title);

    let fx = apply(&mut s, In::Tuned(id("2")));
    assert_eq!(fx, vec![Effect::FetchNowNext(vec![id("2")])]);
    assert!(apply(&mut s, In::Tuned(id("2"))).is_empty(), "in flight");
    apply(
        &mut s,
        In::NowNext(vec![now_next("2", Some(("Match", -30, 30)), None)]),
    );
    assert_eq!(on_now(&s).as_deref(), Some("Match"));
    let asked = |fx: &[Effect]| {
        fx.iter()
            .filter(|e| matches!(e, Effect::FetchNowNext(ids) if ids.contains(&id("2"))))
            .count()
    };
    assert_eq!(
        asked(&apply(&mut s, In::Clock(NOW + MIN))),
        0,
        "still fresh"
    );

    // The programme ends: what follows is asked for once.
    assert_eq!(asked(&apply(&mut s, In::Clock(NOW + 30 * MIN))), 1);
    assert_eq!(asked(&apply(&mut s, In::Clock(NOW + 31 * MIN))), 0);
    // The server has nothing for it: no question every minute.
    apply(&mut s, In::NowNext(vec![now_next("2", None, None)]));
    for minute in 32..40 {
        assert_eq!(asked(&apply(&mut s, In::Clock(NOW + minute * MIN))), 0);
    }
}

/// The channel watched last is told before the list is there; one the server no longer lists is never asked for.
#[test]
fn a_tuned_channel_is_asked_for_with_the_list_and_only_if_listed() {
    for (tuned, want) in [("2", 1), ("gone", 0)] {
        let mut s = ChannelsState::new(FavouriteMode::Local);
        send(&mut s, Do::Open);
        apply(&mut s, In::Clock(NOW));
        assert!(apply(&mut s, In::Tuned(id(tuned))).is_empty());
        let fx = apply(&mut s, In::Loaded(lineup()));
        let asked = fx
            .iter()
            .filter(|e| **e == Effect::FetchNowNext(vec![id(tuned)]))
            .count();
        assert_eq!(asked, want, "{tuned}: {fx:?}");
    }
}

/// The progress of the playing channel moves with the clock although no list shows the channel.
#[test]
fn the_clock_rings_for_the_playing_channel_no_list_shows() {
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Local);
    vm.apply(In::Clock(NOW));
    vm.apply(In::Loaded(lineup()));
    // Hidden: neither in a group nor on the shelf.
    vm.apply(In::Tuned(id("20")));
    vm.apply(In::NowNext(vec![now_next(
        "20",
        Some(("Match", -30, 30)),
        None,
    )]));
    let seen = vm.version();
    vm.apply(In::Clock(NOW + MIN));
    assert!(vm.version() > seen);
}

#[test]
fn the_window_fetches_what_is_missing_once() {
    let mut s = ready(FavouriteMode::Local);
    let fx = send(&mut s, Do::Window { first: 0, count: 2 });
    assert_eq!(fx, vec![Effect::FetchNowNext(vec![id("1"), id("2")])]);
    assert!(
        send(&mut s, Do::Window { first: 0, count: 2 }).is_empty(),
        "in flight"
    );
    apply(
        &mut s,
        In::NowNext(vec![now_next("1", Some(("A", -5, 60)), None)]),
    );
    let fx = send(&mut s, Do::Window { first: 0, count: 3 });
    assert_eq!(
        fx,
        vec![Effect::FetchNowNext(vec![id("3")])],
        "1 is fresh, 2 is in flight"
    );
    apply(&mut s, In::NowNextFailed);
    let fx = send(&mut s, Do::Window { first: 0, count: 2 });
    assert_eq!(
        fx,
        vec![Effect::FetchNowNext(vec![id("2")])],
        "a failed fetch may be retried"
    );
}

#[test]
fn offline_keeps_the_cached_rows() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Cached(lineup()));
    assert_eq!(names(&s).len(), 4, "cached rows show while the fetch runs");
    assert_eq!(s.view(), ListView::Rows);
    apply(&mut s, In::LoadFailed(GuideFailure::Offline));
    assert_eq!(s.view(), ListView::Offline { since: 0 });
    assert_eq!(names(&s).len(), 4);
    let fx = send(&mut s, Do::Refresh);
    assert_eq!(fx, vec![Effect::FetchChannels]);
    assert_eq!(s.view(), ListView::Rows);
    apply(&mut s, In::Loaded(lineup()));
    assert_eq!(s.view(), ListView::BackOnline);
    apply(&mut s, In::Clock(NOW));
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn offline_without_a_cache_is_a_failure_and_a_late_cache_never_replaces_fresh_rows() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::LoadFailed(GuideFailure::Offline));
    assert_eq!(s.view(), ListView::Failed(GuideFailure::Offline));

    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Loaded(lineup()));
    apply(&mut s, In::Cached(vec![channel("9", "9", "Old", &[])]));
    assert_eq!(names(&s).len(), 4);

    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::Loaded(Vec::new()));
    assert_eq!(s.view(), ListView::NoChannels);
}

#[test]
fn a_late_cache_after_a_failed_fetch_shows_the_rows_as_stale() {
    let mut s = ChannelsState::new(FavouriteMode::Local);
    send(&mut s, Do::Open);
    apply(&mut s, In::LoadFailed(GuideFailure::Offline));
    assert_eq!(s.view(), ListView::Failed(GuideFailure::Offline));
    apply(&mut s, In::Cached(lineup()));
    assert_eq!(s.view(), ListView::Offline { since: 0 });
    assert_eq!(names(&s).len(), 4);
    // Fresh rows are never replaced by a cache that arrives afterwards.
    apply(&mut s, In::Loaded(lineup()));
    apply(&mut s, In::Cached(vec![channel("9", "9", "Old", &[])]));
    assert_eq!(names(&s).len(), 4);
    assert_eq!(s.view(), ListView::BackOnline);
    apply(&mut s, In::Clock(NOW));
    assert_eq!(s.view(), ListView::Rows);
}

#[test]
fn row_labels_are_translated_phrases_with_name_number_now_and_progress() {
    let mut s = ready(FavouriteMode::Local);
    apply(
        &mut s,
        In::NowNext(vec![now_next("1", Some(("Morning News", -30, 30)), None)]),
    );
    let rows = s.rows(0, 2);
    assert_eq!(
        rows[0].label,
        "Sender Alpha News, Nummer 1, läuft: Morning News, 50 Prozent"
    );
    assert_eq!(rows[1].label, "Sender Beta Sports, Nummer 2");
    assert_eq!(
        s.on_now()[0].label,
        "Sender Alpha News, Nummer 1, läuft: Morning News, 50 Prozent"
    );
}

#[test]
fn row_labels_follow_the_language() {
    let mut s = ready(FavouriteMode::Local).with_locale(swiftly_l10n::Locale::parse("en"));
    apply(
        &mut s,
        In::NowNext(vec![now_next("1", Some(("Morning News", -30, 30)), None)]),
    );
    let rows = s.rows(0, 2);
    assert_eq!(
        rows[0].label,
        "Channel Alpha News, number 1, on now: Morning News, 50 percent"
    );
    assert_eq!(rows[1].label, "Channel Beta Sports, number 2");
    let mut s = s.with_locale(swiftly_l10n::Locale::parse("ru"));
    apply(&mut s, In::Clock(NOW));
    assert!(
        s.rows(0, 1)[0]
            .label
            .starts_with("Канал Alpha News, номер 1, идёт:")
    );
}

#[test]
fn group_titles_are_catalogue_keys() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::ToggleFavourite(id("1")));
    let titles: Vec<String> = s.groups().into_iter().map(|g| g.title_key).collect();
    assert_eq!(
        titles,
        [
            "Alle Sender",
            "Favoriten",
            "Filme",
            "Sport",
            "Nachrichten",
            "Kinder",
            "Cinema"
        ]
    );
    let tr = swiftly_l10n::Translator::new(swiftly_l10n::Locale::parse("en"));
    assert_eq!(tr.t("Filme"), "Movies");
}

#[test]
fn hiding_every_channel_is_not_an_empty_server() {
    let mut s = ready(FavouriteMode::Local);
    for c in ["1", "2", "3", "12"] {
        send(&mut s, Do::Hide(id(c), true));
    }
    assert_eq!(s.view(), ListView::AllHidden);
    // Every hidden channel is listed in number order, so a shell can show it again.
    let hidden: Vec<String> = s.hidden_channels().into_iter().map(|c| c.name).collect();
    assert_eq!(
        hidden,
        [
            "Alpha News",
            "Beta Sports",
            "Gamma Kids",
            "Delta Movies",
            "Hidden Hub"
        ]
    );
    send(&mut s, Do::Hide(id("2"), false));
    assert_eq!(s.view(), ListView::Rows);
    assert_eq!(s.hidden_channels().len(), 4);
}

#[test]
fn the_vm_writes_local_favourites_to_its_store_and_bumps_the_version() {
    let vm = ChannelsVm::new(
        LocalFavourites::from_ids([id("3")], 0),
        FavouriteMode::Local,
    );
    vm.send(Do::Open);
    vm.apply(In::Loaded(lineup()));
    assert_eq!(
        vm.state().rows(0, 1)[0].channel.name,
        "Gamma Kids",
        "restored from the store"
    );
    let before = vm.version();
    vm.send(Do::ToggleFavourite(id("2")));
    assert!(vm.version() > before);
    let stored: Vec<_> = vm.with_store(|s| s.all().into_iter().map(|f| f.channel).collect());
    assert_eq!(stored, vec![id("3"), id("2")], "oldest first");
    vm.send(Do::ToggleFavourite(id("3")));
    let stored: Vec<_> = vm.with_store(|s| s.all().into_iter().map(|f| f.channel).collect());
    assert_eq!(stored, vec![id("2")]);
    let same = vm.version();
    vm.send(Do::Search(String::new()));
    assert_eq!(vm.version(), same, "nothing changed, nothing rings");
}

#[test]
fn the_shelf_fetch_neither_hides_nor_replaces_the_rows_next_program() {
    let mut s = ready(FavouriteMode::Local);
    // The shelf answers first (on-now only, no next): the window must still ask for the full now/next.
    apply(
        &mut s,
        In::OnNow(vec![now_next("1", Some(("Morning News", -30, 30)), None)]),
    );
    assert!(s.rows(0, 1)[0].next.is_none());
    let fx = send(&mut s, Do::Window { first: 0, count: 1 });
    assert_eq!(fx, vec![Effect::FetchNowNext(vec![id("1")])]);
    apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("Morning News", -30, 30)),
            Some(("Weather", 30, 45)),
        )]),
    );
    assert_eq!(s.rows(0, 1)[0].next.as_ref().unwrap().title, "Weather");
    // A later shelf refresh of the same running program keeps the next program.
    apply(
        &mut s,
        In::OnNow(vec![now_next("1", Some(("Morning News", -30, 30)), None)]),
    );
    assert_eq!(s.rows(0, 1)[0].next.as_ref().unwrap().title, "Weather");
    assert!(send(&mut s, Do::Window { first: 0, count: 1 }).is_empty());
    // A different running program drops the old next and is fetched again.
    apply(
        &mut s,
        In::OnNow(vec![now_next("1", Some(("Weather", 30, 45)), None)]),
    );
    assert!(s.rows(0, 1)[0].next.is_none());
    assert_eq!(
        send(&mut s, Do::Window { first: 0, count: 1 }),
        vec![Effect::FetchNowNext(vec![id("1")])]
    );
}

/// F-214: the shelf brings the running program with its own end, but the next one takes over earlier.
#[test]
fn the_shelf_does_not_stretch_a_program_over_the_next_one() {
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Window { first: 0, count: 2 });
    apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("Match 13", -10, 10)),
            Some(("Match 14", 10, 50)),
        )]),
    );
    apply(
        &mut s,
        In::OnNow(vec![now_next("1", Some(("Match 13", -10, 20)), None)]),
    );
    let row = &s.rows(0, 1)[0];
    let (now, next) = (row.now.as_ref().unwrap(), row.next.as_ref().unwrap());
    assert_eq!((now.title.as_str(), now.end), ("Match 13", NOW + 10 * MIN));
    assert_eq!(next.title, "Match 14");
}

#[test]
fn the_list_wakes_when_the_running_program_ends_and_asks_again_then() {
    // Channel 1: a runs to NOW+10 min; a longer overlapping program started before it ended and is not in `next`.
    let mut s = ready(FavouriteMode::Local);
    send(&mut s, Do::Window { first: 0, count: 2 });
    apply(&mut s, In::Clock(NOW));
    let fx = apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("A", -20, 10)),
            Some(("C", 40, 70)),
        )]),
    );
    let end = NOW + 10 * MIN;
    assert!(
        fx.contains(&Effect::WakeAt(end + 500)),
        "the host wakes the list just after the program ends: {fx:?}"
    );
    // The same answer again does not arm a second wake.
    let fx = apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("A", -20, 10)),
            Some(("C", 40, 70)),
        )]),
    );
    assert!(!fx.iter().any(|e| matches!(e, Effect::WakeAt(_))), "{fx:?}");
    // The wake: the program has ended, so the row is asked again at once, not at the next 60 s tick.
    let fx = apply(&mut s, In::Clock(end + 500));
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::FetchNowNext(ids) if ids.contains(&id("1")))),
        "{fx:?}"
    );
    // The answer: the program that ran in parallel is what is on now.
    apply(
        &mut s,
        In::NowNext(vec![now_next(
            "1",
            Some(("B", -10, 30)),
            Some(("C", 40, 70)),
        )]),
    );
    let row = s
        .rows(0, 100)
        .into_iter()
        .find(|r| r.channel.id == id("1"))
        .unwrap();
    assert_eq!(row.now.map(|p| p.title), Some("B".to_owned()));
}
