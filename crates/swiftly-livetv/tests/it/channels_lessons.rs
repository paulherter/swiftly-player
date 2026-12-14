//! Channel-list lessons: zap edges, stable order, sub-channel entry, odd numbers, folded search.

use swiftly_livetv::groups::zap_step;
use swiftly_livetv::number_entry::{Effect, Event, NumberEntry, TIMEOUT_MS, lookup, reduce};
use swiftly_livetv::search::search;
use swiftly_livetv::{Channel, ChannelId, TuneRef};

fn ch(id: &str, number: &str, name: &str) -> Channel {
    Channel::new(
        id,
        number,
        name,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    )
}

fn cid(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}

fn order(ids: &[&str]) -> Vec<ChannelId> {
    ids.iter().map(|s| cid(s)).collect()
}

#[test]
fn zap_with_one_channel_returns_itself() {
    let o = order(&["a"]);
    assert_eq!(zap_step(&o, &cid("a"), 1), Some(cid("a")));
    assert_eq!(zap_step(&o, &cid("a"), -1), Some(cid("a")));
}

#[test]
fn zap_delta_zero_stays_and_big_deltas_wrap() {
    let o = order(&["a", "b", "c"]);
    assert_eq!(zap_step(&o, &cid("b"), 0), Some(cid("b")));
    assert_eq!(zap_step(&o, &cid("a"), 3), Some(cid("a")));
    assert_eq!(zap_step(&o, &cid("a"), 7), Some(cid("b")));
    assert_eq!(zap_step(&o, &cid("a"), -7), Some(cid("c")));
    assert_eq!(zap_step(&o, &cid("a"), i32::MAX), Some(cid("b")));
    assert_eq!(zap_step(&o, &cid("a"), i32::MIN), Some(cid("b")));
}

#[test]
fn zap_over_an_empty_order_is_none() {
    assert_eq!(zap_step(&[], &cid("a"), 0), None);
    assert_eq!(zap_step(&[], &cid("a"), 5), None);
}

#[test]
fn order_ties_break_by_number_then_name_then_id() {
    let a = ch("id-2", "7", "Same");
    let b = ch("id-1", "7", "Same");
    assert_eq!(a.cmp_order(&b, false), std::cmp::Ordering::Greater);
    assert_eq!(b.cmp_order(&a, false), std::cmp::Ordering::Less);
    assert_eq!(a.cmp_order(&a, false), std::cmp::Ordering::Equal);
    let c = ch("id-9", "7", "Aaa");
    assert_eq!(
        c.cmp_order(&b, false),
        std::cmp::Ordering::Less,
        "name beats id"
    );
}

fn type_keys(keys: &[Event], channels: &[Channel]) -> (NumberEntry, Vec<Effect>) {
    let mut state = NumberEntry::Idle;
    let mut all = Vec::new();
    for k in keys {
        let (next, fx) = reduce(&state, k.clone(), channels);
        state = next;
        all.extend(fx);
    }
    (state, all)
}

fn subs() -> Vec<Channel> {
    vec![
        ch("a", "5", "Five"),
        ch("b", "5.1", "Five One"),
        ch("c", "5.2", "Five Two"),
        ch("d", "51", "Fifty-one"),
    ]
}

#[test]
fn number_entry_reaches_a_sub_channel_with_the_separator_key() {
    let (state, shown) = type_keys(
        &[
            Event::Digit(5, 0),
            Event::Separator(10),
            Event::Digit(1, 20),
        ],
        &subs(),
    );
    assert_eq!(shown.last(), Some(&Effect::Show("5.1".to_owned())));
    let (_, fx) = reduce(&state, Event::Tick(20 + TIMEOUT_MS), &subs());
    assert!(fx.contains(&Effect::Select(cid("b"))));
}

#[test]
fn number_entry_separator_rules() {
    // A separator first does nothing; a second separator is ignored.
    let (state, fx) = type_keys(&[Event::Separator(0)], &subs());
    assert_eq!(state, NumberEntry::Idle);
    assert!(fx.is_empty());
    let (_, shown) = type_keys(
        &[
            Event::Digit(5, 0),
            Event::Separator(1),
            Event::Separator(2),
            Event::Digit(2, 3),
        ],
        &subs(),
    );
    assert_eq!(shown.last(), Some(&Effect::Show("5.2".to_owned())));
}

#[test]
fn lookup_prefers_the_exact_text_then_the_prefix() {
    assert_eq!(lookup(&subs(), "5"), Some(cid("a")));
    assert_eq!(lookup(&subs(), "51"), Some(cid("d")), "51 is not 5.1");
    assert_eq!(
        lookup(&subs(), "5."),
        Some(cid("b")),
        "prefix with the separator"
    );
    assert_eq!(lookup(&subs(), "5.3"), None);
}

#[test]
fn channels_without_a_number_sort_last_and_are_still_found_by_search() {
    let mut list = vec![
        ch("x", "", "Mystery Channel"),
        ch("y", "3", "Three"),
        ch("z", "S4", "Special"),
    ];
    list.sort_by(|a, b| a.cmp_order(b, false));
    assert_eq!(list[0].name, "Three");
    assert!(list[1..].iter().any(|c| c.name == "Mystery Channel"));
    assert!(list[1..].iter().any(|c| c.name == "Special"));
    let hits = search(&list, "mystery");
    assert_eq!(hits.len(), 1);
    assert_eq!(list[hits[0]].name, "Mystery Channel");
}

#[test]
fn search_folds_diacritics_and_unicode_case() {
    let list = vec![
        ch("1", "1", "France 24 Française"),
        ch("2", "2", "Straße TV"),
        ch("3", "3", "ÉCRAN Plus"),
        ch("4", "5.1", "Sub One"),
    ];
    assert_eq!(search(&list, "francaise"), vec![0]);
    assert_eq!(search(&list, "FRANÇAISE"), vec![0]);
    assert_eq!(search(&list, "strasse"), vec![1]);
    assert_eq!(search(&list, "STRAßE"), vec![1]);
    assert_eq!(search(&list, "ecran"), vec![2]);
    assert_eq!(search(&list, "écran"), vec![2]);
    assert_eq!(search(&list, "5.1"), vec![3]);
}
