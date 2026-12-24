//! Check u4-3: the desktop's sync loop (`settings_run.rs::sync_loop`) is the only place that notes "the user changed
//! a setting", and it does so between runs. A switch flipped on the settings page while a run waits for the server
//! must survive when that run takes the server's (other device's) values.
//!
//! The steps below are the loop's own, in its order: look (`Watch`), run (`StoreSync::run`), rebase after "applied",
//! look again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_desktop::settings_run::Watch;
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{
    AccountRef, Host, SettingsSyncCore, Spawner, StoreSync, SyncRan, SystemClock, stamp_change,
};

const SUFFIX: &str = "|https://jf.test";

struct Inline;
impl Spawner for Inline {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        std::thread::spawn(move || block_on(task));
    }
}

/// The server holds a newer set from another device. While its answer is on the way, the user flips a value on the
/// settings page (the UI thread writes the store; on the desktop nothing stamps it there).
struct OtherDeviceWasNewer {
    doc: Mutex<Vec<u8>>,
    settings_page: Mutex<Option<Arc<MemoryStore>>>,
    posts: Mutex<Vec<String>>,
}

impl HttpTransport for OtherDeviceWasNewer {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if let Some(body) = r.body {
            self.posts
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&body).into_owned());
            *self.doc.lock().unwrap() = body;
            return Ok(HttpResponse::new(204, Vec::new()));
        }
        if let Some(store) = self.settings_page.lock().unwrap().take() {
            store.set("zurueckSek", Value::Int(30)).unwrap();
        }
        Ok(HttpResponse::new(200, self.doc.lock().unwrap().clone()))
    }
}

#[test]
fn a_switch_flipped_while_a_run_waits_for_the_server_is_not_reverted() {
    let server = Arc::new(OtherDeviceWasNewer {
        doc: Mutex::new(
            br#"{"CustomPrefs":{"swiftly.zurueckSek":"15","swiftly.changed":"5000000"}}"#.to_vec(),
        ),
        settings_page: Mutex::new(None),
        posts: Mutex::new(Vec::new()),
    });
    let host = Host {
        spawner: Arc::new(Inline),
        clock: Arc::new(SystemClock),
        store: Arc::new(swiftly_library::MemoryStore::new()),
        locale: swiftly_l10n::Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::utc_zone(),
        cache: None,
    };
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
    let device = Arc::new(MemoryStore::new());
    let store: Arc<dyn KeyValueStore> = device.clone();
    // This device synced before: skip back 10 s, stamped at 1000 s, same account.
    device.set("zurueckSek", Value::Int(10)).unwrap();
    stamp_change(&*store, 1000.0);
    device
        .set(swiftly_vm::sync_keys::ACCOUNT, Value::Str(account.key()))
        .unwrap();

    // sync_loop: the baseline look, then the 20 s run.
    let mut watch = Watch::default();
    assert!(!watch.changed(&*store, SUFFIX));
    *server.settings_page.lock().unwrap() = Some(device.clone());
    let core = SettingsSyncCore::new(&server, &host, &account).unwrap();
    let run = StoreSync::new(core, store.clone(), SUFFIX, &account.key());
    let ran = block_on(run.run(6000.0));
    if ran == SyncRan::Applied {
        watch.rebase(&*store, SUFFIX);
    }
    // The next loop turns: a change it sees is stamped and goes out 2 s later.
    if watch.changed(&*store, SUFFIX) {
        stamp_change(&*store, 6001.0);
    }
    let after = block_on(run.run(6003.0));

    assert_eq!(
        device.get_int("zurueckSek"),
        Some(30),
        "the value set on the settings page during the run jumped back (runs: {ran:?}, {after:?}; posts: {:?})",
        server.posts.lock().unwrap()
    );
}
