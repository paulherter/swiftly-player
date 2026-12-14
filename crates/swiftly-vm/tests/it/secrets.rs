//! Wave F: secrets and the Seerr sign-in per (server, user). Tokens and sessions live in the
//! `SecretStore` only; a profile never sees another profile's Seerr session; no secret shows in
//! `Debug` output; sign-out clears locally even when the server call fails.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use std::sync::Arc;

use futures_executor::block_on;
use swiftly_accounts::{
    Account, MemorySecretStore, SecretStore, ServerBundles, add_account, load_bundles,
    save_bundles, sign_out_revoked,
};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport, MockTransport};
use swiftly_seerr::{NoCookies, SeerrServerConfig, SignInKind};
use swiftly_settings::{KeyValueStore, MemoryStore, Value};
use swiftly_vm::{SeerrProfile, SeerrSetupVm, SetupPhase, stored_seerr_session};

const ADDRESS: &str = "https://seerr.example.de";
const SERVER_1: &str = "https://jf1.test";
const SERVER_2: &str = "https://jf2.test";
const PLEX: &str = "plex:machine-1";

fn account(user: &str, server: &str) -> Account {
    Account::new(Session {
        access_token: format!("token-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: server.into(),
        kind: ServerKind::Jellyfin,
    })
}

fn settings() -> MemoryStore {
    let s = MemoryStore::new();
    s.set("technikschild", Value::Bool(true)).unwrap();
    s.set("zurueckSek", Value::Int(15)).unwrap();
    s
}

fn dump(s: &MemoryStore) -> Vec<(String, Option<Value>)> {
    s.keys()
        .into_iter()
        .map(|k| (k.clone(), s.get(&k)))
        .collect()
}

// ---- F1 (S-1, S-2 sign-out half) ----

#[test]
fn a_cleared_settings_store_loses_no_account() {
    let secrets = MemorySecretStore::new();
    let kv = settings();
    let mut all = ServerBundles::default();
    add_account(&mut all, account("anna", SERVER_1));
    add_account(&mut all, account("ben", SERVER_1));
    save_bundles(&secrets, &all);
    // The OS purges the key-value store.
    for k in kv.keys() {
        kv.remove(&k).unwrap();
    }
    assert!(kv.keys().is_empty());
    let back = load_bundles(&secrets);
    assert_eq!(back.active().unwrap().accounts().len(), 2);
    assert_eq!(back, all);
}

#[test]
fn sign_out_keeps_every_setting() {
    let secrets = MemorySecretStore::new();
    let kv = settings();
    let anna = account("anna", SERVER_1);
    let mut all = ServerBundles::default();
    add_account(&mut all, anna.clone());
    save_bundles(&secrets, &all);
    let before = dump(&kv);
    assert!(sign_out_revoked(&mut all, &anna.account_key()).is_some());
    save_bundles(&secrets, &all);
    assert!(load_bundles(&secrets).is_empty());
    assert_eq!(dump(&kv), before, "sign-out touched the settings");
}

// ---- F2/F6: the Seerr session per (server, user) in the SecretStore ----

fn ok_mock() -> MockTransport {
    let ok = HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
    MockTransport::new()
        .route_response("auth/jellyfin", ok.clone())
        .route_response("auth/local", ok)
        .route("auth/me", 200, "{}")
        .route("auth/logout", 200, "{}")
}

/// A transport the test keeps a handle on, to read what was sent.
#[derive(Clone)]
struct Shared(Arc<MockTransport>);

impl HttpTransport for Shared {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        self.0.send(r).await
    }
}

type Vm = SeerrSetupVm<Shared, NoCookies>;

fn vm(t: MockTransport, secrets: &Arc<MemorySecretStore>) -> Vm {
    SeerrSetupVm::new(Shared(Arc::new(t)), NoCookies, "de").with_secrets(secrets.clone())
}

fn vm_with(t: &Shared, secrets: &Arc<MemorySecretStore>) -> Vm {
    SeerrSetupVm::new(t.clone(), NoCookies, "de").with_secrets(secrets.clone())
}

fn config() -> SeerrServerConfig {
    SeerrServerConfig::typed(ADDRESS, &[]).unwrap()
}

fn profile(server: &str, user: &str) -> SeerrProfile {
    SeerrProfile::new(server, user)
}

fn local(pw: &str) -> SignInKind {
    SignInKind::Local {
        email: "lena@example.com".into(),
        password: pw.into(),
    }
}

fn cookie_of(user: &str) -> String {
    format!("connect.sid=cookie-of-{user}")
}

fn seed(secrets: &MemorySecretStore, server: &str, user: &str) {
    secrets.set(&profile(server, user).cookie_slot(), &cookie_of(user));
}

fn open(v: &Vm, server: &str, user: &str, auto: Option<SignInKind>) {
    block_on(
        v.open_profile(&profile(server, user), false, Some(config()), false, || {
            auto
        }),
    );
}

#[test]
fn the_seerr_session_follows_the_server_profile_through_every_switch() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    seed(&secrets, SERVER_1, "B");
    let v = vm(ok_mock(), &secrets);
    // A on server 1 uses A's session.
    open(&v, SERVER_1, "A", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("A"));
    // B on server 1 uses B's, never A's.
    open(&v, SERVER_1, "B", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("B"));
    // Back to A.
    open(&v, SERVER_1, "A", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("A"));
    // C on server 2 has no session: sign-in, nothing carried over, nothing stored for C.
    open(&v, SERVER_2, "C", None);
    assert!(v.connection().is_none());
    assert_eq!(v.info().phase, SetupPhase::NotConnected);
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_2, "C"), Some(&config())).is_none());
    // Back to A: A's session is still there.
    open(&v, SERVER_1, "A", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("A"));
    // Plex: the machine id is the server, the home user the user; same rule.
    seed(&secrets, PLEX, "home-1");
    open(&v, PLEX, "home-1", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("home-1"));
    open(&v, PLEX, "home-2", None);
    assert!(
        v.connection().is_none(),
        "home-2 inherited home-1's session"
    );
    open(&v, PLEX, "home-1", None);
    assert_eq!(v.connection().unwrap().cookie, cookie_of("home-1"));
}

#[test]
fn a_profile_without_a_session_signs_in_and_only_its_own_slot_is_written() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let v = vm(ok_mock(), &secrets);
    open(&v, SERVER_1, "B", None);
    assert!(v.connection().is_none(), "B inherited A's session");
    block_on(v.sign_in("", &[], local("pw")));
    assert_eq!(v.info().phase, SetupPhase::Connected);
    let b = stored_seerr_session(&*secrets, &profile(SERVER_1, "B"), Some(&config())).unwrap();
    assert_eq!(b.cookie, "connect.sid=s%3Aneu");
    let a = stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).unwrap();
    assert_eq!(a.cookie, cookie_of("A"), "A's session was overwritten");
}

#[test]
fn a_session_the_server_refuses_is_removed_and_the_form_shows() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let t = MockTransport::new().route("auth/me", 401, "{}");
    let v = vm(t, &secrets);
    open(&v, SERVER_1, "A", None);
    assert_eq!(v.info().phase, SetupPhase::NotConnected);
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_none());
    // An unreachable Seerr is no verdict: the session stays.
    seed(&secrets, SERVER_1, "A");
    let off = vm(MockTransport::new().route("auth/me", 503, "{}"), &secrets);
    open(&off, SERVER_1, "A", None);
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_some());
}

#[test]
fn a_session_lost_after_connect_is_dropped_from_the_secret_store() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let v = vm(ok_mock(), &secrets);
    open(&v, SERVER_1, "A", None);
    assert_eq!(v.info().phase, SetupPhase::Connected);
    assert!(v.session_lost());
    let info = v.info();
    assert_eq!(info.phase, SetupPhase::Failed);
    assert!(!info.methods.is_empty(), "the sign-in row shows again");
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_none());
}

// ---- F3: Quick Connect users ----

#[test]
fn a_quick_connect_user_gets_a_password_field_for_seerr_only_and_it_is_never_stored() {
    let secrets = Arc::new(MemorySecretStore::new());
    let v = vm(ok_mock(), &secrets);
    block_on(
        v.open_profile(&profile(SERVER_1, "Q"), false, Some(config()), true, || {
            None
        }),
    );
    let info = v.info();
    assert_eq!(info.phase, SetupPhase::NotConnected);
    assert!(
        info.quick_connect_note
            .as_deref()
            .unwrap()
            .contains("Quick Connect")
    );
    assert!(info.methods.iter().any(|m| m.needs_password));
    let secret = "qc-Pa55word";
    block_on(v.sign_in(
        "",
        &[],
        SignInKind::Jellyfin {
            user: "q".into(),
            password: secret.into(),
        },
    ));
    assert_eq!(v.info().phase, SetupPhase::Connected);
    assert!(v.info().quick_connect_note.is_none());
    let mut seen = format!("{:?}{:?}", v.info(), v.connection());
    seen += &secrets
        .get(&profile(SERVER_1, "Q").cookie_slot())
        .unwrap_or_default();
    assert!(!seen.contains(secret), "the password was kept: {seen}");
}

// ---- F5 (S-4): sign-out posts the logout and clears locally even when it fails ----

#[test]
fn sign_out_posts_the_seerr_logout_and_clears_the_slot() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let t = Shared(Arc::new(ok_mock()));
    let v = vm_with(&t, &secrets);
    open(&v, SERVER_1, "A", None);
    block_on(v.sign_out());
    let logout =
        t.0.requests()
            .into_iter()
            .find(|r| r.url.path().ends_with("auth/logout"))
            .expect("no logout was posted");
    assert_eq!(logout.header("Cookie"), Some(cookie_of("A").as_str()));
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_none());
    assert_eq!(v.info().phase, SetupPhase::NotConnected);
}

#[test]
fn sign_out_clears_locally_when_the_server_fails_or_never_answers() {
    let base = || MockTransport::new().route("auth/me", 200, "{}");
    for t in [
        base().route_error("auth/logout", ErrorKind::InvalidServerUrl),
        base().route("auth/logout", 500, "{}"),
    ] {
        let secrets = Arc::new(MemorySecretStore::new());
        seed(&secrets, SERVER_1, "A");
        let v = vm(t, &secrets);
        open(&v, SERVER_1, "A", None);
        block_on(v.sign_out());
        assert!(
            stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_none()
        );
        assert_eq!(v.info().phase, SetupPhase::NotConnected);
        assert!(v.connection().is_none());
    }
}

// ---- F2 (S-3, S-7): no secret in Debug output ----

#[test]
fn no_secret_shows_in_a_formatted_dump() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let v = vm(ok_mock(), &secrets);
    open(&v, SERVER_1, "A", None);
    let access = v.connection().unwrap();
    let kind = local("hunter2-pw");
    let mut all = ServerBundles::default();
    add_account(&mut all, account("anna", SERVER_1));
    for text in [
        format!("{access:?}"),
        format!("{:?}", v.info()),
        format!("{:?}", profile(SERVER_1, "A")),
        format!("{kind:?}"),
        format!("{all:?}"),
    ] {
        for secret in [
            cookie_of("A").as_str(),
            "cookie-of-A",
            "hunter2-pw",
            "token-anna",
        ] {
            assert!(!text.contains(secret), "{secret} leaked in: {text}");
        }
    }
}

#[test]
fn disconnect_drops_the_slot_of_that_profile_only() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    seed(&secrets, SERVER_1, "B");
    let v = vm(ok_mock(), &secrets);
    open(&v, SERVER_1, "A", None);
    assert!(v.disconnect());
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config())).is_none());
    assert!(stored_seerr_session(&*secrets, &profile(SERVER_1, "B"), Some(&config())).is_some());
}

// ---- a late answer after a profile switch ----

/// Answers like the inner transport, but stays pending once so the test can switch profile meanwhile.
struct Gated {
    inner: Arc<MockTransport>,
    held: std::sync::atomic::AtomicBool,
}

impl HttpTransport for Gated {
    async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
        if !self.held.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let mut pending = true;
            std::future::poll_fn(|cx| {
                if std::mem::take(&mut pending) {
                    cx.waker().wake_by_ref();
                    std::task::Poll::Pending
                } else {
                    std::task::Poll::Ready(())
                }
            })
            .await;
        }
        self.inner.send(r).await
    }
}

#[test]
fn a_late_seerr_answer_after_a_profile_switch_is_dropped() {
    let secrets = Arc::new(MemorySecretStore::new());
    seed(&secrets, SERVER_1, "A");
    let gated = Gated {
        inner: Arc::new(ok_mock()),
        held: std::sync::atomic::AtomicBool::new(false),
    };
    let v = SeerrSetupVm::new(gated, NoCookies, "de").with_secrets(secrets.clone());
    // B has no session; its sign-in is in flight when the user switches to A.
    block_on(v.open_profile(
        &profile(SERVER_1, "B"),
        false,
        Some(config()),
        false,
        || None,
    ));
    let mut late = Box::pin(v.sign_in("", &[], local("pw")));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(
        late.as_mut().poll(&mut cx).is_pending(),
        "the answer must still be on its way"
    );
    // The switch: A's stored session is used.
    block_on(v.open_profile(
        &profile(SERVER_1, "A"),
        false,
        Some(config()),
        false,
        || None,
    ));
    assert_eq!(v.connection().unwrap().cookie, cookie_of("A"));
    // Now B's answer arrives.
    block_on(late);
    assert_eq!(
        v.connection().unwrap().cookie,
        cookie_of("A"),
        "the late answer replaced A's session"
    );
    assert!(
        stored_seerr_session(&*secrets, &profile(SERVER_1, "B"), Some(&config())).is_none(),
        "the late answer was stored for B"
    );
    assert_eq!(
        stored_seerr_session(&*secrets, &profile(SERVER_1, "A"), Some(&config()))
            .unwrap()
            .cookie,
        cookie_of("A")
    );
}
