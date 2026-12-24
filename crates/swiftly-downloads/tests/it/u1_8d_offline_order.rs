//! u1-8d: the offline "next episode" and the offline order follow the one core rule
//! (`swiftly_model::next_episode_id`: season, then number; a missing season continues the one before it),
//! not a second rule of their own. A download without a season number must not become a special.

#![allow(clippy::expect_used)]

use crate::common;

use common::*;
use swiftly_downloads::{DownloadItem, DownloadRules, DownloadState};
use swiftly_model::{EpisodeKey, next_episode_id};

fn ep(id: &str, season: Option<i64>, number: i64, watched: bool) -> DownloadItem {
    DownloadItem {
        state: DownloadState::Done,
        watched,
        season,
        ..episode_entry(id, "S", "s1", season.unwrap_or(1), number)
    }
}

fn core_after(list: &[DownloadItem], now: &str) -> Option<String> {
    let keys: Vec<EpisodeKey> = list
        .iter()
        .map(|e| EpisodeKey {
            id: e.id.clone(),
            season: e.season,
            number: e.episode,
        })
        .collect();
    next_episode_id(&keys, now).map(str::to_owned)
}

#[test]
fn offline_episode_post_gives_the_core_answer_for_every_episode() {
    let lists = [
        vec![
            ep("a", Some(1), 1, true),
            ep("b", None, 2, true),
            ep("c", Some(1), 3, true),
        ],
        vec![
            ep("a", Some(1), 10, true),
            ep("b", Some(1), 2, true),
            ep("c", Some(2), 1, true),
            ep("d", Some(1), 1, true),
        ],
        vec![
            ep("a", None, 3, true),
            ep("b", None, 1, true),
            ep("c", None, 2, true),
        ],
        vec![
            ep("s", Some(0), 1, true),
            ep("a", Some(1), 1, true),
            ep("b", Some(1), 5, true),
        ],
    ];
    for list in &lists {
        for e in list {
            assert_eq!(
                DownloadRules::episode_post(&e.id, list).map(|p| p.id.clone()),
                core_after(list, &e.id),
                "after {} in {:?}",
                e.id,
                list.iter()
                    .map(|x| (&x.id, x.season, x.episode))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn an_offline_episode_without_a_season_is_not_played_first() {
    // Season missing = the season before it (core rule), not season 0.
    let list = [ep("b", None, 2, false), ep("a", Some(1), 1, false)];
    assert_eq!(
        DownloadRules::next_episode(&list).map(|p| p.id.as_str()),
        Some("a")
    );
}

#[test]
fn the_server_list_walk_gives_the_core_answer_for_a_season_less_episode() {
    let mut next = episode_item("b", 1, 2, vec![]);
    next.parent_index_number = None;
    let list = [episode_item("a", 1, 1, vec![]), next];
    let id =
        DownloadRules::following_episode(&ep("a", Some(1), 1, true), &list).map(|i| i.id.clone());
    assert_eq!(id.as_deref(), Some("b"));
}

#[test]
fn the_offline_list_order_is_the_core_order() {
    let list = [
        ep("c", Some(2), 1, false),
        ep("a", Some(1), 10, false),
        ep("s", Some(0), 1, false),
        ep("b", Some(1), 2, false),
        ep("x", None, 3, false),
    ];
    let keys: Vec<EpisodeKey> = list
        .iter()
        .map(|e| EpisodeKey {
            id: e.id.clone(),
            season: e.season,
            number: e.episode,
        })
        .collect();
    let core: Vec<String> = swiftly_model::episode_order_ids(&keys)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let got: Vec<String> = DownloadRules::episode_order(&list)
        .iter()
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(got, core);
    assert_eq!(got, ["s", "b", "x", "a", "c"]);
}

// ---- u1-8e: the Swift cases of nextEpisode / episodePost / followingEpisode, now pinned on the core ----

#[test]
fn episode_post_is_none_without_an_episode_number() {
    let mut no_number = ep("a", Some(1), 1, true);
    no_number.episode = None;
    let list = [no_number, ep("b", Some(1), 2, true)];
    assert_eq!(
        DownloadRules::episode_post("a", &list).map(|p| p.id.clone()),
        None
    );
}

#[test]
fn episode_post_is_none_for_a_film() {
    let mut film = ep("a", Some(1), 1, true);
    film.art = swiftly_downloads::Art::Film;
    let list = [film, ep("b", Some(1), 2, true)];
    assert_eq!(
        DownloadRules::episode_post("a", &list).map(|p| p.id.clone()),
        None
    );
}

#[test]
fn episode_post_is_none_without_a_series() {
    let mut loose = ep("a", Some(1), 1, true);
    loose.series_identifier = None;
    let list = [loose, ep("b", Some(1), 2, true)];
    assert_eq!(
        DownloadRules::episode_post("a", &list).map(|p| p.id.clone()),
        None
    );
}

#[test]
fn episode_post_is_none_for_an_unknown_id() {
    let list = [ep("a", Some(1), 1, true), ep("b", Some(1), 2, true)];
    assert_eq!(
        DownloadRules::episode_post("zz", &list).map(|p| p.id.clone()),
        None
    );
}

#[test]
fn a_special_never_follows_a_regular_episode_in_the_server_list() {
    let mut special = episode_item("s", 0, 1, vec![]);
    special.parent_index_number = Some(0);
    let list = [episode_item("a", 1, 1, vec![]), special];
    assert_eq!(
        DownloadRules::following_episode(&ep("a", Some(1), 1, true), &list).map(|i| i.id.clone()),
        None
    );
}

#[test]
fn without_the_server_a_series_lists_its_finished_episodes_in_play_order() {
    let mut loading = ep("c", Some(1), 3, false);
    loading.state = DownloadState::Loads;
    let mut other = ep("x", Some(1), 1, false);
    other.series_identifier = Some("s2".into());
    let list = [
        ep("d", Some(2), 1, false),
        ep("b", Some(1), 2, false),
        loading,
        other,
        ep("a", Some(1), 1, true),
    ];
    let ids = |season| -> Vec<String> {
        DownloadRules::episodes_here(&list, "s1", season)
            .into_iter()
            .map(|e| e.id.clone())
            .collect()
    };
    assert_eq!(ids(None), ["a", "b", "d"]);
    assert_eq!(ids(Some(1)), ["a", "b"]);
    assert!(DownloadRules::episodes_here(&list, "s9", None).is_empty());
}
