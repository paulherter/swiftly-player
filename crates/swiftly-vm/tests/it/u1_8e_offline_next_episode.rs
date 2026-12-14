//! u1-8e: the JSON entry points Apple's shell calls for the offline "next episode" answer with the core rule.

#![allow(clippy::expect_used)]

use swiftly_downloads::{Art, DownloadItem, DownloadState, encode_list};
use swiftly_vm::{download_episode_post, download_following_episode};

fn ep(id: &str, season: Option<i64>, number: Option<i64>) -> DownloadItem {
    let mut e = DownloadItem::new(id, "u1", Art::Episode, id, 1_000, 1.0);
    e.series_identifier = Some("s1".into());
    e.season = season;
    e.episode = number;
    e.state = DownloadState::Done;
    e
}

fn json(list: &[DownloadItem]) -> String {
    String::from_utf8(encode_list(list).expect("encode")).expect("utf8")
}

fn listed(rows: &[(&str, Option<i64>, Option<i64>)]) -> Vec<(String, Option<i64>, Option<i64>)> {
    rows.iter()
        .map(|(i, s, n)| ((*i).to_owned(), *s, *n))
        .collect()
}

#[test]
fn episode_post_walks_by_number_and_skips_a_gap() {
    let list = json(&[
        ep("a", Some(1), Some(1)),
        ep("c", Some(1), Some(5)),
        ep("b", Some(1), Some(3)),
    ]);
    assert_eq!(download_episode_post("a", &list), "b");
    assert_eq!(download_episode_post("b", &list), "c");
    assert_eq!(download_episode_post("c", &list), "");
    assert_eq!(download_episode_post("zz", &list), "");
}

#[test]
fn following_episode_takes_the_next_in_the_server_list_and_never_a_special() {
    let item = json(&[ep("a", Some(1), Some(1))]);
    let all = listed(&[
        ("s", Some(0), Some(1)),
        ("c", Some(1), Some(10)),
        ("b", Some(1), Some(2)),
        ("a", Some(1), Some(1)),
    ]);
    assert_eq!(download_following_episode(&item, &all), "b");
    let last = json(&[ep("c", Some(1), Some(10))]);
    assert_eq!(download_following_episode(&last, &all), "");
    assert_eq!(download_following_episode("not json", &all), "");
}
