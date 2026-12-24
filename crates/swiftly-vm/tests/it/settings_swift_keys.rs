//! Every settings row the Apple pages ask the core for by its key (`feed.row("…")`, `coreToggle("…")`, …) has to be one the
//! core builds on that device. A page draws nothing for a key the core does not build, so a missing row is silent: the
//! switch "Weiterschauen und Nächste Folge in einer Reihe" stood in the page's code and was never on the page.
//! The keys are read from the Swift files, not copied here.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use swiftly_l10n::Locale;
use swiftly_settings::MemoryStore;
use swiftly_vm::{Capabilities, Platform, SettingsContext, SettingsVm};

/// Asked for although the core does not build it for Apple: (key, why). An entry that is built again has to go.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "utGroesse",
        "LiveRun.swift only: a debug run writes the subtitle look by key, it draws no row",
    ),
    (
        "utFarbe",
        "LiveRun.swift only: a debug run writes the subtitle look by key, it draws no row",
    ),
];

/// Every `.swift` file under `dir`.
fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the Swift sources").flatten() {
        let path = entry.path();
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

/// The text literals right after each `call(` in `text`.
fn literals(text: &str, call: &str) -> Vec<String> {
    let open = format!("{call}(\"");
    text.match_indices(&open)
        .filter(|(at, _)| {
            // `xfeed.row(` or `otherRow(` is another name.
            !text[..*at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .filter_map(|(at, _)| {
            let rest = &text[at + open.len()..];
            rest.find('"').map(|end| rest[..end].to_owned())
        })
        .collect()
}

/// The page's own helpers that take a key and look the row up: `func NAME(_ key: String …` with `feed.row(key)` in it.
fn helpers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split("func ").skip(1) {
        let Some((name, rest)) = part.split_once('(') else {
            continue;
        };
        let body: String = rest.lines().take(8).collect::<Vec<_>>().join("\n");
        if rest.starts_with("_ key: String") && body.contains("feed.row(key)") {
            out.push(name.to_owned());
        }
    }
    out
}

/// Key -> the files that ask for it, below the given folders of `Sources`.
fn asked(folders: &[&str]) -> BTreeMap<String, BTreeSet<String>> {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Sources");
    let mut files = Vec::new();
    for folder in folders {
        swift_files(&sources.join(folder), &mut files);
    }
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a Swift file");
        if !text.contains("feed.") {
            continue;
        }
        let mut calls: Vec<String> = [
            "row",
            "binding",
            "shown",
            "options",
            "choices",
            "title",
            "titleString",
            "under",
            "isOn",
            "setSwitch",
            "choose",
        ]
        .iter()
        .map(|m| format!("feed.{m}"))
        .collect();
        calls.extend(helpers(&text));
        for call in calls {
            for key in literals(&text, &call) {
                out.entry(key)
                    .or_default()
                    .insert(file.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    out
}

/// The keys the core builds on `platform` when the server, the account and the player can do everything.
fn built(platform: Platform) -> BTreeSet<String> {
    let library = |id: &str| swiftly_model::Item {
        id: id.into(),
        name: id.into(),
        collection_type: Some("movies".into()),
        ..swiftly_model::Item::default()
    };
    let vm = SettingsVm::new(
        MemoryStore::new(),
        Locale::parse("de"),
        SettingsContext {
            platform,
            capabilities: Capabilities {
                downloads: platform != Platform::Tv,
                ..Capabilities::ALL
            },
            server: "srv".into(),
            can_convert: true,
            watchers_plugin: true,
            landscape_lock_possible: platform == Platform::Phone,
            seerr_connected: true,
            buffer_level_honoured: true,
            title_logo_honoured: true,
            libraries: vec![library("a"), library("b")],
            ..SettingsContext::default()
        },
        |_| {},
    );
    vm.sections()
        .sections
        .iter()
        .flat_map(|s| s.rows.iter().map(|r| r.key.to_owned()))
        .collect()
}

#[test]
fn every_row_an_apple_page_asks_for_is_built_on_that_device() {
    let touch = asked(&["Shared", "iOS"]);
    let tv = asked(&["tvOS"]);
    assert!(
        touch.len() >= 8 && tv.len() >= 10,
        "the scan finds the pages' keys: {touch:?} {tv:?}"
    );
    let mut missing = Vec::new();
    // The Mac app is the iPad's page.
    for (platform, keys) in [
        (Platform::Phone, &touch),
        (Platform::Tablet, &touch),
        (Platform::Tv, &tv),
    ] {
        let built = built(platform);
        for (key, files) in keys {
            let left_out = LEFT_OUT.iter().any(|(k, _)| k == key);
            if !built.contains(key) && !left_out {
                missing.push(format!("{platform:?}: {key} (asked in {files:?})"));
            }
            assert!(
                !(built.contains(key) && left_out),
                "{platform:?}: {key} is built now, take it out of LEFT_OUT"
            );
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
