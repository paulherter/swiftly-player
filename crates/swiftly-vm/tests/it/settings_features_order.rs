//! The group "Funktionen" has one order. Two lists show it: the settings sections (`SettingsVm::sections`, read by the
//! profile on iPhone, iPad and Mac) and the profile page of the tree (`build_tree`). Downloads stands first in both.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_l10n::{Locale, Translator};
use swiftly_settings::{MemoryStore, Settings};
use swiftly_vm::settings_tree::{PageId, TreeInput, build_tree};
use swiftly_vm::{Capabilities, Platform, SettingsContext, SettingsVm};

fn context(platform: Platform, downloads: bool) -> SettingsContext {
    SettingsContext {
        platform,
        capabilities: Capabilities {
            downloads,
            ..Capabilities::ALL
        },
        ..SettingsContext::default()
    }
}

/// The keys of "Funktionen" as the settings sections list them.
fn from_sections(ctx: SettingsContext) -> Vec<String> {
    let vm = SettingsVm::new(MemoryStore::new(), Locale::parse("de"), ctx, |_| {});
    let part = vm.sections();
    let group = part.sections.iter().find(|s| s.title_key == "Funktionen");
    let rows = &group.expect("the sections have Funktionen").rows;
    rows.iter().map(|r| r.key.to_string()).collect()
}

/// The keys of "Funktionen" as the profile page of the tree lists them.
fn from_tree(ctx: SettingsContext) -> Vec<String> {
    let input = TreeInput {
        ctx,
        live_tv: true,
        ..TreeInput::default()
    };
    let pages = build_tree(
        &Settings::new(MemoryStore::new()),
        &Translator::new(Locale::parse("de")),
        &input,
    );
    let profile = pages.iter().find(|p| p.id == PageId::Profile);
    let sections = &profile.expect("the tree has a profile").sections;
    let group = sections.iter().find(|s| s.title == "Funktionen");
    let rows = &group.expect("the profile has Funktionen").rows;
    rows.iter().map(|r| r.key.clone()).collect()
}

#[test]
fn downloads_is_first_in_both_lists() {
    for platform in [Platform::Phone, Platform::Tablet, Platform::Desktop] {
        let sections = from_sections(context(platform, true));
        assert_eq!(
            sections,
            ["downloadsAn", "liveAktiv", "swiftlyConnect"],
            "{platform:?}"
        );
        assert_eq!(from_tree(context(platform, true)), sections, "{platform:?}");
    }
}

#[test]
fn a_tv_has_no_downloads_in_both_lists() {
    let sections = from_sections(context(Platform::Tv, false));
    assert_eq!(sections, ["liveAktiv", "swiftlyConnect"]);
    assert_eq!(from_tree(context(Platform::Tv, false)), sections);
}
