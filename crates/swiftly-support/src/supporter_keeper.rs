//! Keeps a verified supporter key on the device (direct builds): the key text, the supporter status that comes
//! from it and the plan. Same rules as `SupporterKeyKeeper.kt` / `SupporterKeyKeeper.swift`: `activate` checks and
//! stores a pasted key, `apply_expiry` runs at every start and withdraws a status that came from a key that has run
//! out, and the renewal asks the shop whether the licence still runs. This crate has no network: [`KeyKeeper::due`]
//! says which licence to ask about, the host posts [`question`] to [`LICENSE_URL`], [`KeyKeeper::answered`] follows
//! the answer.

use crate::support::{Source, SupportPlan, SupportStatus, SupportStore};
use crate::supporter_key::{self, APP_SWIFTLY, Failure, License};
use serde::Deserialize;
use swiftly_settings::{KeyValueStore, StoreError, Value};

/// `SupporterKeyKeeper.keyStorageKey`; never change.
pub const KEY: &str = "support.key";
/// `SupporterKeyKeeper.checkedStorageKey`; never change.
pub const CHECKED: &str = "support.keyChecked";

/// `DirectSupport.licenseURL`: the shop's answer to "does this licence still run?".
pub const LICENSE_URL: &str = "https://pay.paulherter.de/license";

/// Where the shop is asked. A debug build takes a test shop on this device from `SWIFTLY_KEY_SHOP=http://127.0.0.1:PORT`.
pub fn license_url() -> String {
    #[cfg(debug_assertions)]
    if let Some(shop) = local_shop(std::env::var("SWIFTLY_KEY_SHOP").ok()) {
        return format!("{shop}/license");
    }
    LICENSE_URL.to_owned()
}

/// Only this device itself: a debug build never asks another machine by a typing slip.
#[cfg(debug_assertions)]
fn local_shop(value: Option<String>) -> Option<String> {
    let text = value?;
    let shop = text.trim_end_matches('/');
    let port = shop.strip_prefix("http://127.0.0.1:")?;
    port.parse::<u16>().ok()?;
    Some(shop.to_owned())
}

/// The public half of the test shop's key (`xtask/src/fixture_shop.rs`, `dev/teilen` of the shop).
#[cfg(debug_assertions)]
pub const TEST_SHOP_KEY_BASE64: &str = "D41rC6ZJuUuNrpEeLZAdzwzzKnGIsIYGun6Rue+iuBQ=";

/// The key pasted keys are checked against; with a test shop on this device its own one.
fn trusted_key() -> [u8; 32] {
    #[cfg(debug_assertions)]
    if license_url() != LICENSE_URL {
        return supporter_key::decode_public_key(TEST_SHOP_KEY_BASE64).unwrap_or([0; 32]);
    }
    supporter_key::public_key()
}

/// A monthly key is asked about from this long before it runs out.
const RENEW_WINDOW: i64 = 10 * 86_400_000;
/// The least time between two questions about a monthly key.
const MONTHLY_INTERVAL: i64 = 12 * 3_600_000;
/// The least time between two questions about a lifetime key (for refunds).
const LIFETIME_INTERVAL: i64 = 30 * 86_400_000;

/// What the question to the shop came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// Nothing to ask now.
    NotDue,
    /// Asked; the stored key stays.
    Unchanged,
    /// A later key replaced the stored one.
    Renewed,
    /// Cancelled: the key still counts until its own day.
    Ended,
    /// Refunded: the key is gone.
    Revoked,
    /// No usable answer; nothing changed, not even the time of the last question.
    Failed,
}

/// What the shop says about a licence.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ShopState {
    Active,
    Ended,
    Revoked,
    /// A word this version does not know.
    #[serde(other)]
    Unknown,
}

/// The form body of the question: only the random licence number leaves the device.
pub fn question(license_id: &str) -> String {
    format!("id={license_id}")
}

/// The key store of one device.
pub struct KeyKeeper<S: KeyValueStore> {
    store: S,
    public_key: Vec<u8>,
    allow_test: bool,
    /// Whether the support of this device comes from another one right now.
    received: fn(&S) -> bool,
}

impl<S: KeyValueStore + Clone> KeyKeeper<S> {
    /// Checks against the production key (or that of a local test shop, see [`license_url`]).
    pub fn new(store: S) -> Self {
        Self::with_public_key(store, trusted_key().to_vec(), false)
    }

    /// Checks against another key (tests; a build made only to prove the accepted state).
    pub fn with_public_key(store: S, public_key: Vec<u8>, allow_test: bool) -> Self {
        Self {
            store,
            public_key,
            allow_test,
            received: |_| false,
        }
    }

    /// While `received` says so, the support comes from another device: the stored key is still renewed or removed, but
    /// the status and the plan are not the key's to change. Asked anew each time, as it can change while the shop answers.
    pub fn beside(mut self, received: fn(&S) -> bool) -> Self {
        self.received = received;
        self
    }

    fn support(&self) -> SupportStore<S> {
        SupportStore::new(self.store.clone())
    }

    /// The stored key text.
    pub fn stored_key(&self) -> Option<String> {
        match self.store.get(KEY)? {
            Value::Str(s) => Some(s),
            Value::Data(d) => String::from_utf8(d).ok(),
            _ => None,
        }
    }

    /// The stored key read without the expiry check (an expired monthly key is still shown, so it can be renewed).
    pub fn license(&self) -> Option<License> {
        let text = self.stored_key()?;
        supporter_key::read(&text, &self.public_key, APP_SWIFTLY, self.allow_test).ok()
    }

    /// Checks a pasted key; when it counts, stores it and makes the owner a supporter. A key that could not be written
    /// ([`Failure::DiskFull`], [`Failure::NotSaved`]) makes no supporter: it would be gone with the next start.
    pub fn activate(&self, text: &str, now_ms: i64) -> Result<License, Failure> {
        let license =
            supporter_key::verify(text, &self.public_key, APP_SWIFTLY, self.allow_test, now_ms)?;
        let before = self.store.get(KEY);
        if let Err(e) = self.store.set(KEY, Value::Str(text.trim().to_owned())) {
            // A store keeps the value for this run even when its file could not be written.
            let _ = match before {
                Some(old) => self.store.set(KEY, old),
                None => self.store.remove(KEY),
            };
            return Err(if e.is_disk_full() {
                Failure::DiskFull
            } else {
                Failure::NotSaved
            });
        }
        // A fresh key counts as checked: no question right after pasting.
        self.mark_checked(now_ms);
        let _ = self.grant(&license);
        Ok(license)
    }

    /// At start: the stored key still counts, so the status stays (and is restored if it was lost); a key that has
    /// run out withdraws the status, but only when that status came from a key of this device ([`Self::beside`]).
    pub fn apply_expiry(&self, now_ms: i64) {
        let Some(license) = self.license() else {
            return;
        };
        if !self.may_touch_status() {
            return;
        }
        if license.is_active(now_ms) {
            let _ = self.grant(&license);
        } else {
            let _ = self.withdraw();
        }
    }

    /// The licence number the shop is to be asked about now, if it is time: a monthly key from ten days before it runs
    /// out, at most every 12 hours; a lifetime key every 30 days.
    pub fn due(&self, now_ms: i64) -> Option<String> {
        let license = self.license()?;
        // A time in the future comes from a clock that was wrong then: it counts as never asked.
        let last = self
            .checked_ms()
            .filter(|t| *t <= now_ms.saturating_add(MONTHLY_INTERVAL));
        let waited = |least: i64| last.is_none_or(|t| now_ms.saturating_sub(t) >= least);
        let due = match license.expires_at_ms {
            Some(end) => now_ms >= end - RENEW_WINDOW && waited(MONTHLY_INTERVAL),
            None => waited(LIFETIME_INTERVAL),
        };
        due.then_some(license.id)
    }

    /// Follows the shop's answer to the question about `asked` ([`Self::due`]).
    pub fn answered(&self, asked: &str, status: u16, body: &str, now_ms: i64) -> Refresh {
        if status != 200 {
            return Refresh::Failed;
        }
        let answer: serde_json::Value = match serde_json::from_str(body) {
            Ok(answer) => answer,
            Err(_) => return Refresh::Failed,
        };
        let field = |name: &str| answer.get(name).and_then(serde_json::Value::as_str);
        let Some(state) = answer
            .get("state")
            .and_then(|s| ShopState::deserialize(s).ok())
        else {
            return Refresh::Failed;
        };
        // Another key was pasted while the shop was asked: the answer is not about that one.
        let Some(current) = self.license().filter(|l| l.id == asked) else {
            return Refresh::Unchanged;
        };
        self.mark_checked(now_ms);
        match state {
            ShopState::Active => {
                field("key").map_or(Refresh::Unchanged, |k| self.renew(&current, k, now_ms))
            }
            // It runs out on its own day.
            ShopState::Ended => {
                self.apply_expiry(now_ms);
                Refresh::Ended
            }
            ShopState::Revoked => {
                let _ = self.store.remove(KEY);
                if self.may_touch_status() {
                    let _ = self.withdraw();
                }
                Refresh::Revoked
            }
            ShopState::Unknown => Refresh::Unchanged,
        }
    }

    /// Takes the key of an "active" answer when it is the same licence and does not end earlier.
    fn renew(&self, current: &License, text: &str, now_ms: i64) -> Refresh {
        let text = text.trim();
        let Ok(fresh) = supporter_key::read(text, &self.public_key, APP_SWIFTLY, self.allow_test)
        else {
            return Refresh::Unchanged;
        };
        let end = |l: &License| l.expires_at_ms.unwrap_or(i64::MAX);
        if fresh.id != current.id || end(&fresh) < end(current) {
            return Refresh::Unchanged;
        }
        let same = self.stored_key().as_deref() == Some(text);
        if !same {
            let _ = self.store.set(KEY, Value::Str(text.to_owned()));
        }
        self.apply_expiry(now_ms);
        if same {
            Refresh::Unchanged
        } else {
            Refresh::Renewed
        }
    }

    /// Takes over a key another app of this device kept, when none is stored here. One that has run out is taken as well:
    /// it can be renewed. Whether it was taken.
    pub fn adopt(&self, text: &str, now_ms: i64) -> bool {
        let text = text.trim();
        if self.store.get(KEY).is_some()
            || supporter_key::read(text, &self.public_key, APP_SWIFTLY, self.allow_test).is_err()
            || self.store.set(KEY, Value::Str(text.to_owned())).is_err()
        {
            return false;
        }
        self.apply_expiry(now_ms);
        true
    }

    /// When the shop was asked last.
    fn checked_ms(&self) -> Option<i64> {
        let seconds: i64 = match self.store.get(CHECKED)? {
            Value::Str(s) => s.parse().ok()?,
            Value::Int(i) => i,
            _ => return None,
        };
        seconds.checked_mul(1000)
    }

    fn mark_checked(&self, now_ms: i64) {
        let _ = self
            .store
            .set(CHECKED, Value::Str((now_ms / 1000).to_string()));
    }

    fn may_touch_status(&self) -> bool {
        if (self.received)(&self.store) {
            return false;
        }
        match self.support().status() {
            SupportStatus::None => true,
            SupportStatus::Supporter { source, .. } => source == Source::Key,
        }
    }

    fn grant(&self, license: &License) -> Result<(), StoreError> {
        let support = self.support();
        support.set_status(SupportStatus::Supporter {
            source: Source::Key,
            since: Some(license.issued_at_ms as f64 / 1000.0),
        })?;
        support.set_plan(Some(match license.plan {
            "monthly" => SupportPlan::Monthly,
            _ => SupportPlan::Lifetime,
        }))
    }

    fn withdraw(&self) -> Result<(), StoreError> {
        let support = self.support();
        support.set_status(SupportStatus::None)?;
        support.set_plan(None)
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[test]
    fn only_a_test_shop_on_this_device_takes_the_place_of_the_shop() {
        let shop = |t: &str| local_shop(Some(t.to_owned()));
        assert_eq!(
            shop("http://127.0.0.1:18931/").as_deref(),
            Some("http://127.0.0.1:18931")
        );
        for other in [
            "https://pay.example",
            "http://127.0.0.1.example.com:80",
            "http://127.0.0.1:80@example.com",
            "http://127.0.0.1:",
            "",
        ] {
            assert_eq!(shop(other), None, "{other}");
        }
        assert_eq!(local_shop(None), None);
        // Without the variable everything is the real one.
        assert_eq!(license_url(), LICENSE_URL);
        assert_eq!(trusted_key(), supporter_key::public_key());
    }
}
