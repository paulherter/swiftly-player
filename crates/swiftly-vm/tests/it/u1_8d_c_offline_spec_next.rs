//! u1-8d-c: the core builds the one offline play spec for every shell. Whenever a later finished episode of the same
//! series exists on the device, the spec names it as `next` (the end of the file starts it, with or without a server).

#![allow(clippy::expect_used)]

use proptest::prelude::*;
use std::path::Path;
use swiftly_downloads::{Art, DownloadItem, DownloadState};
use swiftly_vm::offline_player_spec;

fn episode(
    id: usize,
    account: &str,
    series: &str,
    season: i64,
    number: i64,
    done: bool,
) -> DownloadItem {
    let mut e = DownloadItem::new(
        format!("e{id}"),
        account,
        Art::Episode,
        format!("Folge {id}"),
        10,
        1.0,
    );
    e.series_identifier = Some(series.to_owned());
    e.season = Some(season);
    e.episode = Some(number);
    e.container = Some("mkv".into());
    e.state = if done {
        DownloadState::Done
    } else {
        DownloadState::Loads
    };
    e
}

proptest! {
    #[test]
    fn a_later_finished_episode_is_always_the_next(
        rows in proptest::collection::vec((0usize..2, 1i64..4, 1i64..8, any::<bool>(), 0usize..2), 1..14),
        pick in 0usize..14,
    ) {
        let mut seen = std::collections::HashSet::new();
        let list: Vec<DownloadItem> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| seen.insert((r.0, r.1, r.2)))
            .map(|(i, r)| episode(i, if r.4 == 0 { "a" } else { "b" }, if r.0 == 0 { "s1" } else { "s2" }, r.1, r.2, r.3))
            .collect();
        let item = &list[pick % list.len()];
        let later_exists = list.iter().any(|o| {
            o.state == DownloadState::Done
                && o.account == item.account
                && o.series_identifier == item.series_identifier
                && (o.season, o.episode) > (item.season, item.episode)
        });
        let spec = offline_player_spec(item, &list, &Path::new("/tmp").join(item.file_name()), 0.0).expect("spec");
        prop_assert!(spec.downloaded);
        if later_exists {
            prop_assert!(spec.next.is_some(), "a later finished episode exists but the spec has no next");
        }
    }
}
