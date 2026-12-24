//! Check u4-4 (shape of the shared runner; the Apple and Android shells keep their own copy of this bookkeeping):
//! a second setting changed and stamped while the first change's push is still on its way must go out with the next
//! run, not be forgotten because the push answer sets the change time back.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{AccountRef, SettingsSyncCore, StoreSync, SyncRan, stamp_change};

/// A server whose first POST takes long enough for the user to flip another setting (the shell's change observer
/// stamps it, as `SettingsSyncRun.defaultsChanged` / `changed()` do).
struct Slow {
    doc: Mutex<Vec<u8>>,
    user: Mutex<Option<Arc<MemoryStore>>>,
}

impl HttpTransport for Slow {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        let Some(body) = r.body else {
            return Ok(HttpResponse::new(200, self.doc.lock().unwrap().clone()));
        };
        *self.doc.lock().unwrap() = body;
        if let Some(store) = self.user.lock().unwrap().take() {
            store.set("vorSek", Value::Int(45)).unwrap();
            stamp_change(&*store, 1500.0);
        }
        Ok(HttpResponse::new(204, Vec::new()))
    }
}

#[test]
fn a_change_made_while_a_push_is_on_its_way_reaches_the_server() {
    let server = Arc::new(Slow {
        doc: Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec()),
        user: Mutex::new(None),
    });
    let device = Arc::new(MemoryStore::new());
    let account = AccountRef {
        base_url: "https://jf.test".into(),
        user_id: "user-a".into(),
        token: "t".into(),
        server_kind: ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    };
    let core = SettingsSyncCore::new(&server, &common::script::host(), &account).unwrap();
    let store: Arc<dyn KeyValueStore> = device.clone();
    let run = StoreSync::new(core, store, "|https://jf.test", &account.key());

    device.set("utSprache", Value::Str("fr".into())).unwrap();
    stamp_change(&*device, 1000.0);
    *server.user.lock().unwrap() = Some(device.clone());
    assert_eq!(block_on(run.run(1001.0)), SyncRan::Pushed);

    // The run the second change asked for (2 s later).
    let second = block_on(run.run(1502.0));
    let doc = String::from_utf8(server.doc.lock().unwrap().clone()).unwrap();
    assert!(
        doc.contains(r#""swiftly.vorSek":"45""#),
        "the setting changed during the push never reached the server (second run: {second:?}): {doc}"
    );
}
