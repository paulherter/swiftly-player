//! The supporter-key entry of the direct Windows and Linux build: what a pasted key does, around the support core's
//! `KeyKeeper` (the check, the stored key, the status and the plan are the core's; Android direct runs the same rules).
//! The iOS and tvOS shells are built without the `supporter-key` feature: there `AVAILABLE` is false and nothing here
//! checks a key.

use crate::settings_pages::KeyStage;
use swiftly_settings::KeyValueStore;
use swiftly_support::support::{SupportPlan, SupportStore};

/// Whether this build has the key entry.
pub const AVAILABLE: bool = cfg!(feature = "supporter-key");
/// Where a lost key is asked for (`DirectSupport.contactEmail`).
pub const CONTACT: &str = "info@swiftlyplayer.com";

/// The plan word of the stored status ("Monatlich" / "Für immer").
fn plan_word(plan: Option<SupportPlan>) -> &'static str {
    match plan {
        Some(SupportPlan::Monthly) => swiftly_l10n::tr("Monatlich"),
        Some(SupportPlan::Yearly) => swiftly_l10n::tr("Jährlich"),
        _ => swiftly_l10n::tr("Für immer"),
    }
}

/// The stage the page opens in: the thanks when a key already counts (the status survives a restart in the settings
/// file), else the key field.
pub fn opening<S: KeyValueStore + Clone>(store: &S, now_ms: i64) -> KeyStage {
    #[cfg(feature = "supporter-key")]
    keeper(store).apply_expiry(now_ms);
    #[cfg(not(feature = "supporter-key"))]
    let _ = now_ms;
    let support = SupportStore::new(store.clone());
    if !support.status().is_supporter() {
        return KeyStage::Entering { refused: false };
    }
    #[cfg(feature = "supporter-key")]
    let name = keeper(store).license().and_then(|l| l.name);
    #[cfg(not(feature = "supporter-key"))]
    let name = None;
    KeyStage::Thanks {
        plan: plan_word(support.plan()),
        name,
    }
}

/// The support of this device comes from another one right now. The [`keeper`] asks this before it touches the status: a
/// key that ran out or was refunded ends its own support, not the received one.
#[cfg(feature = "supporter-key")]
fn received<S: KeyValueStore>(store: &S) -> bool {
    #[cfg(feature = "share")]
    return crate::share_link::held(store).holds();
    #[cfg(not(feature = "share"))]
    {
        let _ = store;
        false
    }
}

/// The key pasted on this device while it counts: the purchase other devices can be connected with. A support that came
/// from another device has none.
#[cfg(feature = "share")]
pub(crate) fn own_key<S: KeyValueStore + Clone>(store: &S, now_ms: i64) -> Option<String> {
    let keeper = keeper(store);
    keeper
        .license()
        .filter(|l| l.is_active(now_ms))
        .and_then(|_| keeper.stored_key())
}

/// Why a pasted key brought no thanks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRefused {
    /// It does not count (the page shows one line for every reason, like the Android direct sheet).
    Wrong,
    /// It counts, but the settings file could not be written: the sentence for the page.
    NotSaved(&'static str),
}

/// Checks a pasted key and, when it counts, stores it.
pub fn activate<S: KeyValueStore + Clone>(
    store: &S,
    text: &str,
    now_ms: i64,
) -> Result<KeyStage, KeyRefused> {
    #[cfg(feature = "supporter-key")]
    {
        use swiftly_support::supporter_key::Failure;
        let license = keeper(store).activate(text, now_ms).map_err(|e| match e {
            Failure::DiskFull => KeyRefused::NotSaved(crate::store::not_saved_text(true)),
            Failure::NotSaved => KeyRefused::NotSaved(crate::store::not_saved_text(false)),
            _ => KeyRefused::Wrong,
        })?;
        Ok(KeyStage::Thanks {
            plan: plan_word(SupportStore::new(store.clone()).plan()),
            name: license.name,
        })
    }
    #[cfg(not(feature = "supporter-key"))]
    {
        let _ = (store, text, now_ms);
        Err(KeyRefused::Wrong)
    }
}

#[cfg(feature = "supporter-key")]
pub(crate) fn keeper<S: KeyValueStore + Clone>(
    store: &S,
) -> swiftly_support::supporter_keeper::KeyKeeper<S> {
    use swiftly_support::supporter_keeper::KeyKeeper;
    #[cfg(any(test, feature = "test-support-key"))]
    {
        // A proof build and the unit tests: the keys of the test pair count.
        use swiftly_support::supporter_key as k;
        let key = k::decode_public_key(k::TEST_PUBLIC_KEY_BASE64).unwrap_or([0; 32]);
        KeyKeeper::with_public_key(store.clone(), key.to_vec(), false).beside(received)
    }
    #[cfg(not(any(test, feature = "test-support-key")))]
    {
        KeyKeeper::new(store.clone()).beside(received)
    }
}

/// How often the running app looks whether the shop is to be asked (`KeyKeeper::due` decides).
#[cfg(feature = "supporter-key")]
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// Withdraws a status whose key has run out and asks the shop when it is time. Without a usable answer everything stays.
#[cfg(feature = "supporter-key")]
pub(crate) async fn refresh<S: KeyValueStore + Clone>(
    keeper: &swiftly_support::supporter_keeper::KeyKeeper<S>,
    net: &impl swiftly_net::HttpTransport,
    now_ms: i64,
) -> swiftly_support::supporter_keeper::Refresh {
    use swiftly_net::{HttpRequest, Method, Url};
    use swiftly_support::supporter_keeper::{Refresh, license_url, question};
    keeper.apply_expiry(now_ms);
    let Some(id) = keeper.due(now_ms) else {
        return Refresh::NotDue;
    };
    let Ok(url) = Url::parse(&license_url()) else {
        return Refresh::Failed;
    };
    let mut ask = HttpRequest::new(Method::Post, url);
    ask.set_header("Content-Type", "application/x-www-form-urlencoded");
    ask.body = Some(question(&id).into_bytes());
    ask.timeout = Some(std::time::Duration::from_secs(20));
    ask.keep_method = true;
    match net.send(ask).await {
        Ok(answer) => {
            let body = String::from_utf8_lossy(&answer.body);
            keeper.answered(&id, answer.status, &body, now_ms)
        }
        Err(_) => Refresh::Failed,
    }
}

/// Keeps the key up to date in the background: at start and every hour while the app runs. The returned flag is set when the
/// status was withdrawn, so that a support this device has by connecting can be put back (`share_link::carry`).
#[cfg(feature = "supporter-key")]
pub fn keep_fresh(core: &crate::live::Core) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    use std::sync::Arc;
    let withdrawn = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let store = crate::support_card::Shared(Arc::clone(&core.settings));
    let (net, flag) = (Arc::clone(&core.net), Arc::clone(&withdrawn));
    core.spawn(async move {
        loop {
            let counted = || SupportStore::new(store.clone()).status().is_supporter();
            let before = counted();
            refresh(&keeper(&store), &*net, wall_ms()).await;
            if before && !counted() {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    });
    withdrawn
}

/// Set once the key of the old Linux app was looked at: it never comes back after it was refunded or replaced here.
#[cfg(feature = "supporter-key")]
const OLD_APP_SEEN: &str = "support.oldAppKeyTaken";

/// Takes the key out of `file`, the `support.json` of the old Linux app (a table of names to Base64 data), when none is
/// stored here. The file is only read. Whether a key was taken over.
#[cfg(feature = "supporter-key")]
pub(crate) fn take_old_key<S: KeyValueStore + Clone>(
    store: &S,
    keeper: &swiftly_support::supporter_keeper::KeyKeeper<S>,
    file: &std::path::Path,
    now_ms: i64,
) -> bool {
    use swiftly_settings::Value;
    use swiftly_support::supporter_keeper::KEY;
    if store.get(OLD_APP_SEEN).is_some() {
        return false;
    }
    let Some(text) = std::fs::read(file).ok().and_then(|b| old_key(&b)) else {
        return false;
    };
    let own = store.get(KEY).is_some();
    let taken = !own && keeper.adopt(&text, now_ms);
    // A key this version cannot read is looked at again by the next one.
    if own || taken {
        let _ = store.set(OLD_APP_SEEN, Value::Bool(true));
    }
    taken
}

/// The key text in the old app's file.
#[cfg(feature = "supporter-key")]
fn old_key(bytes: &[u8]) -> Option<String> {
    use swiftly_settings::{Value, store::value_from_json};
    let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let table: serde_json::Value = serde_json::from_slice(json).ok()?;
    let data = table
        .get(swiftly_support::supporter_keeper::KEY)?
        .as_str()?;
    // The settings read Base64 data in this form.
    match value_from_json(&serde_json::json!({ "$data": data }))? {
        Value::Data(raw) => String::from_utf8(raw).ok(),
        _ => None,
    }
}

/// The current time in milliseconds since 1970.
pub fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(all(test, feature = "supporter-key"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::support_card::Shared;
    use std::path::Path;
    use std::sync::Arc;
    use swiftly_net::{ErrorKind, MockTransport};
    use swiftly_settings::{JsonFileStore, Value};
    use swiftly_support::supporter_keeper::{KEY, KeyKeeper, Refresh};
    use swiftly_support::supporter_key::{Failure, TEST_PUBLIC_KEY_BASE64, decode_public_key};

    // Keys of the test pair (`swiftly-support/tests/it/supporter_key.rs`); no build accepts them but a proof build.
    const MONTHLY: &str = "SS2-AIAACAKRBBISOAAREIZUIVLGO6EJTKV3ZTO65722N7B2WICNF3VXWHLLDQOVVU6UNFIEFEBC2EJZ7HTDYFTQ63RSH5W55ZLFZZL5AY2GQEBGUIFKT5DSDMC7WI4FHJSAAXDLBFOKR2DH2NC5565OHLIP";
    const LATER: &str = "SS2-AIAACAKRBBIUMAAREIZUIVLGO6EJTKV3ZTO65722N7B2WICNFZQPX5RFPZNR7F2QXLFUGUIWZ4KDBFBREJNBTKLXJBIX35NN3C6RDKFN25MTNWSDRGPBAQ3INH2TIOGXKUOOR5WE7DUVKBQJ5G4YX6QB";
    const LIFETIME: &str = "SS2-AIAACASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAAHDD6WZNFCPGHPSRYLTY46EOCMCQPD7HWRLPQ2ALYGOGHETIIDG2WKJXHZOG6ZXT6CNFHISLXS5C7QNROB6W3CRGYQYTKLEVSSJ4UAS";
    const ISSUED: i64 = 1_792_281_600_000;
    const EXPIRES: i64 = 1_794_960_000_000;
    const DAY: i64 = 86_400_000;

    fn open(dir: &Path) -> (Shared, KeyKeeper<Shared>) {
        let file = JsonFileStore::open(dir.join("settings.json")).unwrap();
        let store = Shared(Arc::new(file));
        let public = decode_public_key(TEST_PUBLIC_KEY_BASE64).unwrap();
        let keeper = KeyKeeper::with_public_key(store.clone(), public.to_vec(), false);
        (store, keeper)
    }
    fn counts(store: &Shared) -> bool {
        SupportStore::new(store.clone()).status().is_supporter()
    }
    /// The old app's file: a table of names to Base64 data.
    fn old_file(dir: &Path, key: &str) -> std::path::PathBuf {
        let data = swiftly_settings::store::value_to_json(&Value::Data(key.into())).unwrap();
        let table = serde_json::json!({ "support.usage": "e30=", "support.key": data["$data"] });
        let path = dir.join("support.json");
        std::fs::write(&path, table.to_string()).unwrap();
        path
    }

    #[test]
    fn the_shop_renews_a_monthly_key_and_hears_only_the_licence_number() {
        let dir = crate::testdir::TestDir::new("swiftly-key-renew");
        let (store, keeper) = open(&dir);
        keeper.activate(MONTHLY, ISSUED).unwrap();
        let body = format!(r#"{{"state":"active","key":"{LATER}"}}"#);
        let shop = MockTransport::new().route("/license", 200, &body);
        let ask =
            |now| futures_util::FutureExt::now_or_never(refresh(&keeper, &shop, now)).unwrap();
        assert_eq!(ask(ISSUED + DAY), Refresh::NotDue);
        assert!(shop.requests().is_empty());
        assert_eq!(ask(EXPIRES - DAY), Refresh::Renewed);
        let sent = shop.requests();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].method, swiftly_net::Method::Post);
        assert_eq!(sent[0].url.as_str(), "https://pay.paulherter.de/license");
        assert_eq!(
            sent[0].body.as_deref(),
            Some(&b"id=00112233445566778899aabbccddeeff"[..])
        );
        // The day the first key ran out, and the next start.
        drop(store);
        let (store, keeper) = open(&dir);
        keeper.apply_expiry(EXPIRES + DAY);
        assert!(counts(&store));
    }

    #[test]
    fn no_answer_leaves_the_key_and_the_looks() {
        let dir = crate::testdir::TestDir::new("swiftly-key-offline");
        let (store, keeper) = open(&dir);
        keeper.activate(MONTHLY, ISSUED).unwrap();
        let gone = ErrorKind::Network { code: -1009 };
        let shop = MockTransport::new().route_error("/license", gone);
        let now = EXPIRES - DAY;
        let r = futures_util::FutureExt::now_or_never(refresh(&keeper, &shop, now)).unwrap();
        assert_eq!(r, Refresh::Failed);
        assert_eq!(keeper.stored_key().as_deref(), Some(MONTHLY));
        assert!(counts(&store) && keeper.due(now).is_some(), "asked again");
    }

    /// At every start and every hour the looks went for a moment (F-144).
    #[cfg(feature = "share")]
    #[test]
    fn a_key_that_ran_out_or_was_refunded_leaves_the_support_from_another_device() {
        use swiftly_licence::hold::{HOLD_NAME, Hold};
        let now = EXPIRES + DAY;
        for (body, outcome) in [
            (r#"{"state":"ended"}"#, Refresh::Ended),
            (r#"{"state":"revoked"}"#, Refresh::Revoked),
        ] {
            for held in [true, false] {
                let dir = crate::testdir::TestDir::new("swiftly-key-received");
                let (store, _) = open(&dir);
                keeper(&store).activate(MONTHLY, ISSUED).unwrap();
                if held {
                    let text = Value::Str(Hold::Held.text());
                    store.set(HOLD_NAME, text).unwrap();
                }
                let shop = MockTransport::new().route("/license", 200, body);
                let mine = keeper(&store);
                let ask = refresh(&mine, &shop, now);
                assert_eq!(futures_util::FutureExt::now_or_never(ask), Some(outcome));
                assert_eq!(counts(&store), held, "{body}");
                // The next hour: nothing to ask.
                let ask = refresh(&mine, &shop, now + 1);
                assert_eq!(
                    futures_util::FutureExt::now_or_never(ask),
                    Some(Refresh::NotDue)
                );
                assert_eq!(counts(&store), held, "{body}");
            }
        }
    }

    #[test]
    fn a_key_that_could_not_be_written_is_no_thanks_and_counts_once_it_is() {
        let dir = crate::testdir::TestDir::new("swiftly-key-unsaved");
        let (store, keeper) = open(&dir);
        // A folder in the file's place: every write fails.
        let file = dir.join("settings.json");
        std::fs::create_dir(&file).unwrap();
        assert_eq!(keeper.activate(LIFETIME, ISSUED), Err(Failure::NotSaved));
        assert!(!counts(&store) && keeper.stored_key().is_none());
        std::fs::remove_dir(&file).unwrap();
        assert!(keeper.activate(LIFETIME, ISSUED).is_ok());
        let (store, keeper) = open(&dir);
        assert!(counts(&store));
        assert_eq!(keeper.stored_key().as_deref(), Some(LIFETIME));
    }

    #[test]
    fn the_key_of_the_old_app_comes_along_once() {
        let dir = crate::testdir::TestDir::new("swiftly-key-old");
        let (store, keeper) = open(&dir);
        // The sign-ins came over long ago.
        std::fs::write(dir.join(crate::legacy_import::MARKER), "imported").unwrap();
        assert!(!take_old_key(
            &store,
            &keeper,
            &dir.join("support.json"),
            ISSUED
        ));
        let file = old_file(&dir, LIFETIME);
        let before = std::fs::read(&file).unwrap();
        assert!(take_old_key(&store, &keeper, &file, ISSUED));
        assert!(counts(&store));
        assert_eq!(keeper.stored_key().as_deref(), Some(LIFETIME));
        assert_eq!(std::fs::read(&file).unwrap(), before, "only read");
        // Refunded: it does not come back with the next start.
        store.remove(KEY).unwrap();
        assert!(!take_old_key(&store, &keeper, &file, ISSUED));
        assert!(store.get(KEY).is_none());
    }

    #[test]
    fn a_key_entered_here_wins_over_the_old_app() {
        let dir = crate::testdir::TestDir::new("swiftly-key-own");
        let (store, keeper) = open(&dir);
        keeper.activate(MONTHLY, ISSUED).unwrap();
        let file = old_file(&dir, LIFETIME);
        assert!(!take_old_key(&store, &keeper, &file, ISSUED));
        assert_eq!(keeper.stored_key().as_deref(), Some(MONTHLY));
    }

    #[test]
    fn a_damaged_old_file_or_key_takes_nothing() {
        let dir = crate::testdir::TestDir::new("swiftly-key-junk");
        let (store, keeper) = open(&dir);
        let file = old_file(&dir, "SS2-AAAA");
        assert!(!take_old_key(&store, &keeper, &file, ISSUED));
        for junk in ["", "[]", "{\"support.key\":7}", "{\"support.key\":\"?\"}"] {
            std::fs::write(&file, junk).unwrap();
            assert!(!take_old_key(&store, &keeper, &file, ISSUED), "{junk:?}");
        }
        assert!(store.get(KEY).is_none());
        // With a byte order mark it is still the file of the old app.
        let mut good = b"\xEF\xBB\xBF".to_vec();
        good.extend(std::fs::read(old_file(&dir, LIFETIME)).unwrap());
        std::fs::write(&file, good).unwrap();
        assert!(take_old_key(&store, &keeper, &file, ISSUED));
    }
}
