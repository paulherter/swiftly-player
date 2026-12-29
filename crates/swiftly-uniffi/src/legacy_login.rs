//! The old Android facade's server and sign-in calls (`Kern.serverInfo/serverSearch/publicUser/quickConnect*/signIn/
//! embySignIn/onboarding*`) over the accounts model, answering the same JSON. Nothing is stored here: the session goes back
//! to Kotlin as text, like before; only the connected server, the server being added and the open Quick Connect code are held.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use serde_json::{Value, json};
use swiftly_accounts::{Account, CameFrom, identity_of_address, settle_session};
use swiftly_jellyfin::{
    LoginCode, OwnHeader, OwnHeaders, QuickConnectDeadline, ServerKind, Session, WaitEvent,
    discovery,
};
use swiftly_net::{ErrorKind, ServerMove};
use swiftly_vm::ServerClient;

use crate::accounts::{AccountsModel, TokioClock};
use crate::error::CoreError;
use crate::login::{DatagramHost, DiscoverInterface, FoundServerInfo};

#[derive(Clone)]
struct Target {
    url: String,
    kind: ServerKind,
}

#[derive(Default)]
struct Held {
    connected: Option<Target>,
    /// The stored session (`Kern.sessionSet`), for the calls that need a token.
    session: Option<Account>,
    onboarding: Option<Target>,
    /// What the last address check asked, when the own server answered it from another address.
    came: Option<CameFrom>,
    quick: Option<LoginCode>,
    rest: i64,
    /// The open wait: its code and the flag that ends it.
    wait: Option<(String, Arc<AtomicBool>)>,
}

/// The server and sign-in calls of one app.
#[derive(uniffi::Object)]
pub struct LegacyLogin {
    accounts: Arc<AccountsModel>,
    held: Mutex<Held>,
    /// Newest address check; an older one that finishes later sets nothing (`CheckState`).
    mark: AtomicU64,
}

#[uniffi::export]
impl AccountsModel {
    /// The old `Kern` server and sign-in calls.
    pub fn legacy_login(self: Arc<Self>) -> Arc<LegacyLogin> {
        Arc::new(LegacyLogin {
            accounts: self,
            held: Mutex::new(Held::default()),
            mark: AtomicU64::new(0),
        })
    }
}

fn no_server() -> CoreError {
    CoreError::Failed {
        message: "not connected".to_owned(),
    }
}

/// `"moved":{"from","to","ask","ownHeaders"}` (as `ServerMoveInfo`) on the answer of a check whose server answered from another address.
fn note_move(answer: &mut Value, moved: Option<&ServerMove>) {
    if let Some(m) = moved {
        answer["moved"] = json!({ "from": m.from, "to": m.to, "ask": m.ask, "ownHeaders": m.own });
    }
}

impl LegacyLogin {
    fn held<R>(&self, f: impl FnOnce(&mut Held) -> R) -> R {
        f(&mut self.held.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn target(&self, new_server: bool) -> Option<Target> {
        self.held(|h| {
            if new_server {
                h.onboarding.clone()
            } else {
                h.connected.clone()
            }
        })
    }

    fn client(
        &self,
        t: &Target,
    ) -> Result<ServerClient<crate::transport::ForeignTransport>, CoreError> {
        self.accounts
            .raw_client(&t.url, t.kind)
            .map_err(|e| self.accounts.failed_text(&e))
    }

    fn quick_client(
        &self,
        new_server: bool,
    ) -> Option<
        Arc<
            swiftly_jellyfin::JellyfinClient<
                swiftly_vm::Shared<crate::transport::ForeignTransport>,
            >,
        >,
    > {
        let t = self
            .target(new_server)
            .filter(|t| t.kind.is_jellyfin_wire())?;
        match self.accounts.raw_client(&t.url, t.kind) {
            Ok(ServerClient::Jellyfin(c)) => Some(c),
            _ => None,
        }
    }

    async fn check_address(
        &self,
        address: String,
        headers: String,
        onboarding: bool,
    ) -> Result<String, CoreError> {
        let candidates = typed_server_addresses(address.clone());
        if candidates.is_empty() {
            return Err(self.accounts.failed_text(&ErrorKind::InvalidServerUrl));
        }
        let own: Vec<swiftly_jellyfin::OwnHeader> =
            serde_json::from_str(&headers).unwrap_or_default();
        let mark = self.mark.fetch_add(1, Ordering::SeqCst) + 1;
        self.held(|h| h.came = None);
        let mut last: Option<CoreError> = None;
        for (index, candidate) in candidates.iter().cloned().enumerate() {
            let url = swiftly_net::Url::parse(&candidate).ok();
            let cleaned = OwnHeaders::cleaned(&own);
            let before = url.as_ref().map(OwnHeaders::registered);
            if let (Some(u), false) = (url.as_ref(), cleaned.is_empty()) {
                OwnHeaders::set_down(&cleaned, u);
            }
            let answer = match self.accounts.raw_client(&candidate, ServerKind::Jellyfin) {
                // An Engine answers the old public info as "Jellyfin Server 10.x"; its own answer gives its name and version.
                Ok(c) => c.detect_moved().await.map(|(d, moved)| {
                    let engine = matches!(d, swiftly_jellyfin::Detected::Engine(_));
                    self.accounts.note_engine(&candidate, engine);
                    if let Some(m) = &moved {
                        self.accounts.note_engine(&m.to, engine);
                    }
                    (d.public_info(), moved)
                }),
                Err(e) => Err(e),
            };
            match answer {
                Ok((info, moved)) => {
                    if self.mark.load(Ordering::SeqCst) != mark {
                        return Err(CoreError::Closed);
                    }
                    self.note_came(&candidate, moved.as_ref(), &cleaned);
                    let address = OwnHeaders::settled(
                        &candidate,
                        moved.as_ref(),
                        !cleaned.is_empty(),
                        before,
                    );
                    let target = Target {
                        url: address.clone(),
                        kind: ServerKind::Jellyfin,
                    };
                    self.held(|h| {
                        if onboarding {
                            h.onboarding = Some(target)
                        } else {
                            h.connected = Some(target)
                        }
                    });
                    let host = url
                        .as_ref()
                        .and_then(|u| u.host_str())
                        .unwrap_or_default()
                        .to_owned();
                    let mut o = json!({ "name": info.server_name.unwrap_or(host), "version": info.version.unwrap_or_default(), "adresse": address });
                    note_move(&mut o, moved.as_ref());
                    return Ok(o.to_string());
                }
                Err(e) => {
                    if let (Some(u), Some(b), false) = (url.as_ref(), before, cleaned.is_empty()) {
                        OwnHeaders::set_down(&b, u);
                    }
                    // The reason of the first attempt is the one that is shown.
                    if last.is_none() {
                        self.accounts.note_failure(&e);
                    }
                    last.get_or_insert_with(|| CoreError::Failed {
                        message: swiftly_vm::connection_error_text(
                            self.accounts.translator(),
                            &e,
                            &candidate,
                        ),
                    });
                    match self
                        .accounts
                        .http_gate(&e, candidates.get(index + 1).map(String::as_str))
                    {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(prompt) => {
                            // Nothing goes over http before the answer.
                            let shown = match &last {
                                Some(CoreError::Failed { message }) => message.clone(),
                                _ => String::new(),
                            };
                            return Ok(Self::insecure_json(
                                &prompt,
                                candidates.get(index + 1).map_or("", String::as_str),
                                &shown,
                            ));
                        }
                    }
                }
            }
        }
        Err(last.unwrap_or_else(|| self.accounts.failed_text(&ErrorKind::InvalidServerUrl)))
    }

    /// The `InsecureServer` answer of an address check: `{"unsicher":true,"adresse":<http address>,
    /// "host","frage","detail","erlauben","ablehnen","fehler"}`. All texts come from the core.
    fn insecure_json(
        prompt: &swiftly_vm::InsecurePrompt,
        http_address: &str,
        shown: &str,
    ) -> String {
        json!({
            "unsicher": true, "adresse": http_address, "host": prompt.host,
            "frage": prompt.question, "detail": prompt.detail,
            "erlauben": prompt.allow_label, "ablehnen": prompt.decline_label, "fehler": shown,
        })
        .to_string()
    }

    fn note_came(&self, asked: &str, moved: Option<&ServerMove>, typed: &[OwnHeader]) {
        let came = moved.filter(|m| m.own).map(|_| CameFrom {
            asked: asked.to_owned(),
            typed: typed.to_vec(),
        });
        self.held(|h| h.came = came);
    }

    #[cfg(test)]
    pub(crate) fn accounts_for_test(&self) -> &AccountsModel {
        &self.accounts
    }

    fn session_text(s: &Session) -> Result<String, CoreError> {
        serde_json::to_string(s).map_err(|e| CoreError::Failed {
            message: e.to_string(),
        })
    }
}

#[uniffi::export]
impl LegacyLogin {
    /// The answer to the `InsecureServer` question of an address check (`adresse` of its answer,
    /// `true` = connect anyway). Remembered for that server on this device. After `true` the shell
    /// checks the typed address again; after `false` it shows `fehler`.
    pub fn insecure_answer(&self, address: String, allow: bool) {
        self.accounts.remember_insecure(&address, allow);
    }

    /// The session of a sign-in as it is recorded, for `legacy_bundle_record`, [`Self::session_set`] and `forget_sign_in` alike:
    /// when the last address check led from a known address of the own server to a new one, it has the known address
    /// (`swiftly_accounts::settle_session`), else it is `session` unchanged. `refused`: the address of the row "sign in again" it was
    /// opened from. `bundle`: the accounts the host keeps. Headers typed for the check are registered under that
    /// address as well: the host stores the table (`legacy_own_headers_store`) after this call.
    pub fn session_settled(
        &self,
        session: String,
        refused: Option<String>,
        bundle: String,
    ) -> String {
        let (Some(came), Ok(fresh)) = (
            self.held(|h| h.came.clone()),
            serde_json::from_str::<Session>(&session),
        ) else {
            return session;
        };
        let asked = identity_of_address(&came.asked);
        let rows = self.accounts.sign_in_rows(Vec::new()).into_iter();
        let entry = refused
            .into_iter()
            .chain(rows.filter(|r| r.kind == fresh.kind).map(|r| r.server_url))
            .find(|address| identity_of_address(address) == asked);
        let at = fresh.server_url.clone();
        let all = crate::legacy_bundle::read(&bundle);
        let settled = settle_session(&all, fresh, Some(&came), entry.as_deref());
        if settled.server_url == at {
            return session;
        }
        Self::session_text(&settled).unwrap_or(session)
    }

    /// `Kern.sessionSet`: the connected server is the one of this session.
    pub fn session_set(&self, json: String) {
        // With its Plex block: without it a Plex server is asked at the stored address, unchecked.
        let account = serde_json::from_str::<Account>(&json)
            .or_else(|_| serde_json::from_str::<Session>(&json).map(Account::new));
        if let Ok(a) = account {
            self.held(|h| {
                h.connected = Some(Target {
                    url: a.session.server_url.clone(),
                    kind: a.session.kind,
                });
                h.session = Some(a);
            });
        }
    }

    /// `Kern.sessionClear`.
    pub fn session_clear(&self) {
        self.held(|h| {
            h.connected = None;
            h.session = None;
        });
    }

    /// Remembers a server checked elsewhere (the Emby check) as the one being added.
    pub fn onboarding_remember(&self, address: String, emby: bool) {
        self.held(|h| {
            h.onboarding = Some(Target {
                url: address,
                kind: if emby {
                    ServerKind::Emby
                } else {
                    ServerKind::Jellyfin
                },
            })
        });
    }

    /// `Kern.serverInfo`: `{"name","version","adresse":""}` of the connected server.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn server_info(&self) -> Result<String, CoreError> {
        let t = self.target(false).ok_or_else(no_server)?;
        let info = self
            .client(&t)?
            .check_reachability()
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        Ok(json!({ "name": info.server_name.unwrap_or_default(), "version": info.version.unwrap_or_default(), "adresse": "" }).to_string())
    }

    /// `Kern.serverSearchPause` in milliseconds.
    pub fn server_search_pause(&self) -> i64 {
        i64::from(discovery::PAUSE_SECONDS) * 1000
    }

    /// `Kern.serverSearch`: one round over the host's socket, merged with `known`, without the `except` addresses.
    /// `[{"id","name","adresse","kurz"}]`, sorted by name. Blocks for the listening time: call off the main thread.
    pub fn server_search(
        &self,
        socket: Arc<dyn DatagramHost>,
        interfaces: Vec<DiscoverInterface>,
        known: String,
        except: String,
    ) -> String {
        let before: Vec<discovery::FoundServer> = serde_json::from_str::<Vec<Value>>(&known)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                Some(discovery::FoundServer {
                    id: v.get("id")?.as_str()?.to_owned(),
                    name: v.get("name")?.as_str()?.to_owned(),
                    address: v.get("adresse")?.as_str()?.to_owned(),
                })
            })
            .collect();
        let taken: Vec<String> = serde_json::from_str(&except).unwrap_or_default();
        let taken: Vec<Option<&str>> = taken.iter().map(|a| Some(a.as_str())).collect();
        let now: Vec<discovery::FoundServer> = crate::login::discover(socket, interfaces)
            .into_iter()
            .map(Into::into)
            .collect();
        let shown = discovery::shown(&discovery::merged(&before, &now), &taken);
        Value::Array(
            shown
                .iter()
                .map(|s| {
                    let f = FoundServerInfo::from(s);
                    json!({ "id": f.id, "name": f.name, "adresse": f.address, "kurz": f.short_address })
                })
                .collect(),
        )
        .to_string()
    }

    /// `Kern.publicUser`: who is watching, from the connected or the added server; `[]` when there is none or the list is off.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn public_user(&self, new_server: bool) -> String {
        let Some(t) = self.target(new_server) else {
            return "[]".to_owned();
        };
        let Ok(ServerClient::Jellyfin(c)) = self.client(&t) else {
            return "[]".to_owned();
        };
        let Ok(list) = c.public_users().await else {
            return "[]".to_owned();
        };
        let rows: Vec<Value> = list
            .iter()
            .map(|u| {
                let mut o = json!({ "kennung": u.id, "name": u.name, "aktiv": false });
                if let Some(image) = c.user_image(u, 180) {
                    o["bild"] = Value::String(image.to_string());
                }
                o
            })
            .collect();
        Value::Array(rows).to_string()
    }

    /// Whether the connected or the added server has Quick Connect switched on (only Jellyfin has it).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_offered(&self, new_server: bool) -> bool {
        match self.quick_client(new_server) {
            Some(c) => c.quick_connect_enabled().await,
            None => false,
        }
    }

    /// `Kern.onboardingConnect`: checks a server without touching the session. `{"name","version","adresse","moved"?}`: `adresse`
    /// is the address to go on with, `moved` there when the server answered from another one ([`note_move`]).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn onboarding_connect(
        &self,
        address: String,
        headers: String,
    ) -> Result<String, CoreError> {
        self.check_address(address, headers, true).await
    }

    /// `Kern.linkUp`: like `onboarding_connect`, but the checked server becomes the connected one (the sign-in goes there).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn link_up(&self, address: String, headers: String) -> Result<String, CoreError> {
        self.check_address(address, headers, false).await
    }

    /// `Kern.sessionApplies`: `false` only when the server says the token is gone (401); a 403, no session or no network keeps it (`true`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn session_applies(&self) -> bool {
        let Some(s) = self.held(|h| h.session.clone()) else {
            return true;
        };
        match self.accounts.session_client(&s) {
            Ok(ServerClient::Jellyfin(c)) => c.session_applies_still().await,
            Ok(ServerClient::Plex(c)) => {
                swiftly_playback::media_server::MediaServer::session_applies_still(&*c).await
            }
            Err(_) => true,
        }
    }

    /// `Kern.signOff`: tells the server, then forgets the session here (Kotlin clears the storage).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sign_off(&self) {
        let session = self.held(|h| {
            h.connected = None;
            h.session.take()
        });
        if let Some(Ok(c)) = session.map(|s| self.accounts.session_client(&s)) {
            c.sign_off().await;
        }
    }

    /// `Kern.quickConnectShare`: approves the code of another device. `""` is done, `nichtAngemeldet` without a session, else the sentence.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_share(&self, code: String) -> String {
        let Some(s) = self.held(|h| h.session.clone()) else {
            return "nichtAngemeldet".to_owned();
        };
        let result = match self.accounts.session_client(&s) {
            Ok(ServerClient::Jellyfin(c)) => c.quick_connect_share(&code).await,
            Ok(ServerClient::Plex(_)) => Err(ErrorKind::NotAuthenticated),
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => String::new(),
            // No password was typed here: a 401 is a sign-in that ended.
            Err(e @ ErrorKind::Http { status: 401, .. }) => {
                self.accounts.note_failure(&e);
                swiftly_l10n::error_text::page_error(self.accounts.translator(), &e)
            }
            Err(e) => match self.accounts.failed_text(&e) {
                CoreError::Failed { message } => message,
                other => other.to_string(),
            },
        }
    }

    /// `Kern.embyCheck`: `{"result","name","version","adresse","konten":[{"id","name","image"?}],"found"?,"message"?,"moved"?}`; an Emby found is the server being added.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn emby_check(&self, address: String, headers: String) -> String {
        let out = |v: Value| v.to_string();
        let blank = |result: &str| json!({ "result": result, "name": "", "version": "", "adresse": "", "konten": [] });
        let candidates = typed_server_addresses(address.clone());
        if candidates.is_empty() {
            return out(blank("badAddress"));
        }
        let own: Vec<swiftly_jellyfin::OwnHeader> =
            serde_json::from_str(&headers).unwrap_or_default();
        let mark = self.mark.fetch_add(1, Ordering::SeqCst) + 1;
        self.held(|h| h.came = None);
        let mut last: Option<ErrorKind> = None;
        for (index, candidate) in candidates.iter().cloned().enumerate() {
            let url = swiftly_net::Url::parse(&candidate).ok();
            let cleaned = OwnHeaders::cleaned(&own);
            let before = url.as_ref().map(OwnHeaders::registered);
            if let (Some(u), false) = (url.as_ref(), cleaned.is_empty()) {
                OwnHeaders::set_down(&cleaned, u);
            }
            let client = self.accounts.raw_client(&candidate, ServerKind::Emby);
            let answer = match &client {
                Ok(c) => c.check_reachability_moved().await,
                Err(e) => Err(e.clone()),
            };
            let (info, moved) = match answer {
                Ok(i) => i,
                Err(e) => {
                    if let (Some(u), Some(b), false) = (url.as_ref(), before, cleaned.is_empty()) {
                        OwnHeaders::set_down(&b, u);
                    }
                    let next = candidates.get(index + 1).map(String::as_str);
                    let gate = self.accounts.http_gate(&e, next);
                    last = Some(e);
                    match gate {
                        Ok(true) => continue,
                        Ok(false) => break,
                        Err(prompt) => {
                            let mut o = blank("insecure");
                            o["adresse"] = Value::String(next.unwrap_or_default().to_owned());
                            o["host"] = Value::String(prompt.host);
                            o["frage"] = Value::String(prompt.question);
                            o["detail"] = Value::String(prompt.detail);
                            o["erlauben"] = Value::String(prompt.allow_label);
                            o["ablehnen"] = Value::String(prompt.decline_label);
                            return out(o);
                        }
                    }
                }
            };
            if self.mark.load(Ordering::SeqCst) != mark {
                return out(blank("other"));
            }
            if info.looks_like_jellyfin() {
                let mut o = blank("notEmby");
                o["adresse"] = Value::String(candidate);
                o["found"] = Value::String("Jellyfin".into());
                note_move(&mut o, moved.as_ref());
                return out(o);
            }
            self.note_came(&candidate, moved.as_ref(), &cleaned);
            let address =
                OwnHeaders::settled(&candidate, moved.as_ref(), !cleaned.is_empty(), before);
            let client = if address == candidate {
                client
            } else {
                self.accounts.raw_client(&address, ServerKind::Emby)
            };
            self.held(|h| {
                h.onboarding = Some(Target {
                    url: address.clone(),
                    kind: ServerKind::Emby,
                })
            });
            let mut users = Vec::new();
            if let Ok(ServerClient::Jellyfin(c)) = &client
                && let Ok(list) = c.public_users().await
            {
                for u in &list {
                    let mut o = json!({ "id": u.id, "name": u.name });
                    if let Some(image) = c.user_image(u, 180) {
                        o["image"] = Value::String(image.to_string());
                    }
                    users.push(o);
                }
            }
            let host = url
                .as_ref()
                .and_then(|u| u.host_str())
                .unwrap_or_default()
                .to_owned();
            let mut o = json!({
                "result": "ok", "name": info.server_name.unwrap_or(host), "version": info.version.unwrap_or_else(|| "?".into()),
                "adresse": address, "konten": users,
            });
            note_move(&mut o, moved.as_ref());
            return out(o);
        }
        if let Some(e @ ErrorKind::Transport(swiftly_net::TransportReason::LoginPage)) = &last {
            let message = match self.accounts.failed_text(e) {
                CoreError::Failed { message } => message,
                other => other.to_string(),
            };
            let mut o = blank("other");
            o["message"] = Value::String(message);
            return out(o);
        }
        let mut o = blank("unreachable");
        o["adresse"] = Value::String(address);
        out(o)
    }

    /// `Kern.onboardingCancel`.
    pub fn onboarding_cancel(&self) {
        self.held(|h| {
            h.onboarding = None;
            h.quick = None;
        });
    }

    /// The HTTP status of the last failed call of this login (one read): 401 is a wrong password.
    pub fn take_failed_status(&self) -> Option<u16> {
        self.accounts.take_failed_status()
    }

    /// The typed reason of the last failed address check (one read): no listener, unreachable or a certificate cause.
    pub fn take_failed_error(&self) -> Option<crate::login_flow::LoginFlowError> {
        self.accounts.take_failed_error()
    }

    /// `Kern.onboardingSignIn`: the session as JSON; it becomes active only through `sessionSet`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn onboarding_sign_in(
        &self,
        user: String,
        password: String,
    ) -> Result<String, CoreError> {
        let t = self.target(true).ok_or_else(no_server)?;
        let s = self
            .client(&t)?
            .authenticate(&user, &password)
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        Self::session_text(&s)
    }

    /// `Kern.embySignIn`: like `onboarding_sign_in`, only for a server checked as Emby.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn emby_sign_in(&self, user: String, password: String) -> Result<String, CoreError> {
        let t = self
            .target(true)
            .filter(|t| t.kind == ServerKind::Emby)
            .ok_or_else(no_server)?;
        let s = self
            .client(&t)?
            .authenticate(&user, &password)
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        Self::session_text(&s)
    }

    /// `Kern.signIn`: at the connected server; the new session is the connected one.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn sign_in(&self, user: String, password: String) -> Result<String, CoreError> {
        let t = self.target(false).ok_or_else(no_server)?;
        let s = self
            .client(&t)?
            .authenticate(&user, &password)
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        self.held(|h| {
            h.connected = Some(Target {
                url: s.server_url.clone(),
                kind: s.kind,
            })
        });
        Self::session_text(&s)
    }

    /// `Kern.quickConnectStart`: the short code.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_start(&self, new_server: bool) -> Result<String, CoreError> {
        let c = self.quick_client(new_server).ok_or_else(no_server)?;
        let code = c
            .quick_connect_start()
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        let short = code.code.clone();
        self.held(|h| h.quick = Some(code));
        Ok(short)
    }

    /// `Kern.quickConnectWait`: `freigegeben` when approved, empty when cancelled, else the closing sentence.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_wait(&self, new_server: bool) -> String {
        let code = self.held(|h| h.quick.clone());
        let (Some(c), Some(code)) = (self.quick_client(new_server), code) else {
            return swiftly_l10n::error_text::quick_connect_end_text(
                self.accounts.translator(),
                false,
            );
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.held(|h| {
            if let Some((_, old)) = h.wait.take() {
                old.store(true, Ordering::SeqCst);
            }
            h.rest = QuickConnectDeadline::SECONDS as i64;
            h.wait = Some((code.code.clone(), Arc::clone(&stop)));
        });
        let ended = Mutex::new(None::<WaitEvent>);
        let clock = TokioClock(Instant::now());
        c.quick_connect_wait(&code, &clock, |event| match event {
            WaitEvent::Rest(seconds) => {
                self.held(|h| h.rest = seconds);
                !stop.load(Ordering::SeqCst)
            }
            other => {
                *ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(other);
                false
            }
        })
        .await;
        let last = ended.lock().unwrap_or_else(PoisonError::into_inner).take();
        match last {
            Some(WaitEvent::Released) => "freigegeben".to_owned(),
            Some(WaitEvent::End(state)) => {
                self.held(|h| h.rest = 0);
                swiftly_l10n::error_text::quick_connect_end_text(
                    self.accounts.translator(),
                    QuickConnectDeadline::end_is_failure(state),
                )
            }
            _ => String::new(),
        }
    }

    /// `Kern.quickConnectRest`: seconds until the deadline.
    pub fn quick_connect_rest(&self) -> i64 {
        self.held(|h| h.rest)
    }

    /// `Kern.quickConnectWaitEnd`: stops the wait for `code`, if it is still the open one.
    pub fn quick_connect_wait_end(&self, code: String) {
        self.held(|h| {
            if h.wait.as_ref().is_some_and(|(c, _)| *c == code)
                && let Some((_, stop)) = h.wait.take()
            {
                stop.store(true, Ordering::SeqCst);
            }
        });
    }

    /// `Kern.quickConnectSignIn`: the approved code becomes the session (JSON).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quick_connect_sign_in(&self, new_server: bool) -> Result<String, CoreError> {
        let code = self.held(|h| h.quick.clone());
        let (Some(c), Some(code)) = (self.quick_client(new_server), code) else {
            return Err(no_server());
        };
        let s = c
            .sign_in_with_quick_connect(&code)
            .await
            .map_err(|e| self.accounts.failed_text(&e))?;
        self.held(|h| {
            h.quick = None;
            if !new_server {
                h.connected = Some(Target {
                    url: s.server_url.clone(),
                    kind: s.kind,
                });
            }
        });
        Self::session_text(&s)
    }
}

/// The addresses a typed server address stands for, in the order a check tries them: the address
/// with the scheme the core guessed (or the one that was typed), then, only for an address typed
/// without a scheme, the same address with the other scheme. Empty for unreadable input.
///
/// The ONE place a shell learns this from (u7-2b). A shell never guesses a scheme and never
/// classifies a host itself: it shows `first()` and keeps its own header table for both. Whether
/// the second address may be tried at all is the core's decision in the check itself
/// (`link_up`, `onboarding_connect`, `emby_check` and `swiftly_net::scheme_fallback`).
#[uniffi::export]
pub fn typed_server_addresses(raw: String) -> Vec<String> {
    let Some(first) = swiftly_jellyfin::normalize_server_url_string(&raw) else {
        return Vec::new();
    };
    let mut candidates = vec![first];
    // The other scheme only for an address typed without one (an explicit `://` is taken as meant).
    if !raw.contains("://")
        && let Some(other) = swiftly_jellyfin::reversed_server_url_string(&candidates[0])
    {
        candidates.push(other);
    }
    candidates
}

/// The same for a typed Seerr address (`Seerr::addresses`): scheme guessed by the same rule,
/// `/api/v1` and trailing slashes removed. Empty for unreadable input.
#[uniffi::export]
pub fn typed_seerr_addresses(raw: String) -> Vec<String> {
    swiftly_seerr::Seerr::addresses(&raw)
}
