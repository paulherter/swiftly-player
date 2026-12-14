//! u4-6: on the desktop a synced setting changed less than 2 s before an account switch must still be that
//! account's value when the user comes back to it.
//!
//! Replay of `sync_loop` (`crates/swiftly-desktop/src/settings_run.rs`, private and bound to a live `Core`) with the
//! real `StoreSync` runs it starts: a change is stamped and its push waits `AFTER_CHANGE` (2 s); on an account change
//! the loop rebases and runs for the NEW account only. Whether the loop pushes for the account it leaves is read from
//! the source file, so the check turns green when the loop gets that push.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]
use crate::common;

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use swiftly_l10n::Locale;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{AccountRef, Host, SettingsSyncCore, StoreSync, SyncRan, stamp_change};

const SUFFIX: &str = "https://tv.example.test";

/// A server that keeps one display-preferences document per user, like Jellyfin does.
#[derive(Default)]
struct Server(Mutex<HashMap<String, Vec<u8>>>);

impl HttpTransport for Server {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let url = request.url.as_str().to_owned();
        let user = if url.contains("userId=user-a") {
            "a"
        } else {
            "b"
        };
        let mut docs = self.0.lock().unwrap();
        let reply = if let Some(body) = request.body {
            docs.insert(user.to_owned(), body);
            HttpResponse::new(204, Vec::new())
        } else {
            HttpResponse::new(
                200,
                docs.get(user)
                    .cloned()
                    .unwrap_or_else(|| br#"{"CustomPrefs":{}}"#.to_vec()),
            )
        };
        std::future::ready(Ok(reply))
    }
}

fn host() -> Host {
    Host {
        spawner: Arc::new(common::Pool(common::pool())),
        clock: common::Manual::at(1000.0),
        store: Arc::new(swiftly_library::MemoryStore::new()),
        locale: Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::utc_zone(),
        cache: None,
    }
}

/// One run of the sync for `who` on the device whose settings are `store` (`settings_run.rs`, `run_now`).
fn run(server: &Arc<Server>, store: &Arc<MemoryStore>, who: &AccountRef, now: f64) -> SyncRan {
    let core = SettingsSyncCore::new(server, &host(), who).expect("the account's client");
    let settings: Arc<dyn KeyValueStore> = store.clone();
    futures_executor::block_on(StoreSync::new(core, settings, SUFFIX, &who.key()).run(now))
}

/// Whether the loop pushes for the account it leaves before it turns to the new one (read from the source).
fn loop_pushes_for_the_account_it_leaves() -> bool {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../swiftly-desktop/src/settings_run.rs"
    );
    let text = std::fs::read_to_string(path).expect("the desktop sync loop is in the tree");
    let from = text
        .find("if account_seen.as_deref() != Some(entry.key.as_str()) {")
        .expect("the account change in the loop");
    let to = from
        + text[from..]
            .find("} else if watch.changed")
            .expect("the change branch");
    let branch = &text[from..to];
    branch.contains("run_now(") || branch.contains("leaving") || branch.contains(".run(")
}

#[test]
fn a_change_made_right_before_an_account_switch_is_still_there_on_the_way_back() {
    let server = Arc::new(Server::default());
    let (a, b) = (common::account("A"), common::account("B"));

    // Account B has its own set on the server, written by B's phone.
    let phone = Arc::new(MemoryStore::new());
    phone.set("zurueckSek", Value::Int(30)).unwrap();
    stamp_change(&*phone, 900.0);
    assert_eq!(run(&server, &phone, &b, 901.0), SyncRan::Pushed);

    // The desktop is on account A and in sync with it.
    let desktop = Arc::new(MemoryStore::new());
    desktop.set("zurueckSek", Value::Int(15)).unwrap();
    stamp_change(&*desktop, 1000.0);
    assert_eq!(run(&server, &desktop, &a, 1001.0), SyncRan::Pushed);

    // t = 2000: the user sets "back" to 45 s. The loop sees it and stamps it; the push waits until 2002.
    desktop.set("zurueckSek", Value::Int(45)).unwrap();
    stamp_change(&*desktop, 2000.0);

    // t = 2001: Profile → account B. The loop rebases and runs for B at once.
    if loop_pushes_for_the_account_it_leaves() {
        run(&server, &desktop, &a, 2001.0);
    }
    assert_eq!(run(&server, &desktop, &b, 2001.0), SyncRan::Applied);
    assert_eq!(
        desktop.get_int("zurueckSek"),
        Some(30),
        "premise: B's own set applies on B"
    );

    // Later: back to account A.
    run(&server, &desktop, &a, 2100.0);
    assert_eq!(
        desktop.get_int("zurueckSek"),
        Some(45),
        "account A's change from just before the switch is gone: A never got it, its old server copy came back"
    );
}
