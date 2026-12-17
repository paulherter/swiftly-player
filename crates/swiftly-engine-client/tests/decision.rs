//! Table test of the one v1-or-Jellyfin decision.
#![allow(clippy::unwrap_used)]

use swiftly_engine_client::{EngineMethod, required_feature, uses_v1};
use swiftly_jellyfin::EngineSystem;

fn system(product: Option<&str>, features: &[&str]) -> EngineSystem {
    EngineSystem {
        product: product.map(str::to_string),
        features: features.iter().map(|f| (*f).to_string()).collect(),
        ..EngineSystem::default()
    }
}

/// One case: (product, features, [(method, expected)]).
type Case<'a> = (Option<&'a str>, Vec<&'a str>, Vec<(EngineMethod, bool)>);

#[test]
fn decision_table() {
    use EngineMethod::*;
    let engine = Some("swiftly-engine");
    // (product, features, [(method, expected)])
    let cases: Vec<Case> = vec![
        // Not an Engine: nothing goes to v1, whatever it lists.
        (
            None,
            vec!["play-plan", "sync"],
            EngineMethod::ALL.iter().map(|m| (*m, false)).collect(),
        ),
        (
            Some("Jellyfin Server"),
            vec!["sync"],
            vec![(Home, false), (Sync, false)],
        ),
        // Engine with no feature words: the base methods only.
        (
            engine,
            vec![],
            vec![
                (System, true),
                (Login, true),
                (Me, true),
                (Libraries, true),
                (Home, true),
                (Items, true),
                (Item, true),
                (Latest, true),
                (UserDataGet, true),
                (UserDataPatch, true),
                (PlaybackPlan, false),
                (Sync, false),
            ],
        ),
        // One feature turns on exactly its method.
        (
            engine,
            vec!["play-plan"],
            vec![(PlaybackPlan, true), (Sync, false), (Home, true)],
        ),
        (
            engine,
            vec!["sync"],
            vec![(PlaybackPlan, false), (Sync, true)],
        ),
        // Sub-features do not stand in for the plan itself.
        (
            engine,
            vec!["play-plan-segments", "ladder"],
            vec![(PlaybackPlan, false)],
        ),
        // The calls added for the Player: base ones need no word, the rest need theirs.
        (
            engine,
            vec![],
            vec![
                (People, true),
                (Person, true),
                (Extras, true),
                (Search, true),
                (PlaybackCapabilities, false),
                (PlaybackPrepare, false),
                (PlaybackProgress, false),
                (PlaybackStop, false),
                (Bandwidth, false),
                (QuickConnect, false),
                (QuickConnectApprove, false),
                (QuickConnectDeny, false),
            ],
        ),
        (
            engine,
            vec!["play-plan"],
            vec![
                (PlaybackCapabilities, true),
                (PlaybackPrepare, true),
                (PlaybackProgress, true),
                (PlaybackStop, true),
                (Bandwidth, false),
                (QuickConnect, false),
            ],
        ),
        (
            engine,
            vec!["bandwidth-test", "quick-connect"],
            vec![
                (Bandwidth, true),
                (QuickConnect, true),
                (QuickConnectApprove, true),
                (QuickConnectDeny, true),
                (PlaybackProgress, false),
            ],
        ),
        // Full list.
        (
            engine,
            vec!["play-plan", "sync", "quick-connect"],
            vec![(PlaybackPlan, true), (Sync, true)],
        ),
    ];
    for (product, features, expected) in cases {
        let s = system(product, &features);
        for (method, want) in expected {
            assert_eq!(
                uses_v1(&s, method),
                want,
                "{product:?} {features:?} {method:?}"
            );
        }
    }
}

#[test]
fn every_method_has_an_entry() {
    let full = system(
        Some("swiftly-engine"),
        &["play-plan", "sync", "bandwidth-test", "quick-connect"],
    );
    for m in EngineMethod::ALL {
        assert!(uses_v1(&full, m), "{m:?}");
        if let Some(f) = required_feature(m) {
            assert!(
                !uses_v1(&system(Some("swiftly-engine"), &[]), m),
                "{m:?} needs {f}"
            );
        }
    }
}
