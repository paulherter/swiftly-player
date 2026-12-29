//! The accounts model: saved accounts, sign-in, Quick Connect (with the wait loop), an extra
//! server, switch and remove. Over the host's secret store with the same keys and JSON as the
//! Swift `ServerBundles` (`konten`, `konten.emby`, `konten.plex`, `aktiveArt`).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use swiftly_accounts::{
    Account, ServerBundles, add_account, load_bundles, refresh_bundles, save_bundles,
    save_or_put_back, settle_session, sign_out_revoked,
};
use swiftly_jellyfin::{
    LoginCode, OwnHeader, QuickConnectDeadline, ServerKind, Session, WaitClock, WaitEvent,
};
use swiftly_l10n::error_text::readable_error;
use swiftly_l10n::{Locale, Translator};
use swiftly_model::PublicSystemInfo;
use swiftly_net::ErrorKind;
use swiftly_vm::{AccountRef, Host, ServerClient, make_client, make_signed_out_client};

use crate::error::CoreError;
use crate::login_flow::ServerMoveInfo;
use crate::plex_sign_in::PlexRouteInfo;
use crate::stores::SecretStore;
use crate::transport::ForeignTransport;

/// The address check a sign-in comes from, when the server answered it from another address (`ServerCheck::moved`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInFrom {
    /// The address that was asked.
    pub asked: String,
    /// The own headers typed for this check; empty when none were.
    pub typed: Vec<OwnHeader>,
}

impl From<SignInFrom> for swiftly_accounts::CameFrom {
    fn from(f: SignInFrom) -> Self {
        Self {
            asked: f.asked,
            typed: f.typed,
        }
    }
}

/// One saved account, without its token.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AccountInfo {
    /// `Session.accountKey`: server and user together.
    pub key: String,
    /// The user name.
    pub user_name: String,
    /// The user id on the server.
    pub user_id: String,
    /// The server address.
    pub server_url: String,
    /// Jellyfin, Emby or Plex.
    pub kind: ServerKind,
    /// The account in use.
    pub active: bool,
    /// Which server it belongs to (accounts on one server share it).
    pub server_identity: String,
}

/// What the server said about itself (the address check).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ServerCheck {
    /// Display name.
    pub name: Option<String>,
    /// Version.
    pub version: Option<String>,
    /// Server id.
    pub id: Option<String>,
    /// What the address is: Swiftly when `/swiftly/v1/system` named an Engine, else the kind asked for.
    pub kind: ServerKind,
    /// The Engine's admin switch "Anfragen" (true for every other server and when the Engine says nothing).
    pub requests_enabled: bool,
    /// The Engine's `features[]` (empty for every other server).
    pub features: Vec<String>,
    /// The server offers Quick Connect.
    pub quick_connect: bool,
    /// Users to pick from, if the server lists them: `(id, name)` pairs.
    pub public_users: Vec<PublicUserInfo>,
    /// The server answers from another address: the one to sign in at and to store (`ask`: only after the user said so).
    pub moved: Option<ServerMoveInfo>,
}

/// A user from the server's public list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PublicUserInfo {
    /// User id.
    pub id: String,
    /// User name.
    pub name: String,
}

/// A Quick Connect code to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QuickCode {
    /// The short code to type on the other device.
    pub code: String,
    /// The secret for polling and sign-in.
    pub confidential: String,
}

/// What asking for a Quick Connect code came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum QuickConnectStart {
    Code {
        code: QuickCode,
    },
    /// The server has Quick Connect switched off: the page goes straight to name and password. `text` says so where a
    /// page has no such way.
    SwitchedOff {
        text: String,
    },
}

/// The result of a sign-in.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SignedIn {
    /// The account now active (with its token, for the view models).
    pub account: AccountRef,
    /// There already was an account of this kind: a switch, not a first sign-in.
    pub was_switch: bool,
    /// The account lives at a server no stored account belonged to (an extra server).
    pub new_server: bool,
}

/// What the Quick Connect wait ended with.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QuickEnd {
    /// Set when the code was approved and the sign-in worked.
    pub signed_in: Option<SignedIn>,
    /// The closing sentence when it did not (expired, failed).
    pub message: Option<String>,
}

/// The address and user name of the account a server refused (see `AccountsModel::sign_in_hint`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInHint {
    /// The server address of the refused account.
    pub server_url: String,
    /// Its user name.
    pub user_name: String,
}

/// One server that needs a new sign-in: a row of the accounts page (see `AccountsModel::sign_in_rows`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignInRowInfo {
    /// The kind of server.
    pub kind: ServerKind,
    /// Where it was signed in; empty when the store cannot say.
    pub server_url: String,
    /// The user name of its last account; empty when unknown.
    pub user_name: String,
    /// The second line of the row ("Neu anmelden nötig", with the address when the kind has several servers).
    pub under: String,
}

/// A server a host keeps signed in outside the core's own store (Android's account list).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignedInServer {
    /// The kind of server.
    pub kind: ServerKind,
    /// Its address.
    pub server_url: String,
}

/// What a revoked account switched to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RevokedInfo {
    /// The user name that was dropped.
    pub dropped_name: String,
    /// The user name active now, if any is left.
    pub now_name: Option<String>,
    /// The key active now.
    pub now_key: Option<String>,
}

/// What the server says about an account (`accountDefaults`, `GET Users/{id}`). When the server
/// did not answer, `answered` is false and the other fields hold what the apps assume then:
/// downloads `unbekannt` (allowed), conversion allowed, quality choice offered.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AccountDefaultsInfo {
    /// The server answered.
    pub answered: bool,
    /// `Configuration.EnableNextEpisodeAutoPlay`; `None` if the server says nothing.
    pub next_episode_automatic: Option<bool>,
    /// The download permission as the Swift raw value: `unbekannt`, `erlaubt` or `verboten`.
    pub download_permission: String,
    /// Video conversion is allowed for the account.
    pub convert_allowed: bool,
    /// A smaller quality may be offered when downloading.
    pub download_quality_selectable: bool,
    /// `Policy.IsAdministrator`: the account may open the server page (false when the server says nothing, and
    /// for Plex).
    pub is_administrator: bool,
}

/// The host hears the seconds left once per second.
#[uniffi::export(with_foreign)]
pub trait QuickConnectListener: Send + Sync {
    /// Seconds until the code runs out.
    fn rest(&self, seconds: i64);
}

/// How long a sign-out waits for the server's answer before it gives up (the old apps fired the
/// request and did not wait at all).
const SIGN_OFF_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// The one edge length of every avatar (`AppModel.userImageEdge`): one address, one cache entry.
const AVATAR_EDGE: i64 = 480;

pub(crate) struct TokioClock(pub(crate) Instant);

impl WaitClock for TokioClock {
    fn now(&self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }
    async fn sleep(&self, seconds: f64) {
        tokio::time::sleep(crate::support::wait_duration(seconds)).await;
    }
}

/// Device-local store name of the answers to "connect to an unencrypted server anyway?".
const INSECURE_SECRET: &str = "unsichereServer";

/// The host's vault as the account list's store. It remembers a write or a removal that failed until
/// [`flush`](swiftly_accounts::SecretStore::flush) asks.
pub(crate) struct SecretsAdapter {
    host: Arc<dyn SecretStore>,
    failed: std::sync::atomic::AtomicBool,
}

impl SecretsAdapter {
    pub(crate) fn new(host: Arc<dyn SecretStore>) -> Self {
        Self {
            host,
            failed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn note(&self, done: Result<(), crate::stores::SecretError>) {
        if done.is_err() {
            self.failed.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl swiftly_accounts::SecretStore for SecretsAdapter {
    fn get(&self, name: &str) -> Option<String> {
        self.host.get(name.to_owned()).ok().flatten()
    }
    fn read(&self, name: &str) -> swiftly_accounts::SecretRead {
        match self.host.get(name.to_owned()) {
            Ok(Some(v)) => swiftly_accounts::SecretRead::Value(v),
            Ok(None) => swiftly_accounts::SecretRead::Missing,
            Err(_) => swiftly_accounts::SecretRead::Unreadable,
        }
    }
    fn set(&self, name: &str, value: &str) {
        // A failed write must not take the sign-in down: the account stays in memory and the old
        // stored value is untouched (the next successful save writes it). A sign-out and a change of the
        // account ask `flush` and say so.
        self.note(self.host.set(name.to_owned(), value.to_owned()));
    }
    fn remove(&self, name: &str) {
        self.note(self.host.remove(name.to_owned()));
    }
    fn flush(&self) -> bool {
        !self.failed.swap(false, std::sync::atomic::Ordering::SeqCst)
    }
}

/// Saved accounts and every way to add one.
#[derive(uniffi::Object)]
pub struct AccountsModel {
    secrets: SecretsAdapter,
    bundles: Mutex<ServerBundles>,
    transport: Arc<ForeignTransport>,
    host: Host,
    device_id: String,
    translator: Translator,
    /// The HTTP status of the last failed call, read once by `take_failed_status`.
    failed_status: Mutex<Option<u16>>,
    /// The typed reason of the last failed address check or sign-in, read once by `take_failed_error`.
    failed_error: Mutex<Option<crate::login_flow::LoginFlowError>>,
    /// Addresses an address check found to be a Swiftly Engine: the sign-in that follows stores that kind (no second question).
    engines: Mutex<std::collections::HashSet<String>>,
}

impl AccountsModel {
    pub(crate) fn build(
        secrets: Arc<dyn SecretStore>,
        transport: ForeignTransport,
        host: Host,
        device_id: String,
        locale: &str,
    ) -> Arc<Self> {
        let secrets = SecretsAdapter::new(secrets);
        let bundles = load_bundles(&secrets);
        Arc::new(Self {
            secrets,
            bundles: Mutex::new(bundles),
            transport: Arc::new(transport),
            host,
            device_id,
            translator: Translator::new(Locale::parse(locale)),
            failed_status: Mutex::new(None),
            engines: Mutex::new(std::collections::HashSet::new()),
            failed_error: Mutex::new(None),
        })
    }

    pub(crate) fn failed_text(&self, error: &ErrorKind) -> CoreError {
        self.failed(error)
    }

    /// Remembers the typed reason (http status, network code, certificate cause) behind a failure whose text is
    /// all the shell receives. Other kinds clear it, so a stale reason never outlives its call.
    pub(crate) fn note_failure(&self, error: &ErrorKind) {
        use crate::login_flow::LoginFlowError as E;
        let typed = match error {
            ErrorKind::Http { status, .. } => Some(E::Http { status: *status }),
            ErrorKind::Network { code } => Some(E::Network { code: *code }),
            ErrorKind::Certificate(cause) => Some(E::Certificate {
                cause: (*cause).into(),
            }),
            _ => None,
        };
        *self
            .failed_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = typed;
    }

    fn failed(&self, error: &ErrorKind) -> CoreError {
        self.note_failure(error);
        let status = match error {
            ErrorKind::Http { status, .. } => Some(*status),
            _ => None,
        };
        *self
            .failed_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = status;
        CoreError::Failed {
            message: readable_error(&self.translator, error),
        }
    }

    /// The http fallback gate (u7-9) for the old sign-in calls: `Ok(true)` try `next`, `Ok(false)`
    /// stop, `Err(prompt)` the `InsecureServer` question (nothing is sent over http).
    pub(crate) fn http_gate(
        &self,
        error: &ErrorKind,
        next: Option<&str>,
    ) -> Result<bool, swiftly_vm::InsecurePrompt> {
        let Some(next) = next else {
            return Ok(false);
        };
        let host = swiftly_vm::insecure_host(next).unwrap_or_default();
        let raw =
            swiftly_accounts::SecretStore::get(&self.secrets, INSECURE_SECRET).unwrap_or_default();
        let stored = swiftly_vm::choice_get(&raw, next);
        match swiftly_net::scheme_fallback(error, &host, stored) {
            swiftly_net::SchemeFallback::Stop => Ok(false),
            swiftly_net::SchemeFallback::TryHttp => Ok(true),
            swiftly_net::SchemeFallback::AskInsecure => {
                Err(swiftly_vm::insecure_prompt_text(&self.translator, &host))
            }
        }
    }

    /// Remembers the answer for the server of `url`, on this device.
    pub(crate) fn remember_insecure(&self, url: &str, allow: bool) {
        let raw =
            swiftly_accounts::SecretStore::get(&self.secrets, INSECURE_SECRET).unwrap_or_default();
        let choice = if allow {
            swiftly_net::InsecureChoice::Allow
        } else {
            swiftly_net::InsecureChoice::Decline
        };
        let raw = swiftly_vm::choice_put(&raw, url, choice);
        swiftly_accounts::SecretStore::set(&self.secrets, INSECURE_SECRET, &raw);
    }

    pub(crate) fn translator(&self) -> &Translator {
        &self.translator
    }

    pub(crate) fn transport(&self) -> Arc<ForeignTransport> {
        Arc::clone(&self.transport)
    }

    fn with_bundles<R>(&self, f: impl FnOnce(&mut ServerBundles) -> R) -> R {
        let mut guard = self
            .bundles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut guard)
    }

    /// The saved account `key` with its token.
    fn account_by_key(&self, key: &str) -> Option<AccountRef> {
        self.with_bundles(|all| {
            all.kinds()
                .into_iter()
                .find_map(|kind| all.bundle(kind).and_then(|b| b.account(key)))
                .map(|a| account_ref(a, &self.device_id))
        })
    }

    /// Writes the changed `all`. When that fails the store and `all` are what they were, and the error carries `text`, the
    /// sentence for the user.
    fn keep(
        &self,
        before: ServerBundles,
        all: &mut ServerBundles,
        text: String,
    ) -> Result<(), CoreError> {
        if save_or_put_back(&self.secrets, &before, all) {
            return Ok(());
        }
        *all = before;
        Err(CoreError::Failed { message: text })
    }

    /// Drops the account from the stores and wipes its cache; the active account afterwards. An error when the store could
    /// not write it: then the account is still there.
    fn remove_local(&self, key: &str) -> Result<Option<AccountRef>, CoreError> {
        self.with_bundles(|all| {
            if let Some(kind) = all
                .kinds()
                .into_iter()
                .find(|k| all.bundle(*k).is_some_and(|b| b.account(key).is_some()))
            {
                // Logout wipes what was cached for the account (under both spellings of its key).
                let own = all
                    .bundle(kind)
                    .and_then(|b| b.account(key))
                    .map(|a| account_ref(a, &self.device_id));
                let before = all.clone();
                let rest = all.bundle(kind).and_then(|b| b.removed(key));
                all.set(rest, kind);
                let text = swiftly_l10n::error_text::account_change_not_saved(&self.translator);
                self.keep(before, all, text)?;
                if let Some((cache, own)) = self.host.cache.as_ref().zip(own) {
                    cache.signed_out(&own, key);
                }
            }
            Ok(all
                .active()
                .map(|b| account_ref(b.active(), &self.device_id)))
        })
    }

    fn client(
        &self,
        address: &str,
        kind: ServerKind,
    ) -> Result<ServerClient<ForeignTransport>, CoreError> {
        self.raw_client(address, kind).map_err(|e| self.failed(&e))
    }

    /// Like `client`, with the plain error (the login model sorts it itself).
    pub(crate) fn raw_client(
        &self,
        address: &str,
        kind: ServerKind,
    ) -> Result<ServerClient<ForeignTransport>, ErrorKind> {
        make_signed_out_client(&self.transport, &self.host, kind, address, &self.device_id)
    }

    /// The client of a stored account (the login calls that need the token).
    pub(crate) fn session_client(
        &self,
        account: &Account,
    ) -> Result<ServerClient<ForeignTransport>, ErrorKind> {
        let account = account_ref(account, &self.device_id);
        swiftly_vm::make_client(&self.transport, &self.host, &account)
    }

    fn engine_key(address: &str) -> String {
        address.trim().trim_end_matches('/').to_lowercase()
    }

    /// An address check found a Swiftly Engine (or something else) at `address`.
    pub(crate) fn note_engine(&self, address: &str, is_engine: bool) {
        let mut set = self
            .engines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if is_engine {
            set.insert(Self::engine_key(address));
        } else {
            set.remove(&Self::engine_key(address));
        }
    }

    /// The kind an account at `address` is stored as: a Jellyfin sign-in at an address the check found to be a Swiftly
    /// Engine is an Engine account (the Engine also answers as "Jellyfin Server", so the host passes Jellyfin).
    pub(crate) fn kind_at(&self, address: &str, kind: ServerKind) -> ServerKind {
        let known = self
            .engines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&Self::engine_key(address));
        if kind == ServerKind::Jellyfin && known {
            ServerKind::Swiftly
        } else {
            kind
        }
    }

    pub(crate) fn adopt(&self, session: Session) -> SignedIn {
        self.adopt_account(Account::new(session))
    }

    /// [`Self::adopt`] after a check: an account the device knows stays with its address.
    fn adopt_from(&self, session: Session, from: Option<SignInFrom>) -> SignedIn {
        let came = from.map(Into::into);
        let session = self.with_bundles(|all| {
            if all.any_unreadable() {
                refresh_bundles(&self.secrets, all);
            }
            settle_session(all, session, came.as_ref(), None)
        });
        self.adopt(session)
    }

    /// Saves an account (with its Plex block, if any) and makes it the active one.
    pub(crate) fn adopt_account(&self, account: Account) -> SignedIn {
        let reference = account_ref(&account, &self.device_id);
        let key = account.account_key();
        let outcome = self.with_bundles(|all| {
            // The vault may have opened since the accounts could not be read.
            if all.any_unreadable() {
                refresh_bundles(&self.secrets, all);
            }
            let outcome = add_account(all, account);
            save_bundles(&self.secrets, all);
            // Under the lock a sign-out closes it with, and after the account is stored.
            if let Some(cache) = &self.host.cache {
                cache.signed_in(&reference.base_url, &reference.user_id, &key);
            }
            outcome
        });
        SignedIn {
            account: reference,
            was_switch: outcome.was_switch,
            new_server: outcome.new_server,
        }
    }
}

fn account_ref(account: &Account, device_id: &str) -> AccountRef {
    AccountRef {
        base_url: account.session.server_url.clone(),
        user_id: account.session.user_id.clone(),
        token: account.session.access_token.clone(),
        server_kind: account.session.kind,
        device_id: device_id.to_owned(),
        plex_machine_id: account.plex.as_ref().map(|p| p.machine_identifier.clone()),
        plex_account_token: account.plex.as_ref().map(|p| p.account_token.clone()),
        plex_is_local: account.plex.as_ref().map(|p| p.is_local),
    }
}

#[uniffi::export]
impl AccountsModel {
    /// Apple shows the system's own sentence for a network code the app has no sentence for (the
    /// Swift `readableError` on `NSError`). `message` is what a failed call gave; when it is the
    /// core's neutral sentence for `code`, this returns the sentence for the host's `system_text`
    /// (`localizedDescription`), otherwise `message` as it is.
    pub fn failure_text_system(&self, message: String, code: i32, system_text: String) -> String {
        if message == swiftly_l10n::error_text::readable_url_error(&self.translator, code, "") {
            swiftly_l10n::error_text::readable_url_error_system(
                &self.translator,
                code,
                &system_text,
            )
        } else {
            message
        }
    }

    /// Server kinds whose saved accounts could not be read at the start (locked vault, damaged entry): the shells list
    /// each as "needs sign-in" and never switch to it. The entries stay in the store untouched.
    pub fn needs_sign_in(&self) -> Vec<ServerKind> {
        self.with_bundles(|all| all.needs_sign_in())
    }

    /// The one-time notice for those accounts in the app's language, naming every server; `None` when all saved
    /// accounts could be read. The shells show it once at the start (profile list), together with the
    /// "needs sign-in" rows.
    pub fn unreadable_notice(&self) -> Option<String> {
        let (kinds, revoked) = self.with_bundles(|all| {
            let kinds = all.needs_sign_in();
            let revoked: Vec<bool> = kinds.iter().map(|k| all.revoked(*k)).collect();
            (kinds, revoked)
        });
        let names: Vec<&str> = kinds
            .iter()
            .zip(&revoked)
            .filter(|(_, r)| !**r)
            .map(|(k, _)| match k {
                ServerKind::Jellyfin => "Jellyfin",
                ServerKind::Emby => "Emby",
                ServerKind::Plex => "Plex",
                ServerKind::Swiftly => "Swiftly",
            })
            .collect();
        swiftly_l10n::error_text::needs_sign_in_notice(
            &self.translator,
            revoked.iter().any(|r| *r),
            &names,
        )
    }

    /// The start decision (u7-5 round 2): `true` when no account can be used but servers need a new sign-in, so the
    /// shell opens the accounts page with the notice and the rows instead of the first-run server picker.
    pub fn start_needs_sign_in(&self) -> bool {
        self.with_bundles(|all| {
            matches!(
                all.start_state(),
                swiftly_accounts::StartState::NeedsSignIn(_)
            )
        })
    }

    /// The server refused the token of this kind's last account in a host that keeps its own copy (Android's legacy
    /// bundle): the kind is listed as needing a new sign-in, now and after a restart.
    pub fn mark_revoked(&self, kind: ServerKind, server_url: String, user_name: String) {
        self.with_bundles(|all| {
            let hint = (!server_url.is_empty()).then_some(swiftly_accounts::SignInHint {
                server_url,
                user_name,
            });
            all.mark_revoked(kind, hint);
            save_bundles(&self.secrets, all);
        });
    }

    /// Every server that needs a new sign-in, one row each with its own address (F-52). `elsewhere` names the servers
    /// the host keeps signed in outside this store; hosts whose accounts live here pass an empty list.
    pub fn sign_in_rows(&self, elsewhere: Vec<SignedInServer>) -> Vec<SignInRowInfo> {
        let elsewhere: Vec<(ServerKind, String)> = elsewhere
            .into_iter()
            .map(|s| (s.kind, s.server_url))
            .collect();
        let label = self.needs_sign_in_label();
        self.with_bundles(|all| {
            all.sign_in_lines(&label, &elsewhere)
                .into_iter()
                .map(|(row, under)| {
                    let (server_url, user_name) = row
                        .hint
                        .map_or_else(Default::default, |h| (h.server_url, h.user_name));
                    SignInRowInfo {
                        kind: row.kind,
                        server_url,
                        user_name,
                        under,
                    }
                })
                .collect()
        })
    }

    /// The server refused an account the host has signed out itself: the server is listed as needing a new sign-in, also
    /// while other accounts of its kind stay signed in (`mark_revoked` drops those).
    pub fn note_refused(&self, kind: ServerKind, server_url: String, user_name: String) {
        self.with_bundles(|all| {
            let hint = (!server_url.is_empty()).then_some(swiftly_accounts::SignInHint {
                server_url,
                user_name,
            });
            all.note_refused(kind, hint);
            save_bundles(&self.secrets, all);
        });
    }

    /// The user signed in through the row of `server_url`: it is done, also when the server has a new address now.
    pub fn forget_sign_in(&self, kind: ServerKind, server_url: String) {
        self.with_bundles(|all| {
            let before = all.sign_in_rows();
            all.forget_sign_in(kind, &server_url);
            if all.sign_in_rows() != before {
                save_bundles(&self.secrets, all);
            }
        });
    }

    /// Where a kind that needs a new sign-in was signed in before, so the sign-in form opens with the address filled
    /// in; `None` when unknown (an unreadable entry) or when the kind does not need a sign-in.
    pub fn sign_in_hint(&self, kind: ServerKind) -> Option<SignInHint> {
        self.with_bundles(|all| {
            all.sign_in_hint(kind).map(|h| SignInHint {
                server_url: h.server_url.clone(),
                user_name: h.user_name.clone(),
            })
        })
    }

    /// The short label of such a row ("Neu anmelden nötig").
    pub fn needs_sign_in_label(&self) -> String {
        swiftly_l10n::error_text::needs_sign_in_label(&self.translator)
    }

    /// Reads the stored accounts again (after another process wrote them).
    pub fn reload(&self) {
        // Also the moment an account signed in while the vault was locked joins the stored ones.
        self.with_bundles(|all| refresh_bundles(&self.secrets, all));
    }

    /// Clears, once per device, the Seerr passwords stored under names of nobody signed in here
    /// (`swiftly_seerr::clear_stray_passwords`); `true` when the device is done. The host only lists and removes names.
    pub fn clear_stray_seerr_passwords(
        &self,
        names: Arc<dyn crate::seerr_stray::SeerrPasswordNames>,
    ) -> bool {
        crate::seerr_stray::clear(names, &*self.host.store, || {
            self.reload();
            self.with_bundles(|all| swiftly_vm::seerr_password_owners(all))
        })
    }

    /// Keeps what Seerr answered to those who are signed in here (or wait to sign in again and still have their session) and
    /// deletes the answers of everybody else (`swiftly_vm::SeerrStash::keep_only`). Call it after a sign-out, once the
    /// account's Seerr session has left the secure store, and a moment after every start: that also takes what an earlier
    /// version left. `false`: the names, a session or the accounts cannot be read now, and everything stays.
    pub fn keep_seerr_answers(
        &self,
        names: Arc<dyn crate::seerr_stray::SeerrPasswordNames>,
    ) -> bool {
        crate::seerr_stray::keep_answers(self.host.cache.as_ref(), &*names, &self.secrets, || {
            self.reload();
            Some(self.with_bundles(|all| all.clone()))
        })
    }

    /// Every saved account of every server kind; the one in use is marked.
    pub fn accounts(&self) -> Vec<AccountInfo> {
        self.with_bundles(|all| {
            let active_kind = all.active_kind();
            all.kinds()
                .into_iter()
                .filter_map(|kind| all.bundle(kind).map(|b| (kind, b)))
                .flat_map(|(kind, bundle)| {
                    let active_id = bundle.active_id().to_owned();
                    bundle
                        .accounts()
                        .iter()
                        .map(|a| AccountInfo {
                            key: a.account_key(),
                            user_name: a.session.user_name.clone(),
                            user_id: a.session.user_id.clone(),
                            server_url: a.session.server_url.clone(),
                            kind,
                            active: kind == active_kind && a.account_key() == active_id,
                            server_identity: a.server_identity(),
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        })
    }

    /// The account in use, with its token, if any is saved.
    pub fn active(&self) -> Option<AccountRef> {
        self.with_bundles(|all| {
            all.active()
                .map(|b| account_ref(b.active(), &self.device_id))
        })
    }

    /// Makes the saved account `key` the one in use. `None` when there is no such account. An error, with the sentence for
    /// the user, when the store could not write it: then the account before is still the one in use.
    pub fn switch_to(&self, key: String) -> Result<Option<AccountRef>, CoreError> {
        self.with_bundles(|all| {
            let Some((kind, mut bundle)) = all.kinds().into_iter().find_map(|k| {
                let b = all.bundle(k)?;
                b.account(&key).is_some().then(|| (k, b.clone()))
            }) else {
                return Ok(None);
            };
            let before = all.clone();
            bundle.switch_to(&key);
            all.set(Some(bundle), kind);
            all.switch_to(kind);
            let text = swiftly_l10n::error_text::account_change_not_saved(&self.translator);
            self.keep(before, all, text)?;
            Ok(all
                .active()
                .map(|b| account_ref(b.active(), &self.device_id)))
        })
    }

    /// Removes the saved account `key` (a sign-out), locally only. Returns the account in use
    /// afterwards. Hosts that sign out for real call [`Self::remove_and_sign_off`] instead. Fails like it.
    pub fn remove(&self, key: String) -> Result<Option<AccountRef>, CoreError> {
        self.remove_local(&key)
    }

    /// Signs the account `key` out for real, as the old apps did (`signOff`,
    /// JellyfinClient.swift:417, `AppModel.signOut`): the account is dropped locally right away
    /// (the same as [`Self::remove`]), then the server is told with `POST Sessions/Logout` so the
    /// token stops working there. The server call is best effort: when it fails or the server
    /// does not answer within [`SIGN_OFF_WAIT`], the account is gone locally all the same. Never
    /// use it to switch accounts: it withdraws the token. Returns the account in use afterwards.
    ///
    /// An error, with the sentence for the user, when the store could not write it: then the account is still signed in,
    /// here and at the server. Otherwise it would be back after the next start without anyone knowing.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn remove_and_sign_off(&self, key: String) -> Result<Option<AccountRef>, CoreError> {
        let own = self.account_by_key(&key);
        let active = self.remove_local(&key)?;
        if let Some(own) = own
            && let Ok(client) = make_client(&self.transport, &self.host, &own)
        {
            // A hanging server must not hold the sign-out; the result does not matter.
            let _ = tokio::time::timeout(SIGN_OFF_WAIT, client.sign_off()).await;
        }
        Ok(active)
    }

    /// Signs the account `key` out like [`Self::remove_and_sign_off`], but without waiting: the
    /// account is gone locally when this returns, and `POST Sessions/Logout` runs afterwards on
    /// the host's runtime (best effort, [`SIGN_OFF_WAIT`] at most). This is what `AppModel.signOut`
    /// needs: it drops the account synchronously and moves on to the next one. Fails like it too, before the server is told.
    pub fn remove_and_sign_off_later(&self, key: String) -> Result<Option<AccountRef>, CoreError> {
        let own = self.account_by_key(&key);
        let active = self.remove_local(&key)?;
        if let Some(own) = own
            && let Ok(client) = make_client(&self.transport, &self.host, &own)
        {
            self.host.spawner.spawn(Box::pin(async move {
                let _ = tokio::time::timeout(SIGN_OFF_WAIT, client.sign_off()).await;
            }));
        }
        Ok(active)
    }

    /// What the server says about the account `key` (`accountDefaults`, `GET Users/{id}`): the
    /// next-episode setting and the download and conversion permissions. The old apps asked on
    /// every library load; the answer is not stored by the core. Never fails: without an answer
    /// `answered` is false and the fields hold the assumed values.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn account_defaults(&self, key: String) -> Result<AccountDefaultsInfo, CoreError> {
        let gift = match self.account_by_key(&key) {
            Some(own) => match make_client(&self.transport, &self.host, &own) {
                Ok(client) => client.account_defaults().await,
                Err(_) => None,
            },
            None => None,
        };
        Ok(AccountDefaultsInfo {
            answered: gift.is_some(),
            next_episode_automatic: gift.and_then(|g| g.next_episode_automatic),
            download_permission: gift
                .map_or(
                    swiftly_rules::download_right::DownloadPermission::Unknown,
                    |g| g.download_permission(),
                )
                .raw_value()
                .to_owned(),
            convert_allowed: gift.and_then(|g| g.convert_allowed).unwrap_or(true),
            download_quality_selectable: gift.is_none_or(|g| g.download_quality_selectable()),
            is_administrator: gift.and_then(|g| g.is_administrator).unwrap_or(false),
        })
    }

    /// The profile picture address of the saved account `key` (`userImageURL(for:)`,
    /// AppModel.swift:1840): `Users/{id}/Images/Primary` of the account's own server at 480
    /// pixels, with its token. Plex keeps the plex.tv address from sign-in. `None` for an
    /// unknown account, a Plex account without a picture or an unusable address. The server
    /// answers 404 when the user has no picture; the view then shows the initial.
    pub fn avatar_address(&self, key: String) -> Option<String> {
        self.with_bundles(|all| {
            let account = all
                .kinds()
                .into_iter()
                .find_map(|kind| all.bundle(kind).and_then(|b| b.account(&key)))?;
            let session = &account.session;
            if session.kind == ServerKind::Plex {
                return account.plex.as_ref().and_then(|p| p.user_image.clone());
            }
            let base = swiftly_images::Url::parse(&session.server_url).ok()?;
            swiftly_images::ImageAddress::new(
                base,
                Some(session.access_token.clone()),
                session.kind,
            )
            .user(&session.user_id, None, AVATAR_EDGE)
            .map(|u| u.to_string())
        })
    }

    /// Whether the saved account `key` is the last one of its server. Ask before signing it out: then what is kept for the
    /// server as a whole (own headers, Seerr, pictures) goes with it, the headers after the server's answer.
    pub fn is_last_of_server(&self, key: String) -> bool {
        self.with_bundles(|all| swiftly_accounts::is_last_of_server(all, &key))
    }

    /// The server no longer accepts the token of `checked_key`: drops it, but only while it is
    /// still the account in use (a slow check must not sign out whoever switched meanwhile).
    pub fn sign_out_revoked(&self, checked_key: String) -> Option<RevokedInfo> {
        self.with_bundles(|all| {
            let outcome = sign_out_revoked(all, &checked_key)?;
            save_bundles(&self.secrets, all);
            Some(RevokedInfo {
                dropped_name: outcome.dropped_name,
                now_name: outcome.now_name,
                now_key: outcome.now_key,
            })
        })
    }

    /// A Plex server answered at another address (a change of network): keeps the new address,
    /// the token for it and the home/relay marks in the saved account `key`, which stays the
    /// account in use. `false` when there is no such Plex account.
    pub fn move_plex_route(&self, key: String, route: PlexRouteInfo) -> bool {
        self.with_bundles(|all| {
            let Some(mut bundle) = all.bundle(ServerKind::Plex).cloned() else {
                return false;
            };
            let Some(mut account) = bundle.account(&key).cloned() else {
                return false;
            };
            let Some(plex) = account.plex.clone() else {
                return false;
            };
            let before = bundle.active_id().to_owned();
            account.session.server_url = route.uri.clone();
            account.session.access_token = route.token.clone();
            account.plex = Some(swiftly_plex::PlexSessionDetails {
                is_local: route.is_local,
                is_relay: route.is_relay,
                ..plex
            });
            bundle.record(account);
            bundle.switch_to(&before);
            all.set(Some(bundle), ServerKind::Plex);
            save_bundles(&self.secrets, all);
            true
        })
    }

    /// Asks the server at `address` who it is, whether it offers Quick Connect and which users
    /// it lists. Nothing is saved.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn check_server(
        &self,
        address: String,
        kind: ServerKind,
    ) -> Result<ServerCheck, CoreError> {
        let client = self.client(&address, kind)?;
        // Plex and a kind the user picked as Plex have no Engine question; Jellyfin and Emby addresses may be an Engine.
        let (found, moved) = client.detect_moved().await.map_err(|e| self.failed(&e))?;
        let (kind, requests_enabled, features) = match &found {
            swiftly_jellyfin::Detected::Engine(e) => {
                (ServerKind::Swiftly, e.requests_on(), e.features.clone())
            }
            swiftly_jellyfin::Detected::Classic(_) => (kind, true, Vec::new()),
        };
        // An Engine found under another picked kind: the follow-up questions go through a client of its kind.
        let client = if kind == ServerKind::Swiftly {
            self.client(&address, kind)?
        } else {
            client
        };
        self.note_engine(
            &address,
            matches!(found, swiftly_jellyfin::Detected::Engine(_)),
        );
        if let Some(m) = &moved {
            self.note_engine(
                &m.to,
                matches!(found, swiftly_jellyfin::Detected::Engine(_)),
            );
        }
        let info: PublicSystemInfo = found.public_info();
        let (quick_connect, public_users) = match &client {
            ServerClient::Jellyfin(c) => {
                let quick = c.quick_connect_enabled().await;
                let users = c.public_users().await.unwrap_or_default();
                (quick && kind.is_jellyfin_wire(), users)
            }
            ServerClient::Plex(_) => (false, Vec::new()),
        };
        Ok(ServerCheck {
            name: info.server_name,
            version: info.version,
            id: info.id,
            kind,
            requests_enabled,
            features,
            quick_connect,
            public_users: public_users
                .into_iter()
                .map(|u| PublicUserInfo {
                    id: u.id,
                    name: u.name,
                })
                .collect(),
            moved: moved.map(Into::into),
        })
    }

    /// The HTTP status of the last failed call (one read), so the login flow can pick its own text
    /// (401 = wrong password) from the same core path on every platform.
    pub fn take_failed_status(&self) -> Option<u16> {
        self.failed_status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// The typed reason of the last failed address check or sign-in (one read): the login flow needs the
    /// kind (no listener, unreachable, certificate) to decide on the http question, and a thrown message has lost it.
    pub fn take_failed_error(&self) -> Option<crate::login_flow::LoginFlowError> {
        self.failed_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// Signs in with name and password and saves the account. A second server is added the same
    /// way: see `SignedIn::new_server`. `from`: the check before it, when the server answered from another address; the
    /// address the account is saved under is in the answer, and the host keeps the typed headers for that one.
    #[uniffi::method(async_runtime = "tokio", default(from = None))]
    pub async fn sign_in(
        &self,
        address: String,
        kind: ServerKind,
        user: String,
        password: String,
        from: Option<SignInFrom>,
    ) -> Result<SignedIn, CoreError> {
        let kind = self.kind_at(&address, kind);
        let client = self.client(&address, kind)?;
        let session = client
            .authenticate(&user, &password)
            .await
            .map_err(|e| self.failed(&e))?;
        Ok(self.adopt_from(session, from))
    }

    /// Asks for a Quick Connect code (Jellyfin only).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_start(&self, address: String) -> Result<QuickCode, CoreError> {
        let ServerClient::Jellyfin(c) = self.client(&address, ServerKind::Jellyfin)? else {
            return Err(CoreError::Failed {
                message: "no quick connect".to_owned(),
            });
        };
        let code = c.quick_connect_start().await.map_err(|e| self.failed(&e))?;
        Ok(QuickCode {
            code: code.code,
            confidential: code.confidential,
        })
    }

    /// [`Self::quick_connect_start`] for a page that also has name and password: a server with Quick Connect switched off
    /// is an answer, not a failure (F-263).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_begin(
        &self,
        address: String,
    ) -> Result<QuickConnectStart, CoreError> {
        let ServerClient::Jellyfin(c) = self.client(&address, ServerKind::Jellyfin)? else {
            return Err(CoreError::Failed {
                message: "no quick connect".to_owned(),
            });
        };
        match c.quick_connect_start().await {
            Ok(code) => Ok(QuickConnectStart::Code {
                code: QuickCode {
                    code: code.code,
                    confidential: code.confidential,
                },
            }),
            Err(e @ ErrorKind::Transport(swiftly_net::TransportReason::QuickConnectDisabled)) => {
                Ok(QuickConnectStart::SwitchedOff {
                    text: readable_error(&self.translator, &e),
                })
            }
            Err(e) => Err(self.failed(&e)),
        }
    }

    /// Waits for the approval of `code`: tells the listener the seconds left once a second, keeps
    /// asking when one question fails (only a 404 ends the wait), signs in when the code is
    /// approved and saves the account. Dropping the call (cancelling the task) stops it. `from` as in [`Self::sign_in`].
    #[uniffi::method(async_runtime = "tokio", default(from = None))]
    pub async fn quick_connect_wait(
        &self,
        address: String,
        code: QuickCode,
        listener: Arc<dyn QuickConnectListener>,
        from: Option<SignInFrom>,
    ) -> Result<QuickEnd, CoreError> {
        let kind = self.kind_at(&address, ServerKind::Jellyfin);
        let ServerClient::Jellyfin(c) = self.client(&address, kind)? else {
            return Err(CoreError::Failed {
                message: "no quick connect".to_owned(),
            });
        };
        let login = LoginCode {
            code: code.code,
            confidential: code.confidential,
        };
        let ended = Mutex::new(None::<WaitEvent>);
        let clock = TokioClock(Instant::now());
        c.quick_connect_wait(&login, &clock, |event| match event {
            WaitEvent::Rest(seconds) => {
                listener.rest(seconds);
                true
            }
            other => {
                *ended
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(other);
                false
            }
        })
        .await;
        let last = ended
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        match last {
            Some(WaitEvent::Released) => {
                let session = c
                    .sign_in_with_quick_connect(&login)
                    .await
                    .map_err(|e| self.failed(&e))?;
                Ok(QuickEnd {
                    signed_in: Some(self.adopt_from(session, from)),
                    message: None,
                })
            }
            Some(WaitEvent::End(state)) => Ok(QuickEnd {
                signed_in: None,
                message: Some(swiftly_l10n::error_text::quick_connect_end_text(
                    self.translator(),
                    QuickConnectDeadline::end_is_failure(state),
                )),
            }),
            _ => Ok(QuickEnd {
                signed_in: None,
                message: None,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
    use std::collections::HashMap;
    use swiftly_vm::{Spawner, SystemClock};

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
    struct Secrets(Mutex<HashMap<String, String>>);
    impl Secrets {
        /// An entry with this value is there and cannot be read.
        const LOCKED: &str = "locked";
    }
    impl SecretStore for Secrets {
        fn get(&self, name: String) -> Result<Option<String>, crate::stores::SecretError> {
            match self.0.lock().unwrap().get(&name).cloned() {
                Some(value) if value == Self::LOCKED => {
                    Err(crate::stores::SecretError::Unreadable { detail: value })
                }
                value => Ok(value),
            }
        }
        fn set(&self, name: String, value: String) -> Result<(), crate::stores::SecretError> {
            self.0.lock().unwrap().insert(name, value);
            Ok(())
        }
        fn remove(&self, name: String) -> Result<(), crate::stores::SecretError> {
            self.0.lock().unwrap().remove(&name);
            Ok(())
        }
    }

    /// Every server signs everybody in as the user named in the address.
    struct Servers;
    #[async_trait::async_trait]
    impl HttpClient for Servers {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            let user = if request.url.contains("two.example") {
                "anna"
            } else {
                "paul"
            };
            let body = format!(
                r#"{{"AccessToken":"tok-{user}","User":{{"Id":"id-{user}","Name":"{user}"}},"ServerId":"s"}}"#
            );
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: body.into_bytes(),
                url: None,
            })
        }
    }

    fn model(secrets: Arc<Secrets>) -> Arc<AccountsModel> {
        model_over(secrets, Arc::new(Servers))
    }

    fn model_over(
        secrets: Arc<impl SecretStore + 'static>,
        http: Arc<impl HttpClient + 'static>,
    ) -> Arc<AccountsModel> {
        model_with(secrets, http, None)
    }

    fn model_with(
        secrets: Arc<impl SecretStore + 'static>,
        http: Arc<impl HttpClient + 'static>,
        cache: Option<swiftly_vm::ViewCache>,
    ) -> Arc<AccountsModel> {
        let host = Host {
            spawner: Arc::new(Spawn),
            clock: Arc::new(SystemClock),
            store: Arc::new(NoStore),
            locale: Locale::parse("en"),
            device_name: "test".into(),
            client_version: "1".into(),
            zone: swiftly_vm::utc_zone(),
            cache,
        };
        AccountsModel::build(secrets, ForeignTransport(http), host, "dev".into(), "en")
    }

    /// The accounts are read anew from the vault: locked, or without an account, nothing goes; the other account's password
    /// stays, the stranger's goes.
    #[tokio::test]
    async fn stray_seerr_passwords_go_only_when_the_accounts_can_be_read() {
        use crate::seerr_stray::{SeerrPasswordNames, replica};
        /// The same vault, locked while the flag is set.
        #[derive(Default)]
        struct Lockable(Secrets, std::sync::atomic::AtomicBool);
        impl SecretStore for Lockable {
            fn get(&self, name: String) -> Result<Option<String>, crate::stores::SecretError> {
                if self.1.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(crate::stores::SecretError::Unreadable {
                        detail: "locked".into(),
                    });
                }
                self.0.get(name)
            }
            fn set(&self, name: String, value: String) -> Result<(), crate::stores::SecretError> {
                self.0.set(name, value)
            }
            fn remove(&self, name: String) -> Result<(), crate::stores::SecretError> {
                self.0.remove(name)
            }
        }
        let secrets = Arc::new(Lockable::default());
        let names = Arc::new(replica::Names::new("paul"));
        let clear = |m: &AccountsModel| {
            m.clear_stray_seerr_passwords(Arc::clone(&names) as Arc<dyn SeerrPasswordNames>)
        };
        let empty = model_over(Arc::clone(&secrets), Arc::new(Servers));
        assert!(!clear(&empty), "no account");
        empty
            .sign_in(
                replica::HOME.into(),
                ServerKind::Jellyfin,
                "paul".into(),
                "p".into(),
                None,
            )
            .await
            .unwrap();
        secrets.1.store(true, std::sync::atomic::Ordering::SeqCst);
        let locked = model_over(Arc::clone(&secrets), Arc::new(Servers));
        assert!(!clear(&locked), "locked");
        assert_eq!(names.count(), 2);
        secrets.1.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(clear(&locked), "read anew");
        assert_eq!(
            *names.0.lock().unwrap(),
            [swiftly_seerr::password_slot(replica::HOME, "paul")]
        );
    }

    /// The slots of the Seerr sessions in the vault, as a host lists them.
    struct Slots(Arc<Secrets>);
    impl crate::seerr_stray::SeerrPasswordNames for Slots {
        fn names(&self) -> Option<Vec<String>> {
            Some(self.0.0.lock().unwrap().keys().cloned().collect())
        }
        fn remove(&self, _: String) -> bool {
            true
        }
    }

    /// A device with two people, each with a session at one Seerr and an answer of it, and one of somebody an earlier version
    /// signed out.
    struct Device {
        vault: Arc<Secrets>,
        cache: swiftly_vm::ViewCache,
        model: Arc<AccountsModel>,
        keys: [String; 2],
    }
    impl Device {
        async fn new(http: Arc<impl HttpClient + 'static>) -> Self {
            let vault = Arc::new(Secrets::default());
            let cache = swiftly_vm::ViewCache::new(
                swiftly_cache::EntityCache::in_memory(swiftly_cache::CacheConfig::default())
                    .unwrap(),
            );
            let model = model_with(Arc::clone(&vault), http, Some(cache.clone()));
            let (first, second) = signed_in_pair(&model).await;
            let device = Self {
                vault,
                cache,
                model,
                keys: [first, second],
            };
            for who in ["paul", "anna"] {
                let access = format!(r#"{{"adresse":"https://s.test","keks":"sid={who}"}}"#);
                device.vault.set(Self::slot(who), access).unwrap();
            }
            for who in ["paul", "anna", "gone"] {
                device.stash(who).put("movie/9", b"{}");
            }
            device
        }
        fn slot(who: &str) -> String {
            swiftly_seerr::session_slot("https://media.test", who)
        }
        fn stash(&self, who: &str) -> Arc<dyn swiftly_seerr::BodyStash> {
            swiftly_vm::SeerrStash::for_connection(
                self.cache.clone(),
                "https://s.test",
                &format!("sid={who}"),
            )
        }
        fn has(&self, who: &str) -> bool {
            self.stash(who).get("movie/9").is_some()
        }
        fn sweep(&self) -> bool {
            self.model
                .keep_seerr_answers(Arc::new(Slots(Arc::clone(&self.vault))))
        }
        /// What a host does: the account, its session, then the rule.
        fn sign_out(&self, n: usize, who: &str) {
            self.model
                .remove_and_sign_off_later(self.keys[n].clone())
                .unwrap();
            self.vault.remove(Self::slot(who)).unwrap();
            assert!(self.sweep());
        }
    }

    /// One of two takes only their own answers, also with a server that never says a word, and one that comes late stays out; the
    /// last one leaves none.
    #[tokio::test]
    async fn a_sign_out_takes_the_seerr_answers_of_that_person_only() {
        let device = Device::new(Arc::new(Hangs)).await;
        let on_its_way = device.stash("paul");
        device.sign_out(0, "paul");
        assert_eq!((device.has("paul"), device.has("anna")), (false, true));
        on_its_way.put("movie/9", b"{}");
        assert!(!device.has("paul"), "late");
        let on_its_way = device.stash("anna");
        device.sign_out(1, "anna");
        on_its_way.put("movie/9", b"{}");
        assert!(!device.has("anna"));
        assert_eq!(
            device.cache.entity_cache().drop_scopes_from(""),
            0,
            "nothing"
        );
    }

    /// The start takes what an earlier version left. A refused account is no sign-out: its session waits in the vault, and so do
    /// its answers.
    #[tokio::test]
    async fn the_start_takes_leftovers_and_a_refused_account_keeps_its_answers() {
        let device = Device::new(Arc::new(Servers)).await;
        assert!(device.has("gone"), "premise");
        device
            .model
            .remove_and_sign_off_later(device.keys[0].clone())
            .unwrap();
        assert!(device.sweep());
        assert_eq!(
            ["paul", "anna", "gone"].map(|who| device.has(who)),
            [true, true, false]
        );
    }

    /// While the accounts cannot be read nobody knows whose the answers are: all of them stay, also a stranger's, until they can.
    #[tokio::test]
    async fn accounts_that_cannot_be_read_keep_every_seerr_answer() {
        let device = Device::new(Arc::new(Servers)).await;
        let open = device.vault.0.lock().unwrap().clone();
        for (name, value) in device.vault.0.lock().unwrap().iter_mut() {
            if !name.starts_with("seerr|") {
                *value = Secrets::LOCKED.to_owned();
            }
        }
        assert!(!device.sweep());
        let everybody = ["paul", "anna", "gone"];
        assert_eq!(everybody.map(|who| device.has(who)), [true; 3]);
        *device.vault.0.lock().unwrap() = open;
        assert!(device.sweep());
        assert_eq!(
            everybody.map(|who| device.has(who)),
            [true, true, false],
            "read again"
        );
    }

    /// What a page of the account loads after the sign-out is not kept; what the next sign-in loads is.
    #[tokio::test]
    async fn an_account_that_signed_out_gets_nothing_stored_until_it_is_back() {
        let device = Device::new(Arc::new(Servers)).await;
        let account = device
            .model
            .account_by_key(&device.keys[0])
            .expect("signed in");
        let scope = swiftly_vm::ViewCache::scope(&account);
        let store = || {
            let cache = device.cache.entity_cache();
            let row = ("film".to_owned(), b"{}".to_vec());
            let _ = cache.put_entities(&cache.ticket(&scope), "tile", &[row]);
            cache.get_entity(&scope, "tile", "film").is_some()
        };
        assert!(store());
        device.model.remove(device.keys[0].clone()).unwrap();
        assert!(!store());
        signed_in_pair(&device.model).await;
        assert!(store(), "the servers here give the same token again");
    }

    /// An Engine answers `/System/Info/Public` as "Jellyfin Server 10.11.3" and `/swiftly/v1/system` as itself.
    struct EngineServer;
    #[async_trait::async_trait]
    impl HttpClient for EngineServer {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            let body = if request.url.contains("swiftly/v1/system") {
                r#"{"product":"swiftly-engine","name":"Swiftly Engine","version":"0.1.0-rc.1.111","serverId":"e1"}"#
            } else if request.url.contains("System/Info/Public") {
                r#"{"ServerName":"Jellyfin Server","Version":"10.11.3","ProductName":"Jellyfin Server","Id":"e1"}"#
            } else {
                r#"{"AccessToken":"tok","User":{"Id":"id-paul","Name":"paul"},"ServerId":"e1"}"#
            };
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: body.as_bytes().to_vec(),
                url: None,
            })
        }
    }

    /// The card must not still say Jellyfin: the check names the Engine and its own version, and a sign-in the
    /// host sent as Jellyfin is stored as the Engine's account, so every shell shows "Swiftly Engine".
    #[tokio::test]
    async fn an_engine_is_checked_and_stored_as_swiftly_with_its_own_version() {
        let m = model_over(Arc::new(Secrets::default()), Arc::new(EngineServer));
        let check = m
            .check_server("http://engine.example".into(), ServerKind::Jellyfin)
            .await
            .unwrap();
        assert_eq!(check.kind, ServerKind::Swiftly);
        assert_eq!(check.name.as_deref(), Some("Swiftly Engine"));
        assert_eq!(check.version.as_deref(), Some("0.1.0-rc.1.111"));
        let found = Arc::clone(&m)
            .legacy_login()
            .link_up("http://engine.example".into(), "[]".into())
            .await
            .unwrap();
        assert!(
            found.contains("0.1.0-rc.1.111") && !found.contains("10.11.3"),
            "{found}"
        );
        let signed = m
            .sign_in(
                "http://engine.example".into(),
                ServerKind::Jellyfin,
                "paul".into(),
                "pw".into(),
                None,
            )
            .await
            .unwrap();
        assert_eq!(signed.account.server_kind, ServerKind::Swiftly);
    }

    #[tokio::test]
    async fn sign_in_adds_an_extra_server_and_switch_and_remove_keep_the_store_in_step() {
        let secrets = Arc::new(Secrets::default());
        let m = model(Arc::clone(&secrets));
        assert!(m.active().is_none());
        let first = m
            .sign_in(
                "https://one.example".into(),
                ServerKind::Jellyfin,
                "paul".into(),
                "pw".into(),
                None,
            )
            .await
            .unwrap();
        assert!(first.new_server && !first.was_switch);
        assert_eq!(first.account.token, "tok-paul");
        let second = m
            .sign_in(
                "https://two.example".into(),
                ServerKind::Jellyfin,
                "anna".into(),
                "pw".into(),
                None,
            )
            .await
            .unwrap();
        assert!(second.new_server && second.was_switch);
        let list = m.accounts();
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|a| a.active).count(), 1);
        assert_eq!(m.active().unwrap().user_id, "id-anna");
        // The stored bundle is what the Swift app reads: `konten` with the German keys.
        let stored = secrets.get("konten".into()).unwrap().unwrap();
        assert!(
            stored.contains("aktiveKennung") && stored.contains("konten"),
            "{stored}"
        );
        // A new core over the same store sees the same accounts.
        assert_eq!(model(Arc::clone(&secrets)).accounts().len(), 2);
        let back = m
            .switch_to(first.account.user_id.clone().replace("id-", ""))
            .unwrap()
            .is_none();
        assert!(back, "switching needs the account key, not the user name");
        let key = list
            .iter()
            .find(|a| a.user_name == "paul")
            .unwrap()
            .key
            .clone();
        assert_eq!(
            m.switch_to(key.clone()).unwrap().unwrap().user_id,
            "id-paul"
        );
        let left = m.remove(key).unwrap();
        assert_eq!(left.unwrap().user_id, "id-anna");
        assert_eq!(m.accounts().len(), 1);
    }

    #[tokio::test]
    async fn a_revoked_account_is_only_dropped_while_it_is_the_active_one() {
        let m = model(Arc::new(Secrets::default()));
        m.sign_in(
            "https://one.example".into(),
            ServerKind::Jellyfin,
            "paul".into(),
            "pw".into(),
            None,
        )
        .await
        .unwrap();
        m.sign_in(
            "https://two.example".into(),
            ServerKind::Jellyfin,
            "anna".into(),
            "pw".into(),
            None,
        )
        .await
        .unwrap();
        let other = m
            .accounts()
            .into_iter()
            .find(|a| a.user_name == "paul")
            .unwrap()
            .key;
        assert!(
            m.sign_out_revoked(other).is_none(),
            "the account is not the active one"
        );
        let anna = m
            .active()
            .map(|a| format!("{}|{}", a.base_url.to_lowercase(), a.user_id))
            .unwrap();
        let out = m.sign_out_revoked(anna).unwrap();
        assert_eq!(out.dropped_name, "anna");
        assert_eq!(out.now_name.as_deref(), Some("paul"));
    }

    #[tokio::test]
    async fn a_revoked_last_account_hands_its_address_to_the_sign_in_form() {
        let m = model(Arc::new(Secrets::default()));
        m.sign_in(
            "https://one.example".into(),
            ServerKind::Jellyfin,
            "paul".into(),
            "pw".into(),
            None,
        )
        .await
        .unwrap();
        assert!(m.sign_in_hint(ServerKind::Jellyfin).is_none(), "signed in");
        let key = m
            .active()
            .map(|a| format!("{}|{}", a.base_url.to_lowercase(), a.user_id))
            .unwrap();
        m.sign_out_revoked(key).unwrap();
        let hint = m.sign_in_hint(ServerKind::Jellyfin).expect("the address");
        assert_eq!(hint.server_url, "https://one.example");
        assert_eq!(hint.user_name, "paul");
        // The Android legacy path: the host names the address itself.
        m.mark_revoked(
            ServerKind::Emby,
            "https://emby.example".into(),
            "ben".into(),
        );
        assert_eq!(
            m.sign_in_hint(ServerKind::Emby).map(|h| h.server_url),
            Some("https://emby.example".into())
        );
    }

    /// F-52: two servers of one kind are two rows with their own addresses, next to an account that stays signed in.
    #[tokio::test]
    async fn every_refused_server_is_a_row_with_its_own_address() {
        let m = model(Arc::new(Secrets::default()));
        signed_in_pair(&m).await;
        let kind = ServerKind::Jellyfin;
        let note = |url: &str| m.note_refused(kind, url.into(), "paul".into());
        note("https://three.example");
        note("https://four.example");
        note("https://one.example"); // still signed in: no row
        assert_eq!(m.accounts().len(), 2, "nobody else is signed out");
        assert!(!m.start_needs_sign_in());
        let label = m.needs_sign_in_label();
        let rows = |elsewhere: &[&str]| {
            let servers = elsewhere.iter().map(|url| SignedInServer {
                kind,
                server_url: (*url).to_owned(),
            });
            m.sign_in_rows(servers.collect())
                .into_iter()
                .map(|r| (r.server_url, r.user_name, r.under))
                .collect::<Vec<_>>()
        };
        let row = |url: &str| {
            (
                url.to_owned(),
                "paul".to_owned(),
                format!("{label} \u{b7} paul \u{b7} {url}"),
            )
        };
        assert_eq!(
            rows(&[]),
            [row("https://three.example"), row("https://four.example")]
        );
        assert_eq!(
            rows(&["https://THREE.example/"]),
            [row("https://four.example")]
        );
        m.forget_sign_in(kind, "https://three.example".into());
        m.reload();
        assert_eq!(rows(&[]), [row("https://four.example")]);
        m.forget_sign_in(kind, "https://four.example".into());
        assert!(rows(&[]).is_empty());
    }

    /// Android keeps its accounts outside the core's store: the row names user and address, alone and beside an account.
    #[test]
    fn a_host_with_its_own_account_list_gets_the_same_rows() {
        let m = model(Arc::new(Secrets::default()));
        let kind = ServerKind::Emby;
        m.note_refused(kind, "https://emby.example".into(), "ben".into());
        assert!(m.start_needs_sign_in());
        let label = m.needs_sign_in_label();
        let under = format!("{label} \u{b7} ben \u{b7} https://emby.example");
        assert_eq!(m.sign_in_rows(Vec::new())[0].under, under);
        let other = SignedInServer {
            kind,
            server_url: "https://other.example".into(),
        };
        assert_eq!(m.sign_in_rows(vec![other])[0].under, under);
        m.forget_sign_in(kind, "https://emby.example".into());
        assert!(!m.start_needs_sign_in());
    }

    /// Answers sign-in like `Servers`, records every other request and answers it with `reply`.
    type Seen = (String, String, Option<String>);
    type Reply = Box<dyn Fn(&str) -> Result<NetResponse, HttpFailure> + Send + Sync>;
    struct Recording {
        seen: Mutex<Vec<Seen>>,
        reply: Reply,
    }
    impl Recording {
        fn new(
            reply: impl Fn(&str) -> Result<NetResponse, HttpFailure> + Send + Sync + 'static,
        ) -> Arc<Self> {
            Arc::new(Self {
                seen: Mutex::new(Vec::new()),
                reply: Box::new(reply),
            })
        }
        fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }
    }
    #[async_trait::async_trait]
    impl HttpClient for Recording {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            if request.url.contains("AuthenticateByName") {
                return Servers.send(request).await;
            }
            let auth = request
                .headers
                .iter()
                .find(|h| h.name.eq_ignore_ascii_case("authorization"))
                .map(|h| h.value.clone());
            self.seen.lock().unwrap().push((
                format!("{:?}", request.method),
                request.url.clone(),
                auth,
            ));
            (self.reply)(&request.url)
        }
    }

    fn ok(body: &str) -> Result<NetResponse, HttpFailure> {
        Ok(NetResponse {
            status: 200,
            headers: vec![],
            body: body.as_bytes().to_vec(),
            url: None,
        })
    }

    fn down() -> Result<NetResponse, HttpFailure> {
        Err(HttpFailure::Network { code: -1003 })
    }

    /// F-263: a server with Quick Connect switched off (401, older ones 503) is told apart from one that fails.
    #[tokio::test]
    async fn quick_connect_begin_tells_switched_off_from_a_failure() {
        let answers = |status: u16| {
            let http = Recording::new(move |_| {
                Ok(NetResponse {
                    status,
                    headers: vec![],
                    body: br#"{"Code":"123456","Secret":"sec"}"#.to_vec(),
                    url: None,
                })
            });
            model_over(Arc::new(Secrets::default()), http)
        };
        let begin = |m: Arc<AccountsModel>| async move {
            m.quick_connect_begin("https://one.example".into()).await
        };
        assert!(matches!(
            begin(answers(200)).await,
            Ok(QuickConnectStart::Code { code }) if code.code == "123456"
        ));
        for status in [401, 503] {
            assert!(matches!(
                begin(answers(status)).await,
                Ok(QuickConnectStart::SwitchedOff { text }) if !text.is_empty()
            ));
        }
        assert!(begin(answers(500)).await.is_err());
        let silent = model_over(Arc::new(Secrets::default()), Recording::new(|_| down()));
        assert!(begin(silent).await.is_err());
    }

    async fn signed_in_pair(m: &AccountsModel) -> (String, String) {
        m.sign_in(
            "https://one.example".into(),
            ServerKind::Jellyfin,
            "paul".into(),
            "pw".into(),
            None,
        )
        .await
        .unwrap();
        m.sign_in(
            "https://two.example".into(),
            ServerKind::Jellyfin,
            "anna".into(),
            "pw".into(),
            None,
        )
        .await
        .unwrap();
        let list = m.accounts();
        let key = |n: &str| list.iter().find(|a| a.user_name == n).unwrap().key.clone();
        (key("paul"), key("anna"))
    }

    fn plex_session() -> Session {
        Session {
            access_token: "plex-tok".into(),
            user_id: "7".into(),
            user_name: "pia".into(),
            server_url: "https://plex.example".into(),
            kind: ServerKind::Plex,
        }
    }

    #[tokio::test]
    async fn link_up_probes_the_other_scheme_only_for_an_address_without_one() {
        let refused = || Err(HttpFailure::Network { code: -1004 });
        let http = Recording::new(move |url| {
            if url.starts_with("http://") {
                ok(r#"{"ServerName":"Home","Version":"10.9"}"#)
            } else {
                refused()
            }
        });
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let login = m.legacy_login();
        // u7-2b (ledger row u7-2b): a public host typed without a scheme is asked on https only. Where
        // https does not listen the answer is the InsecureServer question; http is never tried.
        let found = login
            .link_up("box.example".into(), "[]".into())
            .await
            .unwrap();
        assert!(found.contains(r#""unsicher":true"#), "{found}");
        let tried: Vec<String> = http.seen().into_iter().map(|s| s.1).collect();
        assert!(!tried.is_empty(), "https must be tried");
        assert!(
            tried.iter().all(|u| u.starts_with("https://")),
            "http was tried for a public host: {tried:?}"
        );
        // A home or LAN host keeps its short road: http first, and the fallback gate lets it try the
        // other scheme without a question, where a public host is asked.
        let m2 = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let lan = m2
            .legacy_login()
            .link_up("192.168.1.5".into(), "[]".into())
            .await
            .unwrap();
        assert!(lan.contains("http://192.168.1.5"), "{lan}");
        let refused = swiftly_net::ErrorKind::Network { code: -1004 };
        for home in ["192.168.1.5", "box.local", "localhost"] {
            assert_eq!(
                swiftly_net::scheme_fallback(&refused, home, None),
                swiftly_net::SchemeFallback::TryHttp,
                "{home}"
            );
        }
        assert_eq!(
            swiftly_net::scheme_fallback(&refused, "box.example", None),
            swiftly_net::SchemeFallback::AskInsecure
        );
        let before = http.seen().len();
        assert!(
            login
                .link_up("https://box.example".into(), "[]".into())
                .await
                .is_err()
        );
        assert!(
            http.seen()[before..]
                .iter()
                .all(|s| s.1.starts_with("https://")),
            "an explicit scheme is not retried"
        );
    }

    /// Android asks whether the token still applies. The stored address is public http and answers as nobody known: the
    /// token does not go there before the search has said where the server is.
    ///
    /// Red with `plex: None` in `LegacyLogin::session_set`:
    /// `cargo test -p swiftly-uniffi --lib the_session_question_of_a_plex_account_waits_for_its_search`.
    #[tokio::test]
    async fn the_session_question_of_a_plex_account_waits_for_its_search() {
        const RESOURCES: &str = include_str!("../../swiftly-plex/tests/fixtures/resources.json");
        const IDENTITY: &str = include_str!("../../swiftly-plex/tests/fixtures/identity.json");
        const STORED: &str = "http://203.0.113.77:32400";
        let http = Recording::new(|url| {
            if url.contains("clients.plex.tv") {
                ok(RESOURCES)
            } else if !url.starts_with("https://84-1-2-3.") {
                down()
            } else if url.contains("/identity") {
                ok(IDENTITY)
            } else {
                ok(r#"{"MediaContainer":{}}"#)
            }
        });
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let login = m.legacy_login();
        login.session_set(format!(
            r#"{{"accessToken":"OLD","userID":"u1","userName":"n","serverURL":"{STORED}","kind":"plex","plex":{{"machineIdentifier":"MACHINE1","serverName":"","accountToken":"ACCOUNT","isLocal":false}}}}"#
        ));
        assert!(login.session_applies().await);
        let asked: Vec<String> = http.seen().into_iter().map(|s| s.1).collect();
        assert!(
            asked
                .iter()
                .any(|u| u.starts_with("https://84-1-2-3.") && u.contains("/library/sections")),
            "{asked:?}"
        );
        assert!(
            asked
                .iter()
                .all(|u| !u.starts_with(STORED) || u.contains("/identity")),
            "{asked:?}"
        );
    }

    /// An update signs nobody out. The accounts as 1.1.1 stored them (`konten.plex`, the older one without the later keys),
    /// started where nobody answers, and at home also where something else sits at the address and says 401. (A public
    /// address that says 401 is the server itself: that signs out, as before.)
    ///
    /// Red with `plex: None` in `LegacyLogin::session_set` (the 401 of a stranger then counts):
    /// `cargo test -p swiftly-uniffi --lib plex_accounts_stored_by_1_1_1_stay_signed_in`.
    #[tokio::test(start_paused = true)]
    async fn plex_accounts_stored_by_1_1_1_stay_signed_in() {
        for (at, strangers, block) in [
            (
                "http://192.168.77.5:32400",
                &[false, true][..],
                r#"{"machineIdentifier":"MACHINE1","serverName":"Home","accountToken":"ACCOUNT","isLocal":true,"isRelay":false,"homeUserUUID":"uuid-kid","userImage":"https://plex.tv/users/1.png"}"#,
            ),
            (
                "http://203.0.113.78:32400",
                &[false],
                r#"{"machineIdentifier":"MACHINE1","accountToken":"ACCOUNT"}"#,
            ),
        ] {
            let session = format!(
                r#"{{"accessToken":"OLD","userID":"7","userName":"pia","serverURL":"{at}","kind":"plex","plex":{block}}}"#
            );
            let bundle = format!(r#"{{"konten":[{session}],"aktiveKennung":"plex:MACHINE1|7"}}"#);
            for &stranger in strangers {
                let http = Recording::new(move |url| {
                    if stranger && url.starts_with(at) {
                        Ok(NetResponse {
                            status: 401,
                            headers: vec![],
                            body: vec![],
                            url: None,
                        })
                    } else {
                        down()
                    }
                });
                let secrets = Arc::new(Secrets::default());
                for (key, value) in [("konten.plex", bundle.as_str()), ("aktiveArt", "plex")] {
                    secrets.set(key.into(), value.into()).unwrap();
                }
                let m = model_over(Arc::clone(&secrets), Arc::clone(&http));
                let account = m.active().expect("still signed in");
                assert_eq!(account.base_url, at);
                assert_eq!(account.plex_machine_id.as_deref(), Some("MACHINE1"));
                assert_eq!(account.plex_account_token.as_deref(), Some("ACCOUNT"));
                let login = Arc::clone(&m).legacy_login();
                login.session_set(session.clone());
                assert!(login.session_applies().await, "{at} {stranger}");
                assert_eq!(m.accounts().len(), 1);
                assert_eq!(
                    secrets.get("konten.plex".into()).unwrap().as_deref(),
                    Some(bundle.as_str())
                );
            }
        }
    }

    /// A wrong password over the old sign-in calls: the status of the failed call is readable from
    /// `LegacyLogin` itself (the shells hold the login object, not the model), once.
    #[tokio::test]
    async fn legacy_login_reports_the_failed_status_once() {
        struct WrongPassword;
        #[async_trait::async_trait]
        impl HttpClient for WrongPassword {
            async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
                let (status, body) = if request.url.contains("AuthenticateByName") {
                    (401, "{}")
                } else {
                    (200, r#"{"ServerName":"Home","Version":"10.9"}"#)
                };
                Ok(NetResponse {
                    status,
                    headers: vec![],
                    body: body.as_bytes().to_vec(),
                    url: None,
                })
            }
        }
        let m = model_over(Arc::new(Secrets::default()), Arc::new(WrongPassword));
        let login = m.legacy_login();
        login
            .onboarding_connect("192.168.1.5:8096".into(), "[]".into())
            .await
            .unwrap();
        assert_eq!(login.take_failed_status(), None);
        assert!(
            login
                .onboarding_sign_in("paul".into(), "wrong".into())
                .await
                .is_err()
        );
        assert_eq!(login.take_failed_status(), Some(401));
        assert_eq!(login.take_failed_status(), None, "read once");
    }

    /// The shells only get a message from a failed address check; the typed reason (here: nobody listens)
    /// must be readable from the core once, or the login flow cannot offer http for a local server.
    #[tokio::test]
    async fn legacy_login_reports_the_failed_address_reason_once() {
        let http = Recording::new(|_| Err(HttpFailure::Network { code: -1004 }));
        let m = model_over(Arc::new(Secrets::default()), http);
        let login = Arc::clone(&m).legacy_login();
        assert!(
            login
                .onboarding_connect("192.168.1.5:8096".into(), "[]".into())
                .await
                .is_err()
        );
        assert_eq!(
            m.take_failed_error(),
            Some(crate::login_flow::LoginFlowError::Network { code: -1004 })
        );
        assert_eq!(m.take_failed_error(), None, "read once");
    }

    /// u7-2b, the road Android and Apple take (`LegacyLogin` over UniFFI: `linkUp`, `onboardingConnect`,
    /// `embyCheck`): a public IPv4 typed without a scheme is asked on https only. Where https does not
    /// listen the answer is the `InsecureServer` question, and nothing has gone out over http.
    #[tokio::test]
    async fn u7_2b_the_shell_calls_never_start_a_public_ip_on_http() {
        let http = Recording::new(move |url| {
            if url.starts_with("http://") {
                ok(r#"{"ServerName":"Home","Version":"10.9"}"#)
            } else {
                Err(HttpFailure::Network { code: -1004 })
            }
        });
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let login = m.legacy_login();
        for typed in [
            "203.0.113.7:8096",
            "8.8.8.8",
            "134744072",
            "[2001:db8::7]:8096",
        ] {
            let linked = login.link_up(typed.into(), "[]".into()).await.unwrap();
            assert!(linked.contains(r#""unsicher":true"#), "{typed}: {linked}");
            let added = login
                .onboarding_connect(typed.into(), "[]".into())
                .await
                .unwrap();
            assert!(added.contains(r#""unsicher":true"#), "{typed}: {added}");
            let emby = login.emby_check(typed.into(), "[]".into()).await;
            assert!(emby.contains(r#""result":"insecure""#), "{typed}: {emby}");
            let first = crate::legacy_login::typed_server_addresses(typed.into());
            assert!(first[0].starts_with("https://"), "{typed}: {first:?}");
        }
        let seen = http.seen();
        assert!(!seen.is_empty());
        assert!(
            seen.iter().all(|s| s.1.starts_with("https://")),
            "something went out over plain http: {seen:?}"
        );
        // The local network keeps its short road: http first, nothing to ask.
        let home = login
            .link_up("192.168.1.5:8096".into(), "[]".into())
            .await
            .unwrap();
        assert!(home.contains("http://192.168.1.5:8096"), "{home}");
        assert_eq!(
            crate::legacy_login::typed_seerr_addresses("203.0.113.7:5055".into())[0],
            "https://203.0.113.7:5055"
        );
    }

    #[tokio::test]
    async fn remove_and_sign_off_tells_the_server_with_the_accounts_own_token_and_drops_it() {
        let http = Recording::new(|_| ok(""));
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let (paul, _anna) = signed_in_pair(&m).await;
        let left = m.remove_and_sign_off(paul).await.unwrap();
        assert_eq!(left.unwrap().user_id, "id-anna");
        assert_eq!(m.accounts().len(), 1);
        let seen = http.seen();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].0, "Post");
        assert_eq!(seen[0].1, "https://one.example/Sessions/Logout");
        assert!(
            seen[0]
                .2
                .as_deref()
                .unwrap()
                .contains(r#"Token="tok-paul""#),
            "{:?}",
            seen[0].2
        );
    }

    #[tokio::test]
    async fn a_failing_or_unreachable_server_never_keeps_the_account() {
        let secrets = Arc::new(Secrets::default());
        let http = Recording::new(|_| down());
        let m = model_over(Arc::clone(&secrets), Arc::clone(&http));
        let (paul, _) = signed_in_pair(&m).await;
        assert_eq!(
            m.remove_and_sign_off(paul).await.unwrap().unwrap().user_id,
            "id-anna"
        );
        assert_eq!(m.accounts().len(), 1);
        assert_eq!(http.seen().len(), 1, "the call was tried");
        assert_eq!(
            model(secrets).accounts().len(),
            1,
            "the store has it gone too"
        );
        // A 500 answer is no different.
        let http = Recording::new(|_| {
            Ok(NetResponse {
                status: 500,
                headers: vec![],
                body: vec![],
                url: None,
            })
        });
        let m = model_over(Arc::new(Secrets::default()), http);
        let (_, anna) = signed_in_pair(&m).await;
        assert!(m.remove_and_sign_off(anna).await.unwrap().is_some());
        assert_eq!(m.accounts().len(), 1);
    }

    struct Hangs;
    #[async_trait::async_trait]
    impl HttpClient for Hangs {
        async fn send(&self, request: NetRequest) -> Result<NetResponse, HttpFailure> {
            if request.url.contains("AuthenticateByName") {
                return Servers.send(request).await;
            }
            std::future::pending().await
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_that_never_answers_does_not_hold_the_sign_out() {
        let m = model_over(Arc::new(Secrets::default()), Arc::new(Hangs));
        let (paul, _) = signed_in_pair(&m).await;
        let started = tokio::time::Instant::now();
        assert!(m.remove_and_sign_off(paul).await.unwrap().is_some());
        assert_eq!(m.accounts().len(), 1);
        assert_eq!(started.elapsed(), SIGN_OFF_WAIT);
    }

    #[tokio::test]
    async fn the_later_variant_drops_at_once_and_tells_the_server_afterwards() {
        let http = Recording::new(|_| ok(""));
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let (paul, _) = signed_in_pair(&m).await;
        let left = m.remove_and_sign_off_later(paul).unwrap();
        assert_eq!(left.unwrap().user_id, "id-anna");
        assert_eq!(m.accounts().len(), 1, "gone locally before any await");
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        let seen = http.seen();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].1, "https://one.example/Sessions/Logout");
        assert!(
            seen[0]
                .2
                .as_deref()
                .unwrap()
                .contains(r#"Token="tok-paul""#)
        );
    }

    /// A vault that can be read but takes no change while `full`.
    #[derive(Default)]
    struct FullVault {
        inner: Secrets,
        full: std::sync::atomic::AtomicBool,
    }
    impl FullVault {
        fn fill(&self, full: bool) {
            self.full.store(full, std::sync::atomic::Ordering::SeqCst);
        }
        fn room(&self) -> Result<(), crate::stores::SecretError> {
            if self.full.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(crate::stores::SecretError::Unwritable {
                    detail: "full".into(),
                });
            }
            Ok(())
        }
    }
    impl SecretStore for FullVault {
        fn get(&self, name: String) -> Result<Option<String>, crate::stores::SecretError> {
            self.inner.get(name)
        }
        fn set(&self, name: String, value: String) -> Result<(), crate::stores::SecretError> {
            self.room()?;
            self.inner.set(name, value)
        }
        fn remove(&self, name: String) -> Result<(), crate::stores::SecretError> {
            self.room()?;
            self.inner.remove(name)
        }
    }

    fn said<T>(answer: Result<T, CoreError>) -> String {
        match answer {
            Err(CoreError::Failed { message }) => message,
            Err(other) => other.to_string(),
            Ok(_) => "nothing".into(),
        }
    }

    /// F-142, for every shell: a sign-out the vault did not take leaves the account signed in, says so and does not tell the
    /// server; a change of the account leaves the one before. The next start sees the same. With room again both work.
    #[tokio::test]
    async fn a_vault_that_takes_no_change_keeps_the_accounts_and_says_so() {
        let vault = Arc::new(FullVault::default());
        let http = Recording::new(|_| ok(""));
        let m = model_over(Arc::clone(&vault), Arc::clone(&http));
        let (paul, anna) = signed_in_pair(&m).await;
        vault.fill(true);
        let tr = Translator::new(Locale::parse("en"));
        let not_saved = swiftly_l10n::error_text::account_change_not_saved(&tr);
        assert_ne!(not_saved, "Das hat nicht geklappt.", "translated");
        assert_eq!(said(m.remove(anna.clone())), not_saved);
        assert_eq!(said(m.remove_and_sign_off(anna.clone()).await), not_saved);
        assert_eq!(said(m.remove_and_sign_off_later(anna.clone())), not_saved);
        assert_eq!(said(m.switch_to(paul.clone())), not_saved);
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(http.seen().is_empty(), "{:?}", http.seen());
        let next_start = model_over(Arc::clone(&vault), Arc::clone(&http));
        for m in [&m, &next_start] {
            assert_eq!(m.accounts().len(), 2);
            assert_eq!(m.active().unwrap().user_id, "id-anna");
        }

        vault.fill(false);
        assert_eq!(m.switch_to(paul).unwrap().unwrap().user_id, "id-paul");
        assert_eq!(
            m.remove_and_sign_off(anna).await.unwrap().unwrap().user_id,
            "id-paul"
        );
        assert_eq!(http.seen().len(), 1);
        let next_start = model_over(vault, http);
        assert_eq!(next_start.accounts().len(), 1);
    }

    #[tokio::test]
    async fn an_unknown_key_signs_nothing_off() {
        let http = Recording::new(|_| ok(""));
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        signed_in_pair(&m).await;
        assert!(
            m.remove_and_sign_off("nobody|x".into())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(m.accounts().len(), 2);
        assert!(http.seen().is_empty());
    }

    #[tokio::test]
    async fn plex_signs_out_without_a_server_call() {
        let http = Recording::new(|_| ok(""));
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        m.adopt_account(Account::new(plex_session()));
        let key = m.accounts()[0].key.clone();
        assert!(m.remove_and_sign_off(key).await.unwrap().is_none());
        assert!(m.accounts().is_empty());
        assert!(
            http.seen().is_empty(),
            "Plex has no Sessions/Logout: {:?}",
            http.seen()
        );
    }

    #[tokio::test]
    async fn account_defaults_read_users_id_and_map_the_permissions() {
        let body = r#"{"Configuration":{"EnableNextEpisodeAutoPlay":false},
            "Policy":{"EnableContentDownloading":false,"EnableVideoPlaybackTranscoding":false,"EnableAudioPlaybackTranscoding":true}}"#;
        let http = Recording::new(move |_| ok(body));
        let m = model_over(Arc::new(Secrets::default()), Arc::clone(&http));
        let (paul, _) = signed_in_pair(&m).await;
        let got = m.account_defaults(paul).await.unwrap();
        assert_eq!(
            got,
            AccountDefaultsInfo {
                answered: true,
                next_episode_automatic: Some(false),
                download_permission: "verboten".into(),
                convert_allowed: false,
                // Video conversion is off, so there is no smaller quality to pick (the rule).
                download_quality_selectable: false,
                is_administrator: false,
            }
        );
        let seen = http.seen();
        assert_eq!(
            (seen[0].0.as_str(), seen[0].1.as_str()),
            ("Get", "https://one.example/Users/id-paul")
        );
        assert!(
            seen[0]
                .2
                .as_deref()
                .unwrap()
                .contains(r#"Token="tok-paul""#)
        );
    }

    #[tokio::test]
    async fn account_defaults_carry_the_administrator_flag() {
        let body = r#"{"Policy":{"IsAdministrator":true}}"#;
        let http = Recording::new(move |_| ok(body));
        let m = model_over(Arc::new(Secrets::default()), http);
        let (paul, _) = signed_in_pair(&m).await;
        assert!(m.account_defaults(paul).await.unwrap().is_administrator);
    }

    #[tokio::test]
    async fn account_defaults_without_an_answer_hold_the_assumed_values() {
        let http = Recording::new(|_| down());
        let m = model_over(Arc::new(Secrets::default()), http);
        let (paul, _) = signed_in_pair(&m).await;
        let got = m.account_defaults(paul).await.unwrap();
        assert_eq!(
            got,
            AccountDefaultsInfo {
                answered: false,
                next_episode_automatic: None,
                download_permission: "unbekannt".into(),
                convert_allowed: true,
                download_quality_selectable: true,
                is_administrator: false,
            }
        );
        assert!(
            !m.account_defaults("nobody|x".into())
                .await
                .unwrap()
                .answered
        );
    }

    #[tokio::test]
    async fn the_avatar_address_is_the_primary_image_at_480_with_the_token() {
        let m = model(Arc::new(Secrets::default()));
        let (paul, _) = signed_in_pair(&m).await;
        assert_eq!(
            m.avatar_address(paul).unwrap(),
            "https://one.example/Users/id-paul/Images/Primary?fillWidth=480&fillHeight=480&quality=90&ApiKey=tok-paul"
        );
        assert!(m.avatar_address("nobody|x".into()).is_none());
    }

    #[test]
    fn the_avatar_of_a_plex_account_is_the_address_from_plex_tv() {
        let m = model(Arc::new(Secrets::default()));
        let mut account = Account::new(plex_session());
        assert!(m.adopt_account(account.clone()).new_server);
        let key = m.accounts()[0].key.clone();
        assert_eq!(m.avatar_address(key), None, "no picture known");
        let m = model(Arc::new(Secrets::default()));
        account.plex = Some(swiftly_plex::PlexSessionDetails {
            machine_identifier: "m".into(),
            server_name: "s".into(),
            account_token: "a".into(),
            is_local: false,
            is_relay: false,
            home_user_uuid: None,
            user_image: Some("https://plex.tv/users/1.png".into()),
        });
        m.adopt_account(account);
        let key = m.accounts()[0].key.clone();
        assert_eq!(
            m.avatar_address(key).as_deref(),
            Some("https://plex.tv/users/1.png")
        );
    }

    #[test]
    fn an_unknown_network_code_gets_the_system_sentence_the_known_ones_keep_theirs() {
        let m = model(Arc::new(Secrets::default()));
        let neutral = |code| swiftly_l10n::error_text::readable_url_error(&m.translator, code, "");
        assert_eq!(
            m.failure_text_system(neutral(-1100), -1100, "The file does not exist.".into()),
            "The file does not exist."
        );
        assert_eq!(
            m.failure_text_system(neutral(-1001), -1001, "The request timed out.".into()),
            neutral(-1001)
        );
        assert_eq!(
            m.failure_text_system("Other sentence.".into(), -1100, "System.".into()),
            "Other sentence."
        );
    }

    /// A cancel for server B leaves the stored `allow` of server A (the UniFFI path of `remember_insecure`).
    #[test]
    fn cancel_on_server_b_keeps_the_allow_of_server_a() {
        let secrets = Arc::new(Secrets::default());
        let m = model(Arc::clone(&secrets));
        m.remember_insecure("http://a.example.com", true);
        m.remember_insecure("http://b.example.com", false);
        let raw = secrets
            .get(INSECURE_SECRET.into())
            .unwrap()
            .unwrap_or_default();
        assert_eq!(
            swiftly_vm::choice_get(&raw, "http://a.example.com"),
            Some(swiftly_net::InsecureChoice::Allow),
            "{raw}"
        );
        assert_eq!(
            swiftly_vm::choice_get(&raw, "http://b.example.com"),
            None,
            "{raw}"
        );
    }

    #[tokio::test]
    async fn a_refused_sign_in_leaves_its_http_status_for_the_login_flow() {
        struct Refuses(Option<u16>);
        #[async_trait::async_trait]
        impl HttpClient for Refuses {
            async fn send(&self, _request: NetRequest) -> Result<NetResponse, HttpFailure> {
                match self.0 {
                    Some(status) => Ok(NetResponse {
                        status,
                        headers: vec![],
                        body: b"{}".to_vec(),
                        url: None,
                    }),
                    None => Err(HttpFailure::Network { code: -1003 }),
                }
            }
        }
        let answer = |status: u16| Arc::new(Refuses(Some(status)));
        let sign = |m: Arc<AccountsModel>| async move {
            m.sign_in(
                "https://one.example".into(),
                ServerKind::Jellyfin,
                "paul".into(),
                "wrong".into(),
                None,
            )
            .await
        };
        let m = model_over(Arc::new(Secrets::default()), answer(401));
        assert!(sign(Arc::clone(&m)).await.is_err());
        assert_eq!(m.take_failed_status(), Some(401));
        assert_eq!(m.take_failed_status(), None, "read once");

        let m = model_over(Arc::new(Secrets::default()), answer(500));
        assert!(sign(Arc::clone(&m)).await.is_err());
        assert_eq!(m.take_failed_status(), Some(500));

        // No answer at all: no status, and a later success clears nothing it never had.
        let m = model_over(Arc::new(Secrets::default()), Arc::new(Refuses(None)));
        assert!(sign(Arc::clone(&m)).await.is_err());
        assert_eq!(m.take_failed_status(), None);
    }

    /// A server named `name` that is asked anywhere and answers from `at`.
    fn moved_to(at: &'static str, public: &'static str) -> Arc<Recording> {
        Recording::new(move |url| {
            if !url.ends_with("/System/Info/Public") {
                return Ok(NetResponse {
                    status: 404,
                    headers: Vec::new(),
                    body: Vec::new(),
                    url: None,
                });
            }
            let mut answer = ok(public)?;
            answer.url = Some(format!("{at}/System/Info/Public"));
            Ok(answer)
        })
    }

    const HOME: &str =
        r#"{"ServerName":"Home","Version":"10.9","Id":"s1","ProductName":"Jellyfin Server"}"#;
    const EMBY: &str = r#"{"ServerName":"Home","Version":"4.8.0","Id":"s1"}"#;

    /// The address check of the Android facade: the same name goes on at the new address, another name is only reported.
    #[tokio::test]
    async fn a_check_goes_on_at_the_new_address_of_the_same_name() {
        let m = model_over(
            Arc::new(Secrets::default()),
            moved_to("https://move-a.test:8920/tv", HOME),
        );
        let login = m.legacy_login();
        let headers = r#"[{"name":"X-Gate","wert":"made-up"}]"#;
        let text = login
            .link_up("http://move-a.test:8096".into(), headers.into())
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["adresse"], "https://move-a.test:8920/tv");
        assert_eq!(
            v["moved"],
            serde_json::json!({ "from": "http://move-a.test:8096", "to": "https://move-a.test:8920/tv",
                "ask": false, "ownHeaders": true })
        );
        let held = |a: &str| {
            swiftly_jellyfin::OwnHeaders::registered(&swiftly_net::Url::parse(a).unwrap()).len()
        };
        assert_eq!(held("https://move-a.test:8920/tv"), 1);
        assert_eq!(held("http://move-a.test:8096"), 0);
    }

    /// A server that answers from `at` and takes every sign-in.
    fn signs_in_at(at: &'static str) -> Arc<Recording> {
        Recording::new(move |url| {
            let body = if url.ends_with("/System/Info/Public") {
                HOME
            } else if url.ends_with("/Users/AuthenticateByName") {
                r#"{"User":{"Id":"u1","Name":"anna"},"AccessToken":"made-up","ServerId":"s1"}"#
            } else {
                return Ok(NetResponse {
                    status: 404,
                    headers: Vec::new(),
                    body: Vec::new(),
                    url: None,
                });
            };
            let mut answer = ok(body)?;
            let path = url.splitn(4, '/').nth(3).unwrap_or_default();
            answer.url = Some(format!("{at}/{path}"));
            Ok(answer)
        })
    }

    fn headers_at(address: &str) -> Vec<OwnHeader> {
        swiftly_jellyfin::OwnHeaders::registered(&swiftly_net::Url::parse(address).unwrap())
    }

    /// Android keeps the list itself: the session it records, the running one and the finished row have one address.
    #[tokio::test]
    async fn a_known_account_of_the_facade_keeps_its_address_and_the_typed_headers() {
        let (old, new) = ("http://keep-a.test:8096", "https://keep-a.test");
        let secrets = Arc::new(Secrets::default());
        let login = model_over(Arc::clone(&secrets), signs_in_at(new)).legacy_login();
        let typed = r#"[{"name":"X-Gate","wert":"made-up"}]"#;
        login
            .onboarding_connect(old.into(), typed.into())
            .await
            .unwrap();
        let session = login
            .onboarding_sign_in("anna".into(), "made-up".into())
            .await
            .unwrap();
        let at = |s: &str| {
            let v: serde_json::Value = serde_json::from_str(s).unwrap();
            v["serverURL"].as_str().unwrap_or_default().to_owned()
        };
        assert_eq!(at(&session), new);
        // Nobody knows the old address: a first sign-in.
        let first = login.session_settled(session.clone(), None, String::new());
        assert_eq!(first, session);
        assert!(headers_at(old).is_empty());
        // The row of a refused account.
        let again = login.session_settled(session.clone(), Some(old.into()), String::new());
        assert_eq!(at(&again), old);
        assert_eq!(headers_at(old).len(), 1);
        // A second person beside a stored account.
        let there = again.replace("u1", "u2");
        let bundle = crate::legacy_bundle::legacy_bundle_record(there, String::new());
        let second = login.session_settled(session.clone(), None, bundle.clone());
        assert_eq!(at(&second), old);
        let both = crate::legacy_bundle::legacy_bundle_record(second, bundle);
        assert!(!both.contains(new), "{both}");
        // The core's own list of refused servers counts too.
        login
            .accounts_for_test()
            .mark_revoked(ServerKind::Jellyfin, old.into(), "anna".into());
        let own = login.session_settled(session.clone(), None, String::new());
        assert_eq!(at(&own), old);
        // After a restart nothing is remembered: without a check the session stays as it is, with one it is as before.
        let restarted = model_over(secrets, signs_in_at(new)).legacy_login();
        let unchecked = restarted.session_settled(session.clone(), Some(old.into()), String::new());
        assert_eq!(unchecked, session);
        restarted
            .onboarding_connect(old.into(), "[]".into())
            .await
            .unwrap();
        let own = restarted.session_settled(session.clone(), None, String::new());
        assert_eq!(at(&own), old);
        // The next check starts anew.
        login
            .onboarding_connect(new.into(), "[]".into())
            .await
            .unwrap();
        let direct = login.session_settled(session.clone(), Some(old.into()), String::new());
        assert_eq!(direct, session);
    }

    #[tokio::test]
    async fn a_known_account_keeps_its_address_and_a_first_one_the_new() {
        let (old, new) = ("http://keep-b.test:8096", "https://keep-b.test");
        let m = model_over(Arc::new(Secrets::default()), signs_in_at(new));
        let sign = async |from: Option<SignInFrom>| {
            let (kind, name) = (ServerKind::Jellyfin, "anna".to_owned());
            let signed = m
                .sign_in(new.into(), kind, name, "made-up".into(), from)
                .await
                .unwrap();
            signed.account.base_url
        };
        let from = Some(SignInFrom {
            asked: old.into(),
            typed: vec![OwnHeader::new("X-Gate", "made-up")],
        });
        assert_eq!(sign(from.clone()).await, new);
        assert!(headers_at(old).is_empty());
        let key = m.accounts()[0].key.clone();
        m.remove(key).unwrap();
        m.mark_revoked(ServerKind::Jellyfin, old.into(), "anna".into());
        assert_eq!(sign(None).await, new);
        m.mark_revoked(ServerKind::Jellyfin, old.into(), "anna".into());
        assert_eq!(sign(from).await, old);
        assert_eq!(headers_at(old).len(), 1);
    }

    #[tokio::test]
    async fn a_check_only_reports_another_name() {
        let m = model_over(
            Arc::new(Secrets::default()),
            moved_to("https://move-other.test", HOME),
        );
        let login = Arc::clone(&m).legacy_login();
        let text = login
            .onboarding_connect("https://move-b.test".into(), "[]".into())
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["adresse"], "https://move-b.test");
        assert_eq!(v["moved"]["to"], "https://move-other.test");
        assert_eq!(v["moved"]["ask"], true);
        // Nobody has said yes: the sign-in still belongs to the typed address.
        let session = login
            .onboarding_sign_in("anna".into(), "made-up".into())
            .await
            .unwrap();
        assert!(session.contains("https://move-b.test"), "{session}");

        let check = m
            .check_server("https://move-b.test".into(), ServerKind::Jellyfin)
            .await
            .unwrap();
        let moved = check.moved.expect("moved");
        assert_eq!(
            (moved.to.as_str(), moved.ask, moved.own_headers),
            ("https://move-other.test", true, false)
        );
    }

    #[tokio::test]
    async fn an_emby_check_goes_on_at_the_new_address_and_http_is_never_one() {
        for (typed, at, address, moved) in [
            (
                "http://move-c.test:8096",
                "https://move-c.test",
                "https://move-c.test",
                true,
            ),
            (
                "https://move-c.test",
                "http://move-c.test:8096",
                "https://move-c.test",
                false,
            ),
        ] {
            let m = model_over(Arc::new(Secrets::default()), moved_to(at, EMBY));
            let text = m.legacy_login().emby_check(typed.into(), "[]".into()).await;
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v["result"], "ok", "{text}");
            assert_eq!(v["adresse"], address, "{typed}");
            assert_eq!(v.get("moved").is_some(), moved, "{typed}");
        }
    }
}
