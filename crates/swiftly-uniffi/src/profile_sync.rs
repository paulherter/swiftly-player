//! The settings sync of one profile over the host's own settings store (`swiftly_vm::StoreSync`), for a host that keeps its
//! times and profile slots in the core's way instead of on its own (F-405, F-408). Only in builds with the feature
//! `profile-sync` (Android); the Apple core does not contain it.
//!
//! The Seerr session never touches the settings store: the host reads it from its secret store, passes it into a run and
//! gets back what is to be kept.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_settings::{KeyValueStore as TypedKv, StoreError, Value};
use swiftly_vm::{AccountRef, StoreSync, SyncRan};

use crate::core::Core;
use crate::error::CoreError;
use crate::settings::{Backing, SettingsStore};
use crate::transport::CoreTransport;

/// What a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProfileSyncRan {
    /// The switch is off.
    Off,
    /// The server did not answer.
    Unreachable,
    /// The server does not let this user save.
    ReadOnly,
    /// The server has no display preferences.
    NoCapability,
    /// The server's values went into the store.
    Applied,
    /// The device's values went to the server.
    Pushed,
    /// Both sides agree.
    Nothing,
}

impl From<SyncRan> for ProfileSyncRan {
    fn from(ran: SyncRan) -> Self {
        match ran {
            SyncRan::Off => Self::Off,
            SyncRan::Unreachable => Self::Unreachable,
            SyncRan::ReadOnly => Self::ReadOnly,
            SyncRan::NoCapability => Self::NoCapability,
            SyncRan::Applied => Self::Applied,
            SyncRan::Pushed => Self::Pushed,
            SyncRan::Nothing => Self::Nothing,
        }
    }
}

/// The Seerr session of the profile. No `Debug`: it carries the cookie.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct ProfileSyncSeerr {
    /// The session as stored (JSON); `None`: none.
    pub access: Option<String>,
    /// When it last changed on this device (milliseconds since 1970, `None` = never; below zero: the app's own doing,
    /// which is never written to the server).
    pub changed_ms: Option<f64>,
}

/// What one run did. No `Debug`, as [`ProfileSyncSeerr`].
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct ProfileSyncRound {
    pub ran: ProfileSyncRan,
    /// The session and its time to keep in the secret store from now on; `None`: leave them.
    pub seerr: Option<ProfileSyncSeerr>,
}

fn native(store: Arc<dyn SettingsStore>) -> Arc<dyn TypedKv> {
    Arc::new(Backing::Native(store))
}

/// The host's settings with the Seerr session of this run laid over them: reads and writes of the session and its time stay
/// in memory. The session's address book (`seerrServer`) is only read, the screens of this device keep their own; a profile
/// that still awaits it (before its first answer, or after a sign-out took it off this device) gets it, also over an address
/// the automatic search found meanwhile.
struct Overlay {
    under: Arc<dyn TypedKv>,
    session: String,
    time: String,
    owner: String,
    /// The profile still awaits the address book ([`swiftly_vm::seerr_settings_gone`]).
    regains: bool,
    held: Mutex<(Option<Value>, Option<Value>)>,
}

impl Overlay {
    fn new(
        under: Arc<dyn TypedKv>,
        suffix: &str,
        account_key: &str,
        seerr: &ProfileSyncSeerr,
    ) -> Self {
        let mine = swiftly_vm::ProfileStore::new(Arc::clone(&under), suffix, account_key);
        Self {
            regains: swiftly_vm::seerr_settings_gone(&mine),
            under,
            session: swiftly_vm::seerr_key(suffix),
            time: format!("seerrSyncTime{suffix}"),
            owner: format!("seerrOwner{suffix}"),
            held: Mutex::new((
                seerr
                    .access
                    .as_ref()
                    .map(|a| Value::Data(a.clone().into_bytes())),
                seerr.changed_ms.map(Value::Double),
            )),
        }
    }

    fn held(&self) -> MutexGuard<'_, (Option<Value>, Option<Value>)> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn seerr(&self) -> ProfileSyncSeerr {
        let held = self.held();
        ProfileSyncSeerr {
            access: match &held.0 {
                Some(Value::Data(d)) => String::from_utf8(d.clone()).ok(),
                _ => None,
            },
            changed_ms: match held.1 {
                Some(Value::Double(ms)) => Some(ms),
                _ => None,
            },
        }
    }

    /// Whether a person entered the address the device holds under `key`.
    fn has_one_by_hand(&self, key: &str) -> bool {
        let text = match self.under.get(key) {
            Some(Value::Data(bytes)) => String::from_utf8(bytes).unwrap_or_default(),
            Some(Value::Str(text)) => text,
            _ => return false,
        };
        swiftly_vm::seerr_setting_is_by_hand("seerrServer", &text)
    }

    /// `true` when `key` was one of the session's and is dealt with.
    fn keep(&self, key: &str, value: Option<Value>) -> bool {
        if key == self.session {
            self.held().0 = value;
        } else if key == self.time {
            self.held().1 = value;
        } else {
            // Everything else that names the Seerr server stays as the device has it.
            let book = key.starts_with("seerrServer")
                && !(self.regains && value.is_some() && !self.has_one_by_hand(key));
            return book || key == self.owner;
        }
        true
    }
}

impl TypedKv for Overlay {
    fn get(&self, key: &str) -> Option<Value> {
        if key == self.session {
            self.held().0.clone()
        } else if key == self.time {
            self.held().1.clone()
        } else if key == self.owner {
            // The host keeps one session per profile itself, so the one passed in is always this profile's.
            None
        } else {
            self.under.get(key)
        }
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        if self.keep(key, Some(value.clone())) {
            return Ok(());
        }
        self.under.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        if self.keep(key, None) {
            return Ok(());
        }
        self.under.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.under.keys()
    }
}

/// Brings the profile `account_key` to the front: the times of the sync and the profile's settings become its own, those of
/// the profile before are parked. `suffix`: `|<server>`. Before the pages read or write a setting.
#[uniffi::export]
pub fn profile_sync_scope(store: Arc<dyn SettingsStore>, suffix: String, account_key: String) {
    let store = native(store);
    swiftly_vm::scope_sync_times(&*store, &suffix, &account_key);
    swiftly_vm::scope_profile_slots(&*store, &suffix, &account_key);
}

/// Notes that the user changed a synced setting of the profile `account_key` now (seconds since 1970).
#[uniffi::export]
pub fn profile_sync_stamp(store: Arc<dyn SettingsStore>, account_key: String, now: f64) {
    swiftly_vm::stamp_change_for(&native(store), &account_key, now);
}

/// The settings sync of one profile, which may be in front or not (any more).
#[derive(uniffi::Object)]
pub struct ProfileSyncModel {
    transport: CoreTransport,
    host: swiftly_vm::Host,
    account: AccountRef,
    store: Arc<dyn TypedKv>,
    suffix: String,
    account_key: String,
}

#[uniffi::export]
impl Core {
    /// `account_key` names the profile in the store, `suffix` (`|<server>`) its per-server settings.
    pub fn profile_sync_model(
        &self,
        account: AccountRef,
        locale: String,
        store: Arc<dyn SettingsStore>,
        suffix: String,
        account_key: String,
    ) -> Result<Arc<ProfileSyncModel>, CoreError> {
        Ok(Arc::new(ProfileSyncModel {
            transport: self.transport_handle(),
            host: self.host(&locale)?,
            account,
            store: native(store),
            suffix,
            account_key,
        }))
    }
}

#[uniffi::export]
impl ProfileSyncModel {
    /// One run; `now` is seconds since 1970. It reads and writes only what belongs to this profile, wherever the store keeps it.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn run(
        &self,
        seerr: ProfileSyncSeerr,
        now: f64,
    ) -> Result<ProfileSyncRound, CoreError> {
        let core = swiftly_vm::SettingsSyncCore::new(
            &Arc::new(self.transport.clone()),
            &self.host,
            &self.account,
        )?;
        let over = Arc::new(Overlay::new(
            Arc::clone(&self.store),
            &self.suffix,
            &self.account_key,
            &seerr,
        ));
        let store: Arc<dyn TypedKv> = Arc::clone(&over) as Arc<dyn TypedKv>;
        let ran = StoreSync::new(core, store, &self.suffix, &self.account_key)
            .in_place()
            .run(now)
            .await;
        let after = over.seerr();
        Ok(ProfileSyncRound {
            ran: ran.into(),
            seerr: (after != seerr).then_some(after),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mem(Mutex<BTreeMap<String, Value>>);
    impl TypedKv for Mem {
        fn get(&self, key: &str) -> Option<Value> {
            self.0.lock().unwrap().get(key).cloned()
        }
        fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
            self.0.lock().unwrap().insert(key.to_owned(), value);
            Ok(())
        }
        fn remove(&self, key: &str) -> Result<(), StoreError> {
            self.0.lock().unwrap().remove(key);
            Ok(())
        }
        fn keys(&self) -> Vec<String> {
            self.0.lock().unwrap().keys().cloned().collect()
        }
    }

    #[test]
    fn the_seerr_session_never_reaches_the_settings() {
        let settings = Arc::new(Mem::default());
        // A profile that has met its server's copy: only one that has not takes the address book.
        let met = swiftly_vm::sync_keys::REMOTE;
        settings.set(met, Value::Double(5.0)).unwrap();
        let under: Arc<dyn TypedKv> = Arc::clone(&settings) as Arc<dyn TypedKv>;
        let given = ProfileSyncSeerr {
            access: Some(r#"{"adresse":"https://a","keks":"one"}"#.into()),
            changed_ms: Some(5.0),
        };
        let over: Arc<dyn TypedKv> = Arc::new(Overlay::new(under, "|srv", "anna|srv", &given));
        // As a run sees it: through the profile's own store.
        let mine = swiftly_vm::ProfileStore::new(Arc::clone(&over), "|srv", "anna|srv");
        assert_eq!(
            swiftly_vm::stored_seerr(&mine, "|srv").map(|a| a.cookie),
            Some("one".into())
        );
        let other = swiftly_seerr::SeerrAccess {
            cookie: "two".into(),
            ..swiftly_vm::stored_seerr(&mine, "|srv").unwrap()
        };
        swiftly_vm::store_seerr(&mine, "|srv", Some(&other), 9.0);
        let _ = mine.set("seerrServer|srv", Value::Data(b"book".to_vec()));
        assert_eq!(settings.keys(), vec![met.to_owned()], "nothing below");
        assert_eq!(mine.get("seerrSyncTime|srv"), Some(Value::Double(9000.0)));
        swiftly_vm::store_seerr(&mine, "|srv", None, 10.0);
        assert!(swiftly_vm::stored_seerr(&mine, "|srv").is_none());
        // Everything else goes through.
        let _ = mine.set("tonSprache", Value::Str("deu".into()));
        assert_eq!(
            settings.keys(),
            vec![met.to_owned(), "tonSprache".to_owned()]
        );
    }

    /// Before the first answer and after a sign-out took the address book, and only then, a run brings it. One a person entered here since stays, one
    /// the automatic search found gives way.
    #[test]
    fn a_new_sign_in_gets_the_address_book_back() {
        let book = |text: &str| Value::Data(text.as_bytes().to_vec());
        let typed = r#"{"address":"https://mine.test","source":"typed"}"#;
        let found = r#"{"address":"https://mine.test","source":"found"}"#;
        for (server_time, here, expected) in [
            (Some(-5.0), None, Some("theirs")),
            (Some(-5.0), Some(typed), Some(typed)),
            (Some(-5.0), Some(found), Some("theirs")),
            (Some(5.0), Some(found), Some(found)),
            (Some(5.0), None, None),
            (None, None, Some("theirs")),
            (None, Some(typed), Some(typed)),
            (None, Some(found), Some("theirs")),
            (Some(0.0), Some(found), Some("theirs")),
        ] {
            let settings = Arc::new(Mem::default());
            if let Some(ms) = server_time {
                let time = Value::Double(ms);
                settings.set(swiftly_vm::sync_keys::REMOTE, time).unwrap();
            }
            if let Some(text) = here {
                settings.set("seerrServer|srv", book(text)).unwrap();
            }
            let under: Arc<dyn TypedKv> = Arc::clone(&settings) as Arc<dyn TypedKv>;
            let none = ProfileSyncSeerr {
                access: None,
                changed_ms: None,
            };
            let over = Overlay::new(under, "|srv", "anna|srv", &none);
            over.set("seerrServer|srv", book("theirs")).unwrap();
            assert_eq!(settings.get("seerrServer|srv"), expected.map(book));
        }
    }
}
