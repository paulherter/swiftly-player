//! The app's tab layout as one core state (`app_tabs`): the golden for today's lists, the
//! Downloads / Live TV swap and the selected-tab fallback.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use swiftly_vm::app_tabs::{
    ActiveDownloads, AppTab, AppTabsState, TabInputs, TabLayout, TabsIntent, reduce, tabs_for,
};

use AppTab::{Downloads, LiveTv, Movies, Profile, Search, Series, Start, Watchlist};

/// Compact list notation: S start, M movies, R series, W watchlist, D downloads, L live TV, Q search.
fn parse(s: &str) -> Vec<AppTab> {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            'S' => Start,
            'M' => Movies,
            'R' => Series,
            'W' => Watchlist,
            'D' => Downloads,
            'L' => LiveTv,
            'Q' => Search,
            other => panic!("bad tab letter {other}"),
        })
        .collect()
}

fn set(s: &str) -> BTreeSet<AppTab> {
    parse(s).into_iter().collect()
}

fn standard(wide: bool, watchlist: bool, downloads: bool, hidden: &str) -> TabInputs {
    TabInputs {
        live_available: false,
        live_enabled: true,
        wide,
        watchlist,
        downloads_on: downloads,
        hidden: set(hidden),
        active_downloads: ActiveDownloads(0),
    }
}

fn live(downloads: bool) -> TabInputs {
    TabInputs {
        live_available: true,
        live_enabled: true,
        downloads_on: downloads,
        ..TabInputs::default()
    }
}

fn state(inputs: TabInputs) -> AppTabsState {
    AppTabsState::new(inputs)
}

fn apply(s: AppTabsState, intents: Vec<TabsIntent>) -> AppTabsState {
    intents.into_iter().fold(s, reduce)
}

/// A line-by-line transcription of `Region.visibleOnes` (`Sources/Shared/Style.swift:2225`).
fn swift_visible_ones(
    downloads: bool,
    wide: bool,
    watchlist: bool,
    hidden: &BTreeSet<AppTab>,
) -> Vec<AppTab> {
    let mut list = vec![Start, Movies, Series];
    if wide && watchlist {
        list.push(Watchlist);
    }
    if downloads {
        list.push(Downloads);
    }
    list.push(Search);
    list.into_iter().filter(|t| !hidden.contains(t)).collect()
}

/// The six places the Swift `Region` knows.
const SIX: [AppTab; 6] = [Start, Movies, Series, Search, Downloads, Watchlist];
const EVERY: [AppTab; 8] = [
    Start, Movies, Series, Watchlist, Downloads, LiveTv, Search, Profile,
];

#[test]
fn golden_standard_lists_equal_the_swift_logic() {
    // (wide, watchlist, downloads, hidden, expected), written out by hand from the Swift doc and body.
    let rows: &[(bool, bool, bool, &str, &str)] = &[
        // Narrow: the watchlist never appears, whatever the setting says.
        (false, false, false, "", "S M R Q"),
        (false, true, false, "", "S M R Q"),
        (false, false, true, "", "S M R D Q"),
        (false, true, true, "", "S M R D Q"),
        // Wide: the watchlist sits before Downloads, only when switched on.
        (true, false, false, "", "S M R Q"),
        (true, true, false, "", "S M R W Q"),
        (true, false, true, "", "S M R D Q"),
        (true, true, true, "", "S M R W D Q"),
        // Hidden, one at a time, on the fullest list.
        (true, true, true, "S", "M R W D Q"),
        (true, true, true, "M", "S R W D Q"),
        (true, true, true, "R", "S M W D Q"),
        (true, true, true, "W", "S M R D Q"),
        (true, true, true, "D", "S M R W Q"),
        (true, true, true, "Q", "S M R W D"),
        // Hidden entries that are not in the list change nothing.
        (false, true, false, "W", "S M R Q"),
        (false, true, false, "D", "S M R Q"),
        (true, false, true, "W", "S M R D Q"),
        // Several hidden, everything hidden.
        (true, true, true, "SM", "R W D Q"),
        (false, true, true, "SQ", "M R D"),
        (true, true, true, "SMRWDQ", ""),
        (false, false, false, "SMRQ", ""),
    ];
    for &(wide, watchlist, downloads, hidden, expected) in rows {
        let inputs = standard(wide, watchlist, downloads, hidden);
        assert_eq!(
            tabs_for(&inputs),
            parse(expected),
            "wide={wide} watchlist={watchlist} downloads={downloads} hidden={hidden:?}"
        );
        assert_eq!(state(inputs).tabs(), parse(expected));
    }
}

#[test]
fn golden_standard_lists_for_every_combination() {
    // All 2^3 settings times all 2^6 hidden subsets (512 lists) against the transcription.
    let mut checked = 0;
    for bits in 0..8u32 {
        let (wide, watchlist, downloads) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        for mask in 0..64u32 {
            let hidden: BTreeSet<AppTab> = SIX
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, t)| *t)
                .collect();
            let mut inputs = standard(wide, watchlist, downloads, "");
            inputs.hidden = hidden.clone();
            assert_eq!(
                tabs_for(&inputs),
                swift_visible_ones(downloads, wide, watchlist, &hidden),
                "wide={wide} watchlist={watchlist} downloads={downloads} hidden={hidden:?}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 512);
}

#[test]
fn live_tv_never_shows_without_server_and_setting() {
    for (available, enabled) in [(false, false), (false, true), (true, false)] {
        let inputs = TabInputs {
            live_available: available,
            live_enabled: enabled,
            downloads_on: true,
            ..TabInputs::default()
        };
        assert_eq!(
            tabs_for(&inputs),
            parse("S M R D Q"),
            "{available} {enabled}"
        );
        assert!(matches!(state(inputs).layout(), TabLayout::Standard { .. }));
    }
}

#[test]
fn standard_keeps_downloads_tab_and_its_count() {
    let mut s = state(standard(false, true, true, ""));
    assert_eq!(s.tabs(), parse("S M R D Q"));
    assert_eq!(
        s.layout(),
        TabLayout::Standard {
            downloads_badge: None
        }
    );
    // The count shows while titles are queued or running, exactly as the Downloads tab does today.
    s = reduce(s, TabsIntent::ActiveDownloads(ActiveDownloads(3)));
    assert_eq!(s.tabs(), parse("S M R D Q"));
    assert_eq!(
        s.layout(),
        TabLayout::Standard {
            downloads_badge: Some(3)
        }
    );
    s = reduce(s, TabsIntent::ActiveDownloads(ActiveDownloads(0)));
    assert_eq!(
        s.layout(),
        TabLayout::Standard {
            downloads_badge: None
        }
    );
    // No Downloads tab (setting off or hidden): no badge anywhere.
    let off = apply(
        state(standard(false, true, false, "")),
        vec![TabsIntent::ActiveDownloads(ActiveDownloads(2))],
    );
    assert_eq!(
        off.layout(),
        TabLayout::Standard {
            downloads_badge: None
        }
    );
    let hidden = apply(
        state(standard(false, true, true, "D")),
        vec![TabsIntent::ActiveDownloads(ActiveDownloads(2))],
    );
    assert_eq!(
        hidden.layout(),
        TabLayout::Standard {
            downloads_badge: None
        }
    );
}

#[test]
fn live_tv_moves_downloads_into_profile_with_badge() {
    let mut s = state(live(true));
    // Live TV takes the Downloads slot; Downloads is no tab any more.
    assert_eq!(s.tabs(), parse("S M R L Q"));
    assert_eq!(
        s.layout(),
        TabLayout::WithLiveTv {
            profile_badge: None
        }
    );
    for n in [1, 4, 250] {
        s = reduce(s, TabsIntent::ActiveDownloads(ActiveDownloads(n)));
        assert_eq!(
            s.layout(),
            TabLayout::WithLiveTv {
                profile_badge: Some(n)
            }
        );
        assert_eq!(s.tabs(), parse("S M R L Q"));
    }
    s = reduce(s, TabsIntent::ActiveDownloads(ActiveDownloads(0)));
    assert_eq!(
        s.layout(),
        TabLayout::WithLiveTv {
            profile_badge: None
        }
    );
    // Live TV is shown whether or not downloads are on; without downloads there is nothing to count.
    let no_dl = apply(
        state(live(false)),
        vec![TabsIntent::ActiveDownloads(ActiveDownloads(5))],
    );
    assert_eq!(no_dl.tabs(), parse("S M R L Q"));
    assert_eq!(
        no_dl.layout(),
        TabLayout::WithLiveTv {
            profile_badge: None
        }
    );
    // Wide: Live TV sits where Downloads sat, after the watchlist.
    let wide = TabInputs {
        wide: true,
        ..live(true)
    };
    assert_eq!(tabs_for(&wide), parse("S M R W L Q"));
}

#[test]
fn switch_both_ways_keeps_or_moves_selection() {
    // Live TV off -> on.
    for (selected, expected) in [
        (Start, Start),
        (Movies, Movies),
        (Series, Series),
        (Search, Search),
        (Profile, Profile),
        (Downloads, Profile), // the tab moved into the profile
    ] {
        let s = apply(
            state(standard(false, true, true, "")),
            vec![
                TabsIntent::Select(selected),
                TabsIntent::LiveAvailability(true),
            ],
        );
        assert!(matches!(s.layout(), TabLayout::WithLiveTv { .. }));
        assert_eq!(s.selected(), expected, "off -> on from {selected:?}");
    }
    // Live TV on -> off.
    for (selected, expected) in [
        (Start, Start),
        (Series, Series),
        (Search, Search),
        (Profile, Profile),
        (LiveTv, Start), // the tab vanished
    ] {
        let s = apply(
            state(live(true)),
            vec![TabsIntent::Select(selected), TabsIntent::LiveEnabled(false)],
        );
        assert!(matches!(s.layout(), TabLayout::Standard { .. }));
        assert_eq!(s.selected(), expected, "on -> off from {selected:?}");
    }
    // Server loses Live TV: same as switching it off.
    let s = apply(
        state(live(true)),
        vec![
            TabsIntent::Select(LiveTv),
            TabsIntent::LiveAvailability(false),
        ],
    );
    assert_eq!(s.selected(), Start);
    // Round trip with Downloads: on, off again: it does not jump back by itself.
    let s = apply(
        state(standard(false, true, true, "")),
        vec![
            TabsIntent::Select(Downloads),
            TabsIntent::LiveAvailability(true),
            TabsIntent::LiveAvailability(false),
        ],
    );
    assert_eq!(s.selected(), Profile);
}

#[test]
fn selection_falls_back_when_its_tab_vanishes_for_other_reasons() {
    let s = apply(
        state(standard(true, true, true, "")),
        vec![TabsIntent::Select(Watchlist), TabsIntent::Wide(false)],
    );
    assert_eq!(s.selected(), Start);
    let s = apply(
        state(standard(false, true, true, "")),
        vec![
            TabsIntent::Select(Downloads),
            TabsIntent::DownloadsOn(false),
        ],
    );
    assert_eq!(s.selected(), Start);
    let s = apply(
        state(standard(false, true, true, "")),
        vec![TabsIntent::Select(Movies), TabsIntent::Hidden(set("M"))],
    );
    assert_eq!(s.selected(), Start);
    // A selection that is not offered is not taken.
    let s = apply(
        state(standard(false, true, false, "")),
        vec![TabsIntent::Select(LiveTv)],
    );
    assert_eq!(s.selected(), Start);
    let s = apply(state(live(true)), vec![TabsIntent::Select(Downloads)]);
    assert_eq!(s.selected(), Profile);
}

/// One row: start inputs, one intent, the expected list and layout afterwards.
struct Row {
    name: &'static str,
    start: TabInputs,
    intent: TabsIntent,
    tabs: &'static str,
    layout: TabLayout,
}

fn row(
    name: &'static str,
    start: TabInputs,
    intent: TabsIntent,
    tabs: &'static str,
    layout: TabLayout,
) -> Row {
    Row {
        name,
        start,
        intent,
        tabs,
        layout,
    }
}

#[test]
fn every_input_in_both_states() {
    let wide_standard = || standard(true, true, true, "");
    let wide_live = || TabInputs {
        wide: true,
        ..live(true)
    };
    let std_ = |d| TabLayout::Standard { downloads_badge: d };
    let with = |b| TabLayout::WithLiveTv { profile_badge: b };
    let n = ActiveDownloads;
    let rows = vec![
        // ---- Standard ----
        row(
            "std wide off",
            wide_standard(),
            TabsIntent::Wide(false),
            "S M R D Q",
            std_(None),
        ),
        row(
            "std watchlist off",
            wide_standard(),
            TabsIntent::Watchlist(false),
            "S M R D Q",
            std_(None),
        ),
        row(
            "std downloads off",
            wide_standard(),
            TabsIntent::DownloadsOn(false),
            "S M R W Q",
            std_(None),
        ),
        row(
            "std hide search",
            wide_standard(),
            TabsIntent::Hidden(set("Q")),
            "S M R W D",
            std_(None),
        ),
        row(
            "std active 2",
            wide_standard(),
            TabsIntent::ActiveDownloads(n(2)),
            "S M R W D Q",
            std_(Some(2)),
        ),
        row(
            "std live setting off is a no-op",
            wide_standard(),
            TabsIntent::LiveEnabled(false),
            "S M R W D Q",
            std_(None),
        ),
        row(
            "std live available",
            wide_standard(),
            TabsIntent::LiveAvailability(true),
            "S M R W L Q",
            with(None),
        ),
        // ---- WithLiveTv ----
        row(
            "live wide off",
            wide_live(),
            TabsIntent::Wide(false),
            "S M R L Q",
            with(None),
        ),
        row(
            "live watchlist off",
            wide_live(),
            TabsIntent::Watchlist(false),
            "S M R L Q",
            with(None),
        ),
        row(
            "live downloads off keeps Live TV",
            wide_live(),
            TabsIntent::DownloadsOn(false),
            "S M R W L Q",
            with(None),
        ),
        row(
            "live hide live tv",
            wide_live(),
            TabsIntent::Hidden(set("L")),
            "S M R W Q",
            with(None),
        ),
        row(
            "live hide downloads changes nothing",
            wide_live(),
            TabsIntent::Hidden(set("D")),
            "S M R W L Q",
            with(None),
        ),
        row(
            "live active 7",
            wide_live(),
            TabsIntent::ActiveDownloads(n(7)),
            "S M R W L Q",
            with(Some(7)),
        ),
        row(
            "live setting off",
            wide_live(),
            TabsIntent::LiveEnabled(false),
            "S M R W D Q",
            std_(None),
        ),
        row(
            "live unavailable",
            wide_live(),
            TabsIntent::LiveAvailability(false),
            "S M R W D Q",
            std_(None),
        ),
    ];
    for r in rows {
        let s = apply(state(r.start), vec![r.intent]);
        assert_eq!(s.tabs(), parse(r.tabs), "{}", r.name);
        assert_eq!(s.layout(), r.layout, "{}", r.name);
    }
}

#[test]
fn badge_survives_a_layout_switch() {
    let s = apply(
        state(standard(false, true, true, "")),
        vec![TabsIntent::ActiveDownloads(ActiveDownloads(3))],
    );
    assert_eq!(
        s.layout(),
        TabLayout::Standard {
            downloads_badge: Some(3)
        }
    );
    let s = reduce(s, TabsIntent::LiveAvailability(true));
    assert_eq!(
        s.layout(),
        TabLayout::WithLiveTv {
            profile_badge: Some(3)
        }
    );
    let s = reduce(s, TabsIntent::LiveEnabled(false));
    assert_eq!(
        s.layout(),
        TabLayout::Standard {
            downloads_badge: Some(3)
        }
    );
}

#[test]
fn exhaustive_invariants() {
    // Every input combination: the selection is always offered, Downloads and Live TV never share
    // the bar, Live TV is in the bar only with the layout that has it, the bar has no duplicates.
    let mut cases = 0u32;
    for bits in 0..32u32 {
        let (available, enabled, wide, watchlist, downloads) = (
            bits & 1 != 0,
            bits & 2 != 0,
            bits & 4 != 0,
            bits & 8 != 0,
            bits & 16 != 0,
        );
        for mask in 0..256u32 {
            let hidden: BTreeSet<AppTab> = EVERY
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, t)| *t)
                .collect();
            for n in [0, 1, 9] {
                let inputs = TabInputs {
                    live_available: available,
                    live_enabled: enabled,
                    wide,
                    watchlist,
                    downloads_on: downloads,
                    hidden: hidden.clone(),
                    active_downloads: ActiveDownloads(n),
                };
                let live_on = available && enabled;
                for sel in EVERY {
                    let s = reduce(state(inputs.clone()), TabsIntent::Select(sel));
                    let tabs = s.tabs();
                    let unique: BTreeSet<_> = tabs.iter().collect();
                    assert_eq!(unique.len(), tabs.len());
                    assert!(!tabs.contains(&Profile));
                    assert!(!(tabs.contains(&Downloads) && tabs.contains(&LiveTv)));
                    assert_eq!(matches!(s.layout(), TabLayout::WithLiveTv { .. }), live_on);
                    if live_on {
                        assert!(!tabs.contains(&Downloads));
                    } else {
                        assert!(!tabs.contains(&LiveTv));
                    }
                    let picked = s.selected();
                    assert!(
                        picked == Profile || tabs.contains(&picked),
                        "{inputs:?} {sel:?} -> {picked:?}"
                    );
                    // Selecting what is offered keeps it.
                    if tabs.contains(&sel) || sel == Profile {
                        assert_eq!(picked, sel);
                    }
                    // Selecting the result again changes nothing.
                    assert_eq!(reduce(s.clone(), TabsIntent::Select(picked)), s);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 32 * 256 * 3 * 8);
}

// ---- the last known "server offers Live TV", kept per server while it is unreachable ----

mod remembered_offer {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use swiftly_livetv::GuideFailure;
    use swiftly_vm::app_tabs::{OfferStore, live_offer_scope, resolve_live_offer};

    #[derive(Default)]
    struct Mem(Mutex<BTreeMap<String, Vec<u8>>>);
    impl OfferStore for Mem {
        fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(key).cloned()
        }
        fn set(&self, key: &str, value: Vec<u8>) {
            self.0.lock().unwrap().insert(key.to_owned(), value);
        }
    }

    #[test]
    fn unreachable_server_keeps_the_last_known_offer() {
        let kv = Mem::default();
        assert!(resolve_live_offer(&kv, "http://a", &Ok(true)));
        // Cold start offline: the same server, now unreachable.
        assert!(resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::Offline)
        ));
        assert!(resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::Server)
        ));
        assert!(resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::Unreadable)
        ));
        // A token the server dropped says nothing about Live TV: the stored offer stands.
        assert!(resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::SessionExpired)
        ));
    }

    #[test]
    fn memory_is_per_server_and_unknown_means_off() {
        let kv = Mem::default();
        assert!(resolve_live_offer(&kv, "http://a", &Ok(true)));
        assert!(!resolve_live_offer(
            &kv,
            "http://b",
            &Err(GuideFailure::Offline)
        ));
    }

    #[test]
    fn a_real_answer_replaces_the_memory() {
        let kv = Mem::default();
        assert!(resolve_live_offer(&kv, "http://a", &Ok(true)));
        assert!(!resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::NoLiveTv)
        ));
        assert!(!resolve_live_offer(
            &kv,
            "http://a",
            &Err(GuideFailure::Offline)
        ));
        assert!(!resolve_live_offer(&kv, "http://a", &Ok(false)));
    }

    #[test]
    fn memory_is_per_user_on_one_server() {
        // Profile one has Live TV; profile two (same server) does not. When the server cannot be reached,
        // profile two must not inherit profile one's "offered".
        let kv = Mem::default();
        let one = live_offer_scope("http://a", "u1");
        let two = live_offer_scope("http://a", "u2");
        assert!(resolve_live_offer(&kv, &one, &Ok(true)));
        assert!(!resolve_live_offer(
            &kv,
            &two,
            &Err(GuideFailure::Offline)
        ));
        assert!(!resolve_live_offer(&kv, &two, &Ok(false)));
        // And profile one keeps its own answer.
        assert!(resolve_live_offer(
            &kv,
            &one,
            &Err(GuideFailure::Offline)
        ));
    }
}
