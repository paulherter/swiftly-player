//! `search_programs`: titles and episode titles, folded, airing now before later, hidden channels out.

use swiftly_livetv::search::{SearchRow, search_programs};
use swiftly_livetv::{Channel, Program, TuneRef};

const NOW: i64 = 1_000_000_000_000;
const MIN: i64 = 60_000;

fn ch(id: &str, hidden: bool) -> Channel {
    let mut c = Channel::new(
        id,
        id,
        id,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    );
    c.hidden = hidden;
    c
}

fn p(id: &str, channel: &str, from: i64, to: i64, title: &str) -> Program {
    Program::new(id, channel, NOW + from * MIN, NOW + to * MIN, title)
}

#[test]
fn query_tat_finds_tatort_airing_before_later_and_skips_hidden_channels() {
    let (a, b, c) = (ch("1", false), ch("2", false), ch("3", true));
    let airing = p("a", "1", -10, 50, "Tatort");
    let later = p("b", "2", 30, 90, "Tatort Münster");
    let hidden = p("c", "3", -10, 50, "Tatort Archiv");
    let past = p("d", "2", -90, -30, "Tatort gestern");
    let rows = [
        SearchRow {
            channel: &b,
            programs: vec![&later, &past],
        },
        SearchRow {
            channel: &a,
            programs: vec![&airing],
        },
        SearchRow {
            channel: &c,
            programs: vec![&hidden],
        },
    ];
    let hits = search_programs(&rows, "Tat", NOW);
    assert_eq!(
        hits.airing
            .iter()
            .map(|h| h.program.id.0.as_str())
            .collect::<Vec<_>>(),
        ["a"]
    );
    assert_eq!(
        hits.later
            .iter()
            .map(|h| h.program.id.0.as_str())
            .collect::<Vec<_>>(),
        ["b"]
    );
}

#[test]
fn episode_titles_match_and_title_prefix_ranks_first() {
    let a = ch("1", false);
    let sub = p("x", "1", -5, 5, "Abendkrimi");
    let mut sub = sub;
    sub.episode_title = Some("Tatsachen".to_owned());
    let word = p("y", "1", -4, 4, "Der große Tatort");
    let prefix = p("z", "1", -3, 3, "Tatort");
    let rows = [SearchRow {
        channel: &a,
        programs: vec![&sub, &word, &prefix],
    }];
    let hits = search_programs(&rows, "tat", NOW);
    let ids: Vec<_> = hits
        .airing
        .iter()
        .map(|h| h.program.id.0.as_str())
        .collect();
    assert_eq!(ids, ["z", "y", "x"]);
}

#[test]
fn an_empty_or_unmatched_query_gives_empty_lists() {
    let a = ch("1", false);
    let prog = p("a", "1", -1, 1, "Tatort");
    let rows = [SearchRow {
        channel: &a,
        programs: vec![&prog],
    }];
    for q in ["", "   ", "xyz"] {
        let hits = search_programs(&rows, q, NOW);
        assert!(hits.airing.is_empty() && hits.later.is_empty(), "{q:?}");
    }
}
