//! Ports of `SettingsSyncTests.swift` and `SettingsSyncStableTextTests.swift`.

use std::collections::BTreeMap;
use swiftly_settings::sync::*;
use swiftly_settings::{KeyValueStore, MemoryStore};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn values_run_through_text_without_loss() {
    let samples: Vec<(SyncValue, Kind)> = vec![
        (SyncValue::Bool(true), Kind::Bool),
        (SyncValue::Bool(false), Kind::Bool),
        (SyncValue::Int(30), Kind::Int),
        (SyncValue::Text("deu".into()), Kind::Text),
        (SyncValue::Text(String::new()), Kind::Text),
        (SyncValue::List(vec!["a".into(), "b".into()]), Kind::List),
        (SyncValue::List(vec![]), Kind::List),
        (SyncValue::List(vec!["a/b".into()]), Kind::List),
        (SyncValue::Json(br#"[{"id":"1"}]"#.to_vec()), Kind::Json),
    ];
    for (value, kind) in samples {
        assert_eq!(SyncValue::decode(&value.encoded(), kind), Some(value));
    }
    // Swift's JSONEncoder escapes the slash.
    assert_eq!(SyncValue::List(vec!["a/b".into()]).encoded(), r#"["a\/b"]"#);
}

#[test]
fn unfitting_values_are_rejected() {
    assert_eq!(SyncValue::decode("ja", Kind::Bool), None);
    assert_eq!(SyncValue::decode("-5", Kind::Int), None);
    assert_eq!(SyncValue::decode("99999", Kind::Int), None);
    assert_eq!(SyncValue::decode("nicht json", Kind::List), None);
    assert_eq!(SyncValue::decode("{", Kind::Json), None);
    assert_eq!(SyncValue::decode("5", Kind::Json), None);
}

#[test]
fn subtitle_look_travels_as_one_json_value() {
    let look = br#"{"size":"large","colour":"yellow","shadow":true}"#.to_vec();
    let values = BTreeMap::from([("utAussehen".to_owned(), SyncValue::Json(look.clone()))]);
    let sent = fields_for(&values, 5);
    let back = remote_from(&sent);
    assert_eq!(back.values.get("utAussehen"), Some(&SyncValue::Json(look)));
}

#[test]
fn foreign_keys_stay_outside() {
    let r = remote_from(&map(&[
        ("swiftly.vorSek", "45"),
        ("swiftly.changed", "2000"),
        ("homesection0", "latestmedia"),
        ("swiftly.unbekannt", "x"),
    ]));
    assert_eq!(
        r.values,
        BTreeMap::from([("vorSek".to_owned(), SyncValue::Int(45))])
    );
    assert!(r.present());
    assert_eq!(r.changed, Some(2000));
}

#[test]
fn who_wins() {
    let (t, older) = (1000_i64, 500_i64);
    let none = Remote::default();
    let theirs = Remote {
        values: BTreeMap::from([("utAuto".to_owned(), SyncValue::Bool(true))]),
        changed: Some(t),
    };
    assert_eq!(decide(&none, Some(t), false), Decision::Push);
    assert_eq!(decide(&theirs, Some(older), false), Decision::Apply);
    assert_eq!(decide(&theirs, None, false), Decision::Apply);
    assert_eq!(decide(&theirs, Some(t), false), Decision::Nothing);
    assert_eq!(decide(&theirs, Some(t + 5000), false), Decision::Push);
    assert_eq!(decide(&theirs, Some(t + 5000), true), Decision::Apply);
    // Values without a time, or a time without values, are not "present".
    let timeless = Remote {
        values: theirs.values.clone(),
        changed: None,
    };
    assert_eq!(decide(&timeless, Some(t), false), Decision::Push);
    let empty = Remote {
        values: BTreeMap::new(),
        changed: Some(t),
    };
    assert_eq!(decide(&empty, Some(older), false), Decision::Push);
}

#[test]
fn change_time_never_runs_behind_the_server() {
    assert_eq!(change_time(1000, None), 1000);
    assert_eq!(change_time(1000, Some(999)), 1000);
    assert_eq!(change_time(1000, Some(61_000)), 61_001);
    assert_eq!(change_time(1000, Some(1000)), 1001);
}

#[test]
fn writing_keeps_the_rest_of_the_preferences() {
    let body =
        br#"{"Id":"x","SortBy":"DateCreated","CustomPrefs":{"homesection0":"resume","a":null}}"#;
    let copy = DisplayPreferencesCopy::from_body(body).unwrap();
    assert_eq!(copy.custom_prefs(), map(&[("homesection0", "resume")]));
    let out = copy.merged(&map(&[("swiftly.vorSek", "45")]));
    assert_eq!(out["SortBy"], "DateCreated");
    assert_eq!(out["CustomPrefs"]["homesection0"], "resume");
    assert_eq!(out["CustomPrefs"]["swiftly.vorSek"], "45");
    assert!(out["CustomPrefs"].as_object().unwrap().contains_key("a"));
    assert!(DisplayPreferencesCopy::from_body(b"[1]").is_none());
}

#[test]
fn device_name_with_server_suffix_finds_its_entry() {
    assert_eq!(
        entry_for_device_key("startBibliotheken|https://x.de").map(|e| e.name),
        Some("startBibliotheken")
    );
    assert!(entry_for_device_key("nurUeberWLAN").is_none());
    assert!(entry_for_device_key("downloadsAn").is_none());
}

#[test]
fn seerr_newer_connection_wins_and_disconnect_travels() {
    let access = SeerrAccess {
        address: "https://seerr.example".into(),
        cookie: "connect.sid=1".into(),
        headers: vec![],
    };
    let (t1, t2) = (1_000, 2_000);
    let written = seerr_fields(Some(&access), t2);
    let empty = BTreeMap::new();
    // Nothing on the server: push what is here.
    assert_eq!(seerr_step(&empty, None, true), SeerrStep::Push);
    assert_eq!(seerr_step(&empty, None, false), SeerrStep::Nothing);
    // Server newer: take it.
    let adopt = SeerrStep::Adopt {
        access: Some(access.clone()),
        changed: t2,
    };
    assert_eq!(seerr_step(&written, Some(t1), false), adopt);
    assert_eq!(seerr_step(&written, None, false), adopt);
    // Device newer: write it; same time: done.
    let old = seerr_fields(Some(&access), t1);
    assert_eq!(seerr_step(&old, Some(t2), true), SeerrStep::Push);
    assert_eq!(seerr_step(&old, Some(t1), true), SeerrStep::Nothing);
    // A newer disconnect elsewhere disconnects here.
    let gone = seerr_fields(None, t2);
    assert_eq!(
        seerr_step(&gone, Some(t1), true),
        SeerrStep::Adopt {
            access: None,
            changed: t2
        }
    );
    // A device that never synced keeps its old connection against a disconnect.
    assert_eq!(seerr_step(&gone, None, true), SeerrStep::Push);
    // Garbage on the server is no disconnect.
    let mut broken = written.clone();
    broken.insert(SEERR_KEY.to_owned(), "{".to_owned());
    assert_eq!(seerr_step(&broken, None, true), SeerrStep::Push);
}

#[test]
fn seerr_header_is_stored_as_wert_like_swift() {
    let access = SeerrAccess {
        address: "https://s".into(),
        cookie: "c".into(),
        headers: vec![OwnHeader {
            name: "CF-Access".into(),
            value: "v".into(),
        }],
    };
    let text = seerr_fields(Some(&access), 1)[SEERR_KEY].clone();
    assert!(text.contains(r#""wert":"v""#), "{text}");
    assert_eq!(serde_json::from_str::<SeerrAccess>(&text).unwrap(), access);
}

#[test]
fn fields_leave_unset_keys_out_and_carry_time_and_format() {
    let values = BTreeMap::from([
        ("vorSek".to_owned(), SyncValue::Int(45)),
        ("nichtSync".to_owned(), SyncValue::Bool(true)),
    ]);
    let f = fields_for(&values, 1234);
    assert_eq!(f.len(), 3);
    assert_eq!(f["swiftly.vorSek"], "45");
    assert_eq!(f[CHANGED_KEY], "1234");
    assert_eq!(f[FORMAT_KEY], "1");
}

#[test]
fn encoded_text_is_stable() {
    // The 1.1.0 loop: the same data must give the same text every time.
    let doc = br#"[{"id":"a","name":"Filme","collection":false}]"#.to_vec();
    let first = SyncValue::Json(doc.clone()).encoded();
    for _ in 0..500 {
        assert_eq!(SyncValue::Json(doc.clone()).encoded(), first);
    }
    let list = SyncValue::List(vec!["b".into(), "a".into()]);
    assert_eq!(list.encoded(), list.encoded());
}

#[test]
fn collect_asks_with_the_server_suffix_only_where_it_applies() {
    let seen = std::cell::RefCell::new(Vec::new());
    let out = collect("https://x.de", |key, _| {
        seen.borrow_mut().push(key.to_owned());
        (key == "startBibliotheken|https://x.de").then(|| SyncValue::Json(b"[]".to_vec()))
    });
    assert_eq!(out.len(), 1);
    let seen = seen.into_inner();
    assert_eq!(seen.len(), ENTRIES.len());
    assert!(seen.contains(&"vorSek".to_owned()));
    assert!(seen.contains(&"startBibliotheken|https://x.de".to_owned()));
}

/// The Apple apps send and apply only what their own table (`SettingsSync.entries`) names: a key the core syncs but that
/// table misses never leaves an iPhone, iPad, Mac or Apple TV. That is how the closed Seerr arrival cards stayed open on
/// every other device (11.12.). The Swift parity test runs only in an Xcode package run, so the same check runs here,
/// in every core test run. Swiftly Music's keys (`playback.*`, `appearance.*`, `droppedneedleServer`) belong to the
/// Music app, not to the Player's table.
#[test]
fn the_apple_table_names_every_synced_key_of_the_core() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Packages/JellyfinKit/Sources/JellyfinKit/SettingsSync.swift");
    let Ok(swift) = std::fs::read_to_string(&path) else {
        swiftly_test_support::skip!(
            "Packages/JellyfinKit (SettingsSync.swift) is not in this checkout"
        );
    };
    let mut apple = std::collections::BTreeMap::new();
    for line in swift.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(".init(name: \"") else {
            continue;
        };
        let Some((name, rest)) = rest.split_once('"') else {
            continue;
        };
        let kind = rest
            .split("kind: .")
            .nth(1)
            .and_then(|k| k.split(',').next())
            .unwrap_or("");
        let per_server = rest.contains("perServer: true");
        apple.insert(name.to_owned(), (kind.to_owned(), per_server));
    }
    let mut missing = Vec::new();
    for entry in ENTRIES
        .iter()
        .filter(|e| !e.name.contains('.') && e.name != "droppedneedleServer")
    {
        let kind = format!("{:?}", entry.kind).to_lowercase();
        match apple.get(entry.name) {
            Some((k, p)) if *k == kind && *p == entry.per_server => {}
            other => missing.push(format!(
                "{} ({kind}, per server {}): Apple has {other:?}",
                entry.name, entry.per_server
            )),
        }
    }
    assert!(
        missing.is_empty(),
        "the Apple sync table misses or differs on: {missing:#?}"
    );
}

/// Every synced key must be named by the hosts that keep their own list. The Apple list is checked
/// against the core by `SettingsSyncParityTests`; the Android phone's list lives in Kotlin, so it is read
/// as text here. `seerrServer` is carried by the core adapter.
#[test]
fn the_android_phone_names_every_synced_key() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Android/phone/src/main/java/de/paulherter/swiftly");
    let Ok(run) = std::fs::read_to_string(root.join("SettingsSyncRun.kt")) else {
        swiftly_test_support::skip!(
            "Android/phone sources (SettingsSyncRun.kt) are not in this checkout"
        );
    };
    // The Android phone reads the list of synced keys from the core, so it must not keep a hand copy.
    assert!(
        run.contains("settingsSyncEntries()"),
        "SettingsSyncRun.kt must read the synced keys from the core"
    );
    let apply = std::fs::read_to_string(root.join("Settings.kt")).unwrap_or_default();
    // A key no hand-written line handles (a newer core switch) must still reach the phone: `applySynced` ends in a
    // catch-all over the keys it did not read, and the sync run hands it the core's per-server and bool key sets.
    assert!(
        apply.contains("if (name in used) continue")
            && apply.contains("if (rest) { reloadAll(); coreSwitchesTell() }"),
        "Settings.applySynced must end in a catch-all for every synced key it does not handle by hand"
    );
    // One call tells the core its switches and lets the open pages ask again (F-411): it must still reach the core.
    assert!(
        apply.contains("fun coreSwitchesTell() { coreSwitchesChanged?.invoke();"),
        "Settings.coreSwitchesTell must hand the stored switches to the core"
    );
    // Since the sync belongs to a profile (F-405) the core writes the server's values into the phone's store itself: every
    // entry must land under the name the phone reads, and the phone must read its settings again after a run.
    let device = MemoryStore::new();
    let sent: std::collections::BTreeMap<_, _> = ENTRIES
        .iter()
        .filter(|e| e.name != "seerrServer")
        .map(|e| {
            let text = match e.kind {
                Kind::Bool => "true",
                Kind::Int => "20",
                Kind::Text => "x",
                Kind::List => "[\"7\"]",
                Kind::Json => "{\"a\":\"1\"}",
            };
            let value = SyncValue::decode(text, e.kind).expect("a value of the entry's kind");
            (e.name.to_owned(), value)
        })
        .collect();
    let _ = apply_to_store(&device, "|https://jf.test", &sent);
    for entry in ENTRIES.iter().filter(|e| e.name != "seerrServer") {
        let key = if entry.per_server {
            format!("{}|https://jf.test", entry.name)
        } else {
            entry.name.to_owned()
        };
        assert!(device.get(&key).is_some(), "{key} did not reach the store");
    }
    let taken = run
        .split("private fun taken()")
        .nth(1)
        .and_then(|t| t.split("\n    }\n").next())
        .unwrap_or_default();
    assert!(
        run.contains("profileSyncRun(")
            && run.contains("ProfileSyncRan.APPLIED -> {\n                if (isFront) taken()")
            && taken.contains("settings.reloadAll()")
            && taken.contains("app.settings.coreSwitchesTell()"),
        "SettingsSyncRun.kt must let the core write the values and read every setting again afterwards"
    );
    // The same over the real app, store and server answer, key by key.
    let proof = std::fs::read_to_string(
        root.join("../../../../../test/java/de/paulherter/swiftly/ProfileSwitchSyncTest.kt"),
    )
    .unwrap_or_default();
    assert!(
        proof.contains("@Test fun everySyncedSettingReachesTheDevice()"),
        "the phone's own test over every synced key is gone"
    );
    for entry in ENTRIES.iter() {
        if matches!(entry.name, "seerrServer") {
            continue;
        }
        // Pending: these six became synced in wave B (settings plan 1.3), the closed arrival banners and the start order later; the Android hand copy switches to the core's
        // `settings_sync_entries()` in a later wave and then needs no list at all. Remove this skip with that switch.
        if matches!(
            entry.name,
            "technikschild"
                | "leereSerienAusblenden"
                | "gesehenVonAn"
                | "utJeTitel"
                | "tonJeTitel"
                | "loeschenSperren"
                | "seerrArrivalDismissed"
                | "startReihenfolge"
                | "seerrModus"
        ) {
            continue;
        }
        let quoted = format!("\"{}\"", entry.name);
        assert!(
            apply.contains(&quoted),
            "Settings.kt does not apply {}",
            entry.name
        );
    }
}

#[test]
fn dismissed_ids_of_two_devices_merge_as_a_union() {
    let a: Vec<String> = ["1", "5"].map(String::from).to_vec();
    let b: Vec<String> = ["5", "9", "x"].map(String::from).to_vec();
    assert_eq!(union_dismissed(&a, &b), ["1", "5", "9"]);
    assert_eq!(union_dismissed(&b, &a), ["1", "5", "9"]);
}

#[test]
fn an_empty_remote_list_keeps_the_local_ids() {
    let a: Vec<String> = ["3", "2"].map(String::from).to_vec();
    assert_eq!(union_dismissed(&a, &[]), ["2", "3"]);
    assert!(union_dismissed(&[], &[]).is_empty());
}

#[test]
fn the_dismissed_list_keeps_only_the_newest_ids() {
    let many: Vec<String> = (1..=MAX_DISMISSED as i64 + 20)
        .map(|i| i.to_string())
        .collect();
    let out = union_dismissed(&many[..300], &many[100..]);
    assert_eq!(out.len(), MAX_DISMISSED);
    assert_eq!(out.last().map(String::as_str), Some("520"));
    assert_eq!(out.first().map(String::as_str), Some("21"));
}

#[test]
fn the_dismissed_list_and_the_start_order_are_synced_entries() {
    let d = ENTRIES
        .iter()
        .find(|e| e.name == "seerrArrivalDismissed")
        .unwrap();
    assert!(d.kind == Kind::List && !d.per_server);
    let o = ENTRIES
        .iter()
        .find(|e| e.name == "startReihenfolge")
        .unwrap();
    assert!(o.kind == Kind::List && o.per_server);
}
