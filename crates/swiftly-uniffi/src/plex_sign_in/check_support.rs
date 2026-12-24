//! What the u6b checks share: a secret store, a host and a sign-in over a given plex.tv stand-in.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::stores::{SecretError, SecretStore};
use crate::transport::HttpClient;
use std::collections::HashMap;
use swiftly_l10n::Locale;
use swiftly_vm::{Host, Spawner, SystemClock};

pub(super) const PIN_DONE: &str =
    include_str!("../../../swiftly-plex/tests/fixtures/pin_done.json");
pub(super) const HOME_USERS: &str =
    include_str!("../../../swiftly-plex/tests/fixtures/home_users.json");
pub(super) const RESOURCES: &str =
    include_str!("../../../swiftly-plex/tests/fixtures/resources.json");
pub(super) const IDENTITY: &str =
    include_str!("../../../swiftly-plex/tests/fixtures/identity.json");

struct Spawn;
impl Spawner for Spawn {
    fn spawn(&self, task: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>) {
        drop(tokio::spawn(task));
    }
}

struct NoStore;
impl swiftly_library::Store for NoStore {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn write(&self, _: &str, _: &[u8]) {}
    fn remove(&self, _: &str) {}
}

#[derive(Default)]
pub(super) struct Secrets(Mutex<HashMap<String, String>>);
impl SecretStore for Secrets {
    fn get(&self, name: String) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(&name).cloned())
    }
    fn set(&self, name: String, value: String) -> Result<(), SecretError> {
        self.0.lock().unwrap().insert(name, value);
        Ok(())
    }
    fn remove(&self, name: String) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&name);
        Ok(())
    }
}

pub(super) fn sign_in_over(
    world: Arc<dyn HttpClient>,
    secrets: Arc<Secrets>,
) -> (Arc<PlexSignIn>, Arc<AccountsModel>) {
    let host = Host {
        spawner: Arc::new(Spawn),
        clock: Arc::new(SystemClock),
        store: Arc::new(NoStore),
        locale: Locale::parse("en"),
        device_name: "test".into(),
        client_version: "1".into(),
        zone: swiftly_vm::utc_zone(),
        cache: None,
    };
    let accounts = AccountsModel::build(secrets, ForeignTransport(world), host, "dev".into(), "en");
    let s = Arc::clone(&accounts).plex_sign_in(
        "cid".into(),
        "1.0".into(),
        "macOS".into(),
        "Mac".into(),
        "Paul's Mac".into(),
    );
    (s, accounts)
}
