//! Server favourite toggles: one request in flight per channel, a deadline, rollback to the
//! last confirmed value.

#![allow(clippy::unwrap_used)]

use swiftly_livetv::{Channel, ChannelId, TuneRef, UtcMs};
use swiftly_vm::channels_vm::{
    ChannelsInput as In, ChannelsIntent as Do, ChannelsState, Effect, FavouriteMode, Msg, reduce,
};

const NOW: UtcMs = 1_000_000_000_000;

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

fn set(ch: &str, on: bool, request: u64) -> Effect {
    Effect::SetServerFavourite {
        channel: id(ch),
        on,
        request,
    }
}

fn is_request(fx: &[Effect]) -> bool {
    fx.iter()
        .any(|e| matches!(e, Effect::SetServerFavourite { .. }))
}

fn fav_names(s: &ChannelsState) -> Vec<String> {
    s.rows(0, 100)
        .into_iter()
        .filter(|r| r.channel.favourite)
        .map(|r| r.channel.name)
        .collect()
}

fn server_lineup(beta_fav: bool) -> Vec<Channel> {
    let mut l = lineup();
    l[1].favourite = beta_fav;
    l
}

#[test]
fn a_second_toggle_while_one_is_in_flight_sends_no_second_request() {
    let mut s = ready(FavouriteMode::Server);
    assert!(is_request(&send(&mut s, Do::ToggleFavourite(id("2")))));
    assert_eq!(fav_names(&s), ["Beta Sports"]);
    let fx = send(&mut s, Do::ToggleFavourite(id("2")));
    assert!(!is_request(&fx), "only one request per channel: {fx:?}");
    assert!(fav_names(&s).is_empty(), "the flag shows the latest wish");
}

#[test]
fn toggle_toggle_with_the_first_refused_rolls_back_to_the_confirmed_value() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    send(&mut s, Do::ToggleFavourite(id("2")));
    let fx = apply(&mut s, In::FavouriteRejected(id("2"), 1));
    assert_eq!(fx, vec![Effect::FavouriteRolledBack(id("2"))]);
    assert!(!is_request(&fx), "the queued wish is dropped");
    assert!(
        fav_names(&s).is_empty(),
        "back to the confirmed server value (off)"
    );
}

#[test]
fn first_confirmed_while_the_second_is_pending_sends_the_next_request_after_a_reload() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2"))); // on
    send(&mut s, Do::ToggleFavourite(id("2"))); // wish: off
    apply(&mut s, In::Loaded(server_lineup(false)));
    assert!(
        fav_names(&s).is_empty(),
        "the latest wish survives the reload"
    );
    let fx = apply(&mut s, In::FavouriteConfirmed(id("2"), 1));
    assert!(fx.contains(&set("2", false, 2)), "next request: {fx:?}");
    apply(&mut s, In::Loaded(server_lineup(true))); // the server still says on
    assert!(
        fav_names(&s).is_empty(),
        "the second request is still in flight"
    );
    let fx = apply(&mut s, In::FavouriteConfirmed(id("2"), 2));
    assert!(!is_request(&fx));
    apply(&mut s, In::Loaded(server_lineup(false)));
    assert!(fav_names(&s).is_empty());
    apply(&mut s, In::Loaded(server_lineup(true)));
    assert_eq!(
        fav_names(&s),
        ["Beta Sports"],
        "settled: the server wins again"
    );
}

#[test]
fn refusing_the_second_request_rolls_back_to_the_first_confirmed_value() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    send(&mut s, Do::ToggleFavourite(id("2")));
    apply(&mut s, In::FavouriteConfirmed(id("2"), 1)); // on is confirmed, off is sent
    let fx = apply(&mut s, In::FavouriteRejected(id("2"), 2));
    assert_eq!(fx, vec![Effect::FavouriteRolledBack(id("2"))]);
    assert_eq!(fav_names(&s), ["Beta Sports"], "back to the confirmed on");
}

#[test]
fn toggle_toggle_toggle_settles_on_the_first_wish_with_one_request() {
    let mut s = ready(FavouriteMode::Server);
    let mut requests = usize::from(is_request(&send(&mut s, Do::ToggleFavourite(id("2")))));
    requests += usize::from(is_request(&send(&mut s, Do::ToggleFavourite(id("2")))));
    requests += usize::from(is_request(&send(&mut s, Do::ToggleFavourite(id("2")))));
    assert_eq!(requests, 1);
    assert_eq!(fav_names(&s), ["Beta Sports"]);
    let fx = apply(&mut s, In::FavouriteConfirmed(id("2"), 1));
    assert!(
        !is_request(&fx),
        "the wish equals the confirmed value: nothing to send"
    );
    assert_eq!(fav_names(&s), ["Beta Sports"]);
}

#[test]
fn an_unanswered_toggle_is_refused_after_fifteen_seconds() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    let fx = apply(&mut s, In::Clock(NOW + 14_999));
    assert!(!fx.contains(&Effect::FavouriteRolledBack(id("2"))));
    assert_eq!(fav_names(&s), ["Beta Sports"]);
    let fx = apply(&mut s, In::Clock(NOW + 15_000));
    assert!(fx.contains(&Effect::FavouriteRolledBack(id("2"))), "{fx:?}");
    assert!(fav_names(&s).is_empty());
    // The answer that comes too late changes nothing, and a reload is no longer held back.
    let fx = apply(&mut s, In::FavouriteConfirmed(id("2"), 1));
    assert!(fx.is_empty());
    assert!(fav_names(&s).is_empty());
    apply(&mut s, In::Loaded(server_lineup(true)));
    assert_eq!(fav_names(&s), ["Beta Sports"]);
}

#[test]
fn a_list_loaded_after_the_answer_wins_over_the_toggle() {
    let mut s = ready(FavouriteMode::Server);
    send(&mut s, Do::ToggleFavourite(id("2")));
    apply(&mut s, In::FavouriteConfirmed(id("2"), 1));
    apply(&mut s, In::Loaded(server_lineup(false)));
    assert!(
        fav_names(&s).is_empty(),
        "the server list is the truth once answered"
    );
}
