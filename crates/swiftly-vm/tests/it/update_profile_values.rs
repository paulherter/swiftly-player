//! F-01: values that were one for the whole device in 1.1.1 and are the profile's now. The update takes them from nobody:
//! a profile without a value of its own starts with the old one, and from then on the value is its own.

#![allow(clippy::unwrap_used)]

use crate::common;
use std::collections::BTreeMap;
use std::sync::Arc;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_seerr::SeerrAccess;
use swiftly_settings::sync::{ENTRIES, FORMERLY_SHARED, Owner};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{
    AccountRef, SettingsSyncCore, SlotAccount, StoreSync, SyncRan, inherit_profile_slots,
    scope_profile_slots, scope_seerr, scope_sync_times, store_seerr, stored_seerr, sync_keys,
};

const SERVER: &str = "|https://s.example";
const ANNA: &str = "https://s.example|a1";
const BEN: &str = "https://s.example|b2";
const CARLA: &str = "https://s.example|c3";
const LOCK: &str = "loeschenSperren";

fn enter(store: &MemoryStore, who: &str) {
    scope_profile_slots(store, SERVER, who);
}

fn slot(name: &str) -> String {
    let entry = ENTRIES.iter().find(|e| e.name == name).unwrap();
    format!("{name}{}", if entry.per_server { SERVER } else { "" })
}

/// A device of 1.1.1: anna is signed in, everything that applied to everybody is set.
fn device(owner_known: bool) -> MemoryStore {
    let store = MemoryStore::new();
    if owner_known {
        for key in [
            "profileSlotsOwner".to_owned(),
            format!("profileSlotsOwner{SERVER}"),
        ] {
            store.set(&key, Value::Str(ANNA.into())).unwrap();
        }
    }
    for name in FORMERLY_SHARED {
        store
            .set(&slot(name), Value::Str(format!("old {name}")))
            .unwrap();
    }
    store.set(LOCK, Value::Bool(true)).unwrap();
    store.set("tonSprache", Value::Str("deu".into())).unwrap();
    store
}

#[test]
fn no_profile_loses_a_value_that_applied_to_everybody() {
    // Also when the first start after the update is already another profile's, and when 1.1.1 noted no owner.
    for (owner_known, order) in [
        (true, [ANNA, BEN, CARLA]),
        (true, [BEN, ANNA, CARLA]),
        (false, [ANNA, BEN, CARLA]),
    ] {
        let store = device(owner_known);
        for who in order.into_iter().chain(order) {
            enter(&store, who);
            assert_eq!(store.get(LOCK), Some(Value::Bool(true)), "{who}");
            for name in FORMERLY_SHARED.into_iter().filter(|n| *n != LOCK) {
                assert_eq!(
                    store.get(&slot(name)),
                    Some(Value::Str(format!("old {name}"))),
                    "{who} {name}"
                );
            }
        }
    }
    // What was the profile's already stays the profile's.
    let store = device(true);
    enter(&store, BEN);
    assert_eq!(store.get("tonSprache"), None);
}

#[test]
fn after_the_first_time_the_value_is_the_profiles_own() {
    let store = device(true);
    enter(&store, ANNA);
    // Anna's change after the update is hers alone: ben still starts with the value from before.
    store.set(LOCK, Value::Bool(false)).unwrap();
    enter(&store, BEN);
    assert_eq!(store.get(LOCK), Some(Value::Bool(true)));
    // Ben resets his settings: that is his choice, the old value never comes back.
    store.remove(LOCK).unwrap();
    enter(&store, ANNA);
    assert_eq!(store.get(LOCK), Some(Value::Bool(false)));
    enter(&store, BEN);
    assert_eq!(store.get(LOCK), None);
}

/// A new install has no old value: what the first profile sets stays its own.
#[test]
fn a_new_device_hands_nothing_from_one_profile_to_the_next() {
    let store = MemoryStore::new();
    enter(&store, ANNA);
    store.set(LOCK, Value::Bool(true)).unwrap();
    enter(&store, BEN);
    assert_eq!(store.get(LOCK), None);
}

// F-395: up to 1.1.0 every setting applied to the whole device; 1.1.1 told the profiles apart and noted whose values the
// device holds. The app starts with the accounts that are signed in.

const OTHER_SERVER: &str = "|https://t.example";
const DORA: &str = "https://t.example|d4";
const EMIL: &str = "https://t.example|e5";

fn server_of(who: &str) -> &'static str {
    if who == DORA || who == EMIL {
        OTHER_SERVER
    } else {
        SERVER
    }
}

/// A start of the app with `who` in front and `signed_in` stored.
fn start(store: &MemoryStore, who: &str, signed_in: &[&str]) {
    let accounts: Vec<SlotAccount> = signed_in
        .iter()
        .map(|key| SlotAccount {
            key: (*key).to_owned(),
            suffix: server_of(key).to_owned(),
        })
        .collect();
    inherit_profile_slots(store, who, &accounts);
    scope_profile_slots(store, server_of(who), who);
}

/// The store keys of all settings of a profile on `server`.
fn all_slots(server: &str) -> Vec<String> {
    ENTRIES
        .iter()
        .filter(|e| e.owner == Owner::Profile)
        .map(|e| format!("{}{}", e.name, if e.per_server { server } else { "" }))
        .collect()
}

fn old(slot: &str) -> Value {
    Value::Str(format!("old {slot}"))
}

/// A device of 1.1.0 with two servers: no owner is noted, every setting has a value.
fn device_110() -> MemoryStore {
    let store = MemoryStore::new();
    for server in [SERVER, OTHER_SERVER] {
        for slot in all_slots(server) {
            store.set(&slot, old(&slot)).unwrap();
        }
    }
    store
}

/// How a profile reaches Seerr and DroppedNeedle: the addresses carry the person's own gateway headers. Another profile never
/// gets them from the device.
const ACCESS: [&str; 3] = ["seerrServer", "seerrModus", "droppedneedleServer"];

fn is_access(slot: &str) -> bool {
    ACCESS.iter().any(|n| slot.split('|').next() == Some(*n))
}

/// Nothing here comes from a sync: it is off, or the server knows less than the device (`endzeitImPlayer` was not synced
/// in 1.1.0).
#[test]
fn after_110_every_signed_in_profile_keeps_every_value() {
    let signed_in = [ANNA, BEN, DORA, EMIL];
    for order in [[ANNA, BEN, DORA, EMIL], [DORA, BEN, EMIL, ANNA]] {
        let store = device_110();
        // Everybody twice: what is parked comes back as well.
        for who in order.into_iter().chain(order) {
            start(&store, who, &signed_in);
            for slot in all_slots(server_of(who)) {
                // The first profile of each server holds the access values, see below.
                let kept = !is_access(&slot) || who == ANNA || who == DORA;
                assert_eq!(store.get(&slot), kept.then(|| old(&slot)), "{who} {slot}");
            }
        }
    }
}

/// The Seerr session and the access values belong to the profile in front at the first start after the update, never to
/// the server's other profiles; no copy of them lies under another profile's name either.
#[test]
fn after_110_no_other_profile_gets_the_seerr_access() {
    let store = device_110();
    let session = SeerrAccess::new("https://seerr.example", "connect.sid=anna", &[]);
    store_seerr(&store, SERVER, Some(&session), 10.0);
    let signed_in = [ANNA, BEN];
    // Twice: ben finds nothing, and anna finds hers again.
    for who in [ANNA, BEN, ANNA, BEN] {
        start(&store, who, &signed_in);
        scope_seerr(&store, SERVER, who);
        let hers = who == ANNA;
        assert_eq!(
            stored_seerr(&store, SERVER),
            hers.then(|| session.clone()),
            "{who}"
        );
        for name in ACCESS {
            let slot = slot(name);
            assert_eq!(store.get(&slot), hers.then(|| old(&slot)), "{who} {name}");
            assert_eq!(
                store.get(&format!("{name}Parked{SERVER}|{BEN}")),
                None,
                "{who} {name}"
            );
        }
        // The rest is ben's as well.
        assert_eq!(store.get("vorSek"), Some(old("vorSek")), "{who}");
    }
}

#[test]
fn after_110_a_value_is_the_profiles_own() {
    let store = device_110();
    start(&store, ANNA, &[ANNA, BEN]);
    store.set("vorSek", Value::Int(45)).unwrap();
    store.remove("utSprache").unwrap();
    start(&store, BEN, &[ANNA, BEN]);
    assert_eq!(store.get("vorSek"), Some(old("vorSek")));
    assert_eq!(store.get("utSprache"), Some(old("utSprache")));
    // Ben resets a setting: the old value never comes back.
    store.remove("vorSek").unwrap();
    start(&store, ANNA, &[ANNA, BEN]);
    assert_eq!(store.get("vorSek"), Some(Value::Int(45)));
    assert_eq!(store.get("utSprache"), None);
    start(&store, BEN, &[ANNA, BEN]);
    assert_eq!(store.get("vorSek"), None);
}

/// 1.1.1 and the betas had the profiles apart: what one of them set stays, and nobody gets another one's taste.
#[test]
fn a_profile_with_values_of_its_own_keeps_them() {
    for first in [ANNA, BEN] {
        let store = device(true);
        store.set("vorSek", Value::Int(45)).unwrap();
        for (slot, value) in [
            ("tonSpracheParked".to_owned(), Value::Str("eng".into())),
            // A beta had the lock per profile already.
            (format!("{LOCK}Parked"), Value::Bool(false)),
            (
                format!("seerrModusParked{SERVER}"),
                Value::Str("own".into()),
            ),
        ] {
            store.set(&format!("{slot}|{BEN}"), value).unwrap();
        }
        start(&store, first, &[ANNA, BEN]);
        start(&store, BEN, &[ANNA, BEN]);
        assert_eq!(store.get("tonSprache"), Some(Value::Str("eng".into())));
        assert_eq!(store.get(LOCK), Some(Value::Bool(false)));
        assert_eq!(
            store.get(&slot("seerrModus")),
            Some(Value::Str("own".into()))
        );
        assert_eq!(store.get("vorSek"), None, "anna's");
        // What still applied to everybody in 1.1.1 is ben's as well.
        assert_eq!(
            store.get("technikschild"),
            Some(Value::Str("old technikschild".into()))
        );
        start(&store, ANNA, &[ANNA, BEN]);
        assert_eq!(store.get("tonSprache"), Some(Value::Str("deu".into())));
        assert_eq!(store.get(LOCK), Some(Value::Bool(true)));
        assert_eq!(store.get("vorSek"), Some(Value::Int(45)));
    }
}

/// Signed in after the update: a new profile starts with the defaults, on both kinds of device and on a server whose
/// profiles were not in front since the update.
#[test]
fn a_profile_added_after_the_update_inherits_nothing() {
    for (store, new, slots) in [
        (device_110(), CARLA, all_slots(SERVER)),
        (device_110(), EMIL, all_slots(OTHER_SERVER)),
        (device(true), CARLA, all_slots(SERVER)),
    ] {
        let before = [ANNA, BEN, DORA];
        start(&store, ANNA, &before);
        let after = [ANNA, BEN, DORA, new];
        start(&store, new, &after);
        for slot in slots {
            assert_eq!(store.get(&slot), None, "{new} {slot}");
        }
        // And takes nothing from the ones who were there.
        start(&store, BEN, &after);
        assert!(store.get(LOCK).is_some(), "ben");
    }
}

/// Answers every read with one document and takes every write.
struct Jellyfin(String);

impl HttpTransport for Jellyfin {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        Ok(match r.body {
            Some(_) => HttpResponse::new(204, Vec::new()),
            None => HttpResponse::new(200, self.0.clone().into_bytes()),
        })
    }
}

fn account(user: &str) -> AccountRef {
    AccountRef {
        base_url: "https://s.example".into(),
        user_id: user.into(),
        token: format!("token-{user}"),
        server_kind: ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

/// An inherited value has no change time of its own: what the profile's server says goes before it, however young the last
/// change on the device is. What the server does not know stays.
#[test]
fn the_servers_values_go_before_the_inherited_ones() {
    let (anna, ben) = (account("a1").key(), account("b2").key());
    // With anna's sync noted, and on a device that never synced.
    for synced in [true, false] {
        let store = Arc::new(MemoryStore::new());
        store.set("tonSprache", Value::Str("deu".into())).unwrap();
        store.set("endzeitImPlayer", Value::Bool(true)).unwrap();
        store
            .set(sync_keys::TIME, Value::Double(9_000_000.0))
            .unwrap();
        if synced {
            store
                .set(sync_keys::ACCOUNT, Value::Str(anna.clone()))
                .unwrap();
            store
                .set(sync_keys::REMOTE, Value::Double(8_000_000.0))
                .unwrap();
        }
        let accounts: Vec<SlotAccount> = [&anna, &ben]
            .into_iter()
            .map(|key| SlotAccount {
                key: key.clone(),
                suffix: SERVER.to_owned(),
            })
            .collect();
        inherit_profile_slots(&*store, &anna, &accounts);
        scope_profile_slots(&*store, SERVER, &anna);
        let prefs = BTreeMap::from([
            ("swiftly.changed", "5000000"),
            ("swiftly.format", "1"),
            ("swiftly.tonSprache", "eng"),
        ]);
        let server = Arc::new(Jellyfin(
            serde_json::json!({ "CustomPrefs": prefs }).to_string(),
        ));
        let core = SettingsSyncCore::new(&server, &common::script::host(), &account("b2")).unwrap();
        let held: Arc<dyn KeyValueStore> = Arc::<MemoryStore>::clone(&store);
        let ran =
            futures_executor::block_on(StoreSync::new(core, held, SERVER, &ben).run(10_000.0));
        assert_eq!(ran, SyncRan::Applied, "{synced}");
        assert_eq!(store.get("tonSprache"), Some(Value::Str("eng".into())));
        assert_eq!(store.get("endzeitImPlayer"), Some(Value::Bool(true)));
        // Anna's are untouched.
        scope_profile_slots(&*store, SERVER, &anna);
        assert_eq!(store.get("tonSprache"), Some(Value::Str("deu".into())));
    }
}

fn text(value: &str) -> Value {
    Value::Str(value.into())
}

fn asks(user: &str, prefs: &[(&str, &str)]) -> SettingsSyncCore<Jellyfin> {
    let prefs: BTreeMap<&str, &str> = prefs.iter().copied().collect();
    let server = Arc::new(Jellyfin(
        serde_json::json!({ "CustomPrefs": prefs }).to_string(),
    ));
    SettingsSyncCore::new(&server, &common::script::host(), &account(user)).unwrap()
}

/// F-395 and F-405 together: ben syncs while anna is in front. His run reads and writes the copies he inherited, his server's
/// values go before them, and what anna sees stays.
#[test]
fn a_run_behind_the_front_works_on_the_inherited_values() {
    let store = Arc::new(MemoryStore::new());
    store.set("tonSprache", text("deu")).unwrap();
    store.set("utSprache", text("fra")).unwrap();
    store.set(sync_keys::ACCOUNT, text(ANNA)).unwrap();
    for (key, ms) in [
        (sync_keys::TIME, 9_000_000.0),
        (sync_keys::REMOTE, 8_000_000.0),
    ] {
        store.set(key, Value::Double(ms)).unwrap();
    }
    let front = |who: &str| {
        let accounts = [ANNA, BEN].map(|key| SlotAccount {
            key: key.to_owned(),
            suffix: SERVER.to_owned(),
        });
        inherit_profile_slots(&*store, who, &accounts);
        scope_sync_times(&*store, SERVER, who);
        scope_profile_slots(&*store, SERVER, who);
    };
    front(ANNA);
    let held: Arc<dyn KeyValueStore> = Arc::<MemoryStore>::clone(&store);
    let core = asks(
        "b2",
        &[
            ("swiftly.changed", "5000000"),
            ("swiftly.format", "1"),
            ("swiftly.tonSprache", "eng"),
        ],
    );
    let run = StoreSync::new(core, held, SERVER, BEN).in_place();
    assert_eq!(
        futures_executor::block_on(run.run(10_000.0)),
        SyncRan::Applied
    );
    assert_eq!(store.get("tonSprache"), Some(text("deu")), "anna");
    assert_eq!(store.get(sync_keys::TIME), Some(Value::Double(9_000_000.0)));
    front(BEN);
    assert_eq!(store.get("tonSprache"), Some(text("eng")), "his server's");
    assert_eq!(store.get("utSprache"), Some(text("fra")), "inherited");
    front(ANNA);
    assert_eq!(store.get("tonSprache"), Some(text("deu")));
}

/// 1.1.1 kept one server time for the device: ben synced last, then anna changed something and never got through. Ben's time
/// says nothing about her server copy, so that one goes before the old values here, as in 1.1.1.
#[test]
fn the_server_time_of_the_last_account_is_not_the_one_of_the_waiting_change() {
    let store = Arc::new(MemoryStore::new());
    for owner in ["profileSlotsOwner", &format!("profileSlotsOwner{SERVER}")] {
        store.set(owner, text(ANNA)).unwrap();
    }
    store.set("tonSprache", text("deu")).unwrap();
    store.set(sync_keys::ACCOUNT, text(BEN)).unwrap();
    store.set(sync_keys::SET_BY, text(ANNA)).unwrap();
    for (key, ms) in [
        (sync_keys::TIME, 9_000_000.0),
        (sync_keys::REMOTE, 8_000_000.0),
    ] {
        store.set(key, Value::Double(ms)).unwrap();
    }
    let held: Arc<dyn KeyValueStore> = Arc::<MemoryStore>::clone(&store);
    let core = asks(
        "a1",
        &[
            ("swiftly.changed", "5000000"),
            ("swiftly.format", "1"),
            ("swiftly.tonSprache", "eng"),
        ],
    );
    let ran = futures_executor::block_on(StoreSync::new(core, held, SERVER, ANNA).run(10_000.0));
    assert_eq!(ran, SyncRan::Applied);
    assert_eq!(store.get("tonSprache"), Some(text("eng")));
}

/// Every setting of the core's one list, a different value for each profile: whoever is in front has their own, in every order
/// and after a new start, and somebody without values has none.
#[test]
fn every_setting_is_the_profiles_own_there_and_back() {
    let signed_in = [ANNA, BEN, CARLA, DORA];
    let own = |who: &str, slot: &str| Value::Str(format!("{who} {slot}"));
    let store = MemoryStore::new();
    for who in [ANNA, BEN, DORA] {
        start(&store, who, &signed_in);
        for slot in all_slots(server_of(who)) {
            store.set(&slot, own(who, &slot)).unwrap();
        }
    }
    for who in [ANNA, BEN, ANNA, CARLA, DORA, BEN, CARLA, ANNA, DORA] {
        // Twice: the switch, and a new start with the same profile.
        for _ in 0..2 {
            start(&store, who, &signed_in);
            for slot in all_slots(server_of(who)) {
                let want = (who != CARLA).then(|| own(who, &slot));
                assert_eq!(store.get(&slot), want, "{who} {slot}");
            }
        }
    }
}
