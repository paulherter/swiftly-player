//! The four merged pickers of the settings tree map losslessly onto the stored keys (CORE-PLAN decision 2):
//! `to_keys(from_keys(k), k) == k` for every stored state, plus the named cases.

use proptest::prelude::*;
use swiftly_vm::settings_tree::derived::{
    Quality, QualityKeys, RewatchChoice, RewatchKeys, SkipPair, SubtitleChoice, SubtitleKeys,
};

proptest! {
    #[test]
    fn quality_roundtrips(direct_play in any::<bool>(), limit in 0i64..200) {
        let k = QualityKeys { direct_play, limit_mbit: limit };
        prop_assert_eq!(Quality::from_keys(&k).to_keys(&k), k);
    }

    #[test]
    fn skip_roundtrips(back in 0i64..600, forward in 0i64..600) {
        let p = SkipPair::from_keys(back, forward);
        prop_assert_eq!(p.to_keys(), (back, forward));
        prop_assert_eq!(SkipPair::parse(&p.value()), Some(p));
    }

    #[test]
    fn subtitles_roundtrip(language in "[a-z]{0,3}", auto in any::<bool>()) {
        let k = SubtitleKeys { language, auto };
        prop_assert_eq!(SubtitleChoice::from_keys(&k).to_keys(&k), k);
    }

    #[test]
    fn rewatch_roundtrips(offered in any::<bool>(), days in 0i64..=1000) {
        let k = RewatchKeys { offered, max_days: days };
        prop_assert_eq!(RewatchChoice::from_keys(&k).to_keys(), k);
    }
}

#[test]
fn quality_names_the_old_pair() {
    let k = |d, l| QualityKeys {
        direct_play: d,
        limit_mbit: l,
    };
    assert_eq!(Quality::from_keys(&k(true, 0)), Quality::Original);
    assert_eq!(Quality::from_keys(&k(true, 8)), Quality::Original);
    assert_eq!(Quality::from_keys(&k(false, 0)), Quality::Automatic);
    assert_eq!(Quality::from_keys(&k(false, 20)), Quality::Mbit(20));
    // Original keeps the limit the user had before, so switching back restores it.
    assert_eq!(Quality::Original.to_keys(&k(false, 8)), k(true, 8));
    assert_eq!(Quality::Automatic.to_keys(&k(true, 8)), k(false, 0));
    assert_eq!(Quality::Mbit(4).to_keys(&k(true, 8)), k(false, 4));
}

#[test]
fn a_server_that_cannot_convert_shows_original_only() {
    let k = QualityKeys {
        direct_play: false,
        limit_mbit: 8,
    };
    assert_eq!(Quality::from_keys_for(&k, false), Quality::Original);
    assert_eq!(Quality::options(false), vec![Quality::Original]);
    assert_eq!(
        Quality::options(true),
        vec![
            Quality::Original,
            Quality::Automatic,
            Quality::Mbit(80),
            Quality::Mbit(40),
            Quality::Mbit(20),
            Quality::Mbit(8),
            Quality::Mbit(4)
        ]
    );
}

#[test]
fn a_stored_value_outside_the_presets_stays_selectable() {
    assert!(Quality::options_with(true, Quality::Mbit(12)).contains(&Quality::Mbit(12)));
    assert!(
        SkipPair::options_with(SkipPair::from_keys(20, 45)).contains(&SkipPair::from_keys(20, 45))
    );
    assert_eq!(SkipPair::PRESETS[0], SkipPair::from_keys(10, 10));
}

/// F-593: what 1.1.1 offered and people had chosen (10/30 was its default) can be picked again, once each.
#[test]
fn the_choices_of_1_1_1_are_offered() {
    for (back, forward) in [(10, 30), (30, 30), (60, 60)] {
        let p = SkipPair::from_keys(back, forward);
        assert!(SkipPair::PRESETS.contains(&p));
        assert_eq!(SkipPair::options_with(p), SkipPair::PRESETS.to_vec());
    }
    for limit in [40_i64, 80] {
        let q = Quality::Mbit(limit);
        assert_eq!(Quality::parse(&q.value()), Some(q));
        assert_eq!(Quality::options_with(true, q), Quality::options(true));
    }
}

#[test]
fn subtitles_name_the_old_pair() {
    let k = |l: &str, a| SubtitleKeys {
        language: l.into(),
        auto: a,
    };
    assert_eq!(
        SubtitleChoice::from_keys(&k("", true)),
        SubtitleChoice::Automatic
    );
    assert_eq!(
        SubtitleChoice::from_keys(&k("de", true)),
        SubtitleChoice::Language("de".into())
    );
    assert_eq!(
        SubtitleChoice::from_keys(&k("de", false)),
        SubtitleChoice::Off
    );
    // Off keeps the language, a language switches automatic on (as the old row did).
    assert_eq!(SubtitleChoice::Off.to_keys(&k("de", true)), k("de", false));
    assert_eq!(
        SubtitleChoice::Language("fr".into()).to_keys(&k("", false)),
        k("fr", true)
    );
    assert_eq!(
        SubtitleChoice::Automatic.to_keys(&k("de", false)),
        k("", true)
    );
}

#[test]
fn rewatch_clamps_days_like_jellyfin_web() {
    let k = RewatchKeys {
        offered: true,
        max_days: 5000,
    };
    assert_eq!(RewatchChoice::from_keys(&k).to_keys().max_days, 1000);
    assert_eq!(RewatchChoice::NEVER_HIDE_DAYS, 1000);
}
