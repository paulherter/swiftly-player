//! u1-8: "next episode" walks a twelve-episode season in episode order, whatever order the server lists them in,
//! crosses the season border and never lands on a special (season 0). Each test walks the chain a binge would play.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use futures_executor::block_on;
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_net::MockTransport;

const BASE: &str = "https://tv.example.de";

/// One episode as the server lists it; `number: None` is an episode without `IndexNumber`.
fn ep(season: i64, number: Option<i64>, id: &str) -> String {
    let index = number.map_or(String::new(), |n| format!(r#","IndexNumber":{n}"#));
    let name = number.map_or("Folge ?".to_owned(), |n| format!("Folge {n}"));
    format!(
        r#"{{"Id":"{id}","Name":"{name}","Type":"Episode","SeriesId":"s1","ParentIndexNumber":{season}{index}}}"#
    )
}

fn client(listed: &[String]) -> JellyfinClient<MockTransport> {
    let body = format!(r#"{{"Items":[{}]}}"#, listed.join(","));
    let config = ClientConfig::new("dev", "Test", "1.0").kind(ServerKind::Jellyfin);
    let c = JellyfinClient::new(
        MockTransport::new().route("Episodes", 200, &body),
        BASE,
        config,
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: BASE.into(),
        kind: ServerKind::Jellyfin,
    }));
    c
}

/// The ids that play after `start`, one automatic step after the other, until nothing follows.
fn chain(c: &JellyfinClient<MockTransport>, start: &str) -> Vec<String> {
    let mut now = start.to_owned();
    let mut played = Vec::new();
    while let Some(next) = block_on(c.episode_post(&now, "s1")).expect("answer") {
        played.push(next.id.clone());
        now = next.id;
        assert!(played.len() <= 40, "the chain never ends: {played:?}");
    }
    played
}

fn season(season: i64, numbers: &[i64]) -> Vec<String> {
    numbers
        .iter()
        .map(|n| ep(season, Some(*n), &format!("s{season}e{n}")))
        .collect()
}

fn ids(season: i64, numbers: std::ops::RangeInclusive<i64>) -> Vec<String> {
    numbers.map(|n| format!("s{season}e{n}")).collect()
}

const ALL: [i64; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

#[test]
fn twelve_episodes_listed_in_order_play_two_to_twelve() {
    let c = client(&season(1, &ALL));
    assert_eq!(chain(&c, "s1e1"), ids(1, 2..=12));
}

#[test]
fn twelve_episodes_listed_in_text_order_still_play_two_to_twelve() {
    // "1, 10, 11, 12, 2, ...": a list sorted by the number as text.
    let c = client(&season(1, &[1, 10, 11, 12, 2, 3, 4, 5, 6, 7, 8, 9]));
    assert_eq!(chain(&c, "s1e1"), ids(1, 2..=12));
}

#[test]
fn an_episode_without_a_number_is_neither_skipped_nor_the_end() {
    // Episode 6 carries no IndexNumber; the server lists it in its place.
    let mut listed = season(1, &ALL);
    listed[5] = ep(1, None, "s1e6");
    let c = client(&listed);
    assert_eq!(chain(&c, "s1e1"), ids(1, 2..=12));
}

#[test]
fn the_last_of_season_one_goes_on_with_the_first_of_season_two() {
    let mut listed = season(1, &ALL);
    listed.extend(season(2, &[1, 2]));
    let c = client(&listed);
    assert_eq!(
        block_on(c.episode_post("s1e12", "s1"))
            .expect("answer")
            .map(|i| i.id),
        Some("s2e1".to_owned())
    );
    let mut all = ids(1, 2..=12);
    all.extend(ids(2, 1..=2));
    assert_eq!(chain(&c, "s1e1"), all);
}

#[test]
fn specials_listed_first_are_never_part_of_the_chain() {
    let mut listed = season(0, &[1, 2]);
    listed.extend(season(1, &ALL));
    listed.extend(season(2, &[1, 2]));
    let c = client(&listed);
    let mut all = ids(1, 2..=12);
    all.extend(ids(2, 1..=2));
    assert_eq!(chain(&c, "s1e1"), all);
}

#[test]
fn a_special_listed_between_two_seasons_is_not_the_next_episode() {
    // A special that aired after season 1, listed where it aired.
    let mut listed = season(1, &ALL);
    listed.extend(season(0, &[1]));
    listed.extend(season(2, &[1, 2]));
    let c = client(&listed);
    assert_eq!(
        block_on(c.episode_post("s1e12", "s1"))
            .expect("answer")
            .map(|i| i.id),
        Some("s2e1".to_owned())
    );
}

#[test]
fn a_special_listed_last_does_not_follow_the_series_finale() {
    let mut listed = season(1, &ALL);
    listed.extend(season(2, &[1, 2]));
    listed.extend(season(0, &[1]));
    let c = client(&listed);
    assert_eq!(
        block_on(c.episode_post("s2e2", "s1")).expect("answer"),
        None
    );
}

#[test]
fn a_special_listed_right_after_the_running_episode_is_not_the_next_one() {
    let mut listed = season(1, &[1, 2, 3]);
    listed.insert(2, ep(0, Some(1), "s0e1"));
    let c = client(&listed);
    assert_eq!(chain(&c, "s1e1"), ids(1, 2..=3));
    assert_eq!(
        block_on(c.episode_post("s1e2", "s1"))
            .expect("answer")
            .map(|i| i.id),
        Some("s1e3".to_owned())
    );
}

#[test]
fn while_watching_a_special_the_next_special_follows() {
    let mut listed = season(1, &[1, 2]);
    listed.extend(season(0, &[2, 1]));
    let c = client(&listed);
    assert_eq!(
        block_on(c.episode_post("s0e1", "s1"))
            .expect("answer")
            .map(|i| i.id),
        Some("s0e2".to_owned())
    );
}

#[test]
fn seasons_listed_out_of_order_are_walked_in_season_order() {
    let mut listed = season(2, &[1, 2]);
    listed.extend(season(1, &[1, 2]));
    let c = client(&listed);
    assert_eq!(chain(&c, "s1e1"), vec!["s1e2", "s2e1", "s2e2"]);
}

#[test]
fn a_gap_in_the_numbers_is_walked_not_stopped_at() {
    let mut listed = season(0, &[1, 2, 3]);
    listed.extend(season(1, &[1, 2, 3]));
    listed.extend(season(2, &[1, 2, 3, 9, 10, 20]));
    let c = client(&listed);
    assert_eq!(
        block_on(c.episode_post("s2e10", "s1"))
            .expect("answer")
            .map(|i| i.id),
        Some("s2e20".to_owned())
    );
    assert_eq!(
        block_on(c.episode_post("s2e20", "s1")).expect("answer"),
        None
    );
}

#[test]
fn without_a_session_the_next_episode_is_an_error() {
    let config = ClientConfig::new("dev", "Test", "1.0").kind(ServerKind::Jellyfin);
    let c = JellyfinClient::new(
        MockTransport::new().route("Episodes", 200, r#"{"Items":[]}"#),
        BASE,
        config,
    )
    .expect("client");
    assert!(block_on(c.episode_post("e1", "s1")).is_err());
    assert!(c.transport().requests().is_empty());
}
