//! An update from 1.1.1 keeps accounts, downloads and settings (F-01). The files in `tests/fixtures/update-1.1.1` are what
//! that version left behind, see the README there.

use crate::legacy_bundle::*;
use std::collections::BTreeMap;
use swiftly_accounts::{MemorySecretStore, SecretStore, load_bundles, save_bundles};

const KEYCHAIN: &str = include_str!("../tests/fixtures/update-1.1.1/apple-keychain.json");
const ANDROID: &str = include_str!("../tests/fixtures/update-1.1.1/android-accounts.json");
const ANDROID_1_0_9: &str =
    include_str!("../tests/fixtures/update-1.1.1/android-accounts-1.0.9.json");
const DOWNLOADS: &[u8] = include_bytes!("../tests/fixtures/update-1.1.1/liste.json");
const SETTINGS: &str = include_str!("../tests/fixtures/update-1.1.1/settings-keys.tsv");

fn active_name(bundle: &str) -> String {
    let session: serde_json::Value =
        serde_json::from_str(&legacy_bundle_active(bundle.into())).unwrap();
    session["userName"].as_str().unwrap().to_owned()
}

#[test]
fn the_accounts_in_the_keychain_stay_signed_in() {
    let entries: BTreeMap<String, String> = serde_json::from_str(KEYCHAIN).unwrap();
    let store = MemorySecretStore::new();
    for (name, text) in &entries {
        store.set(name, text);
    }
    let all = load_bundles(&store);
    let names: Vec<_> = all
        .kinds()
        .into_iter()
        .flat_map(|k| all.bundle(k).unwrap().accounts().to_vec())
        .map(|a| (a.session.user_name, a.session.access_token))
        .collect();
    let expected = [("anna", "ANNA"), ("ben", "BEN"), ("pia", "PLEX")];
    assert_eq!(names, expected.map(|(n, t)| (n.to_owned(), t.to_owned())));
    assert_eq!(all.active().unwrap().active().session.user_name, "anna");
    // Written again they are the same text: going back to 1.1.1 works too.
    save_bundles(&store, &all);
    for (name, text) in &entries {
        assert_eq!(store.get(name).as_ref(), Some(text), "{name}");
    }
}

/// Both forms Android may hold: the list of 1.1.1.1 and the one of 1.0.9 that 1.1.1.1 only read. The app moves whatever has
/// an active account (`StoredAccounts.kt`).
#[test]
fn both_android_lists_have_their_accounts() {
    assert_eq!(active_name(ANDROID), "anna");
    assert_eq!(active_name(ANDROID_1_0_9), "ben");
    assert_eq!(
        legacy_bundle_active_id(ANDROID_1_0_9.into()),
        "https://jellyfin.example/media|b2"
    );
    assert_eq!(legacy_bundle_active_id("{}".into()), "");
    assert_eq!(legacy_bundle_active_id("kaputt".into()), "");
}

#[test]
fn the_download_list_is_read_whole() {
    let list = swiftly_downloads::load_list(Some(DOWNLOADS));
    let items = swiftly_downloads::decode_list(DOWNLOADS).unwrap();
    assert_eq!(list.items, items);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].state, swiftly_downloads::DownloadState::Done);
    assert_eq!(items[0].point_ticks, Some(6_000_000_000));
    assert_eq!(items[1].account, "b2");
    let again = swiftly_downloads::encode_list(&items).unwrap();
    let value = |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).unwrap();
    assert_eq!(
        value(&again),
        value(DOWNLOADS),
        "an older version reads it too"
    );
}

/// A setting that changes its name or type is lost with the update, unless something moves it. The only one that may be
/// missing is the old supporter icon, which is gone on purpose.
#[test]
fn every_setting_keeps_its_name_and_type() {
    let mut lost = Vec::new();
    for line in SETTINGS.lines() {
        let (name, kind) = line.split_once('\t').unwrap();
        let now = swiftly_settings::keys::ALL.iter().find(|k| k.name == name);
        if now.is_none_or(|k| format!("{:?}", k.value_type) != kind) {
            lost.push(name);
        }
    }
    assert_eq!(lost, ["support.appIcon"]);
}
