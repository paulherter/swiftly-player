use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;
use swiftly_net::{HttpRequest, HttpTransport, Method, Url};
use swiftly_proto::auth::RedactedString;
use swiftly_proto::v1::play::{
    BandwidthLast, Capabilities, CapabilitiesId, PlanRequest, PlanResponse, PrepareRequest,
    PrepareResponse, ProgressRequest, SearchResults, StopRequest,
};
use swiftly_proto::v1::{
    ErrorBody, ExtraList, Home, Id, Item, ItemKind, ItemPage, LatestPage, LibraryList,
    LoginRequest, LoginResponse, Me, PeoplePage, PersonDetail, QuickConnectInfo, QuickConnectPoll,
    QuickConnectRequest, QuickConnectStart, SyncPage, System, UserData, UserDataPatch,
};

use crate::error::{ApiCode, EngineError};
use crate::map;

/// Longest wait of one Quick Connect poll: the Engine answers 204 after 25 s at the latest.
const QUICK_CONNECT_POLL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(40);

/// Who the client says it is at sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Stable id of this installation.
    pub device_id: String,
    /// Name of the device in the Engine's device list.
    pub device_name: String,
    /// Client name, "Swiftly Player".
    pub client: String,
    /// App version.
    pub client_version: String,
}

/// Filters of `GET /items`; every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemsQuery {
    /// Only this library.
    pub library_id: Option<Id>,
    /// Only children of this item.
    pub parent_id: Option<Id>,
    /// Item kind, snake_case (`"movie"`).
    pub kind: Option<String>,
    /// Free text.
    pub search: Option<String>,
    /// Include descendants.
    pub recursive: Option<bool>,
    /// Only favourites.
    pub favorite: Option<bool>,
    /// Opaque cursor of the last page.
    pub cursor: Option<String>,
    /// Page size.
    pub limit: Option<u32>,
}

impl ItemsQuery {
    fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut q = Vec::new();
        if let Some(v) = &self.library_id {
            q.push(("libraryId", v.to_string()));
        }
        if let Some(v) = &self.parent_id {
            q.push(("parentId", v.to_string()));
        }
        if let Some(v) = &self.kind {
            q.push(("kind", v.clone()));
        }
        if let Some(v) = &self.search {
            q.push(("search", v.clone()));
        }
        if let Some(v) = self.recursive {
            q.push(("recursive", v.to_string()));
        }
        if let Some(v) = self.favorite {
            q.push(("favorite", v.to_string()));
        }
        if let Some(v) = &self.cursor {
            q.push(("cursor", v.clone()));
        }
        if let Some(v) = self.limit {
            q.push(("limit", v.to_string()));
        }
        q
    }
}

/// The client for one Engine: one method per v1 endpoint. Use [`crate::uses_v1`] first to decide
/// whether a method goes here or stays on the Jellyfin path.
pub struct EngineClient<T: HttpTransport> {
    transport: T,
    base: Url,
    config: EngineConfig,
    token: Mutex<Option<String>>,
}

impl<T: HttpTransport> EngineClient<T> {
    /// A client without a token.
    ///
    /// # Errors
    /// [`EngineError::InvalidUrl`] if `base_url` is not an http(s) address.
    pub fn new(transport: T, base_url: &str, config: EngineConfig) -> Result<Self, EngineError> {
        let mut base = Url::parse(base_url).map_err(|_| EngineError::InvalidUrl)?;
        if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() {
            return Err(EngineError::InvalidUrl);
        }
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        Ok(Self {
            transport,
            base,
            config,
            token: Mutex::new(None),
        })
    }

    /// The server address (ends with a slash).
    pub(crate) fn base_url(&self) -> &Url {
        &self.base
    }

    /// The transport (tests read what a mock recorded).
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Sets or clears the bearer token (a stored sign-in).
    pub fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }

    /// The current bearer token.
    pub fn token(&self) -> Option<String> {
        self.token
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<Vec<u8>>,
        authed: bool,
    ) -> Result<HttpRequest, EngineError> {
        let mut url = self
            .base
            .join(&format!("swiftly/v1/{}", path.trim_start_matches('/')))
            .map_err(|_| EngineError::InvalidUrl)?;
        if !query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        }
        let mut req = HttpRequest::new(method, url);
        req.set_header("Accept", "application/json");
        if authed {
            let token = self.token().ok_or(EngineError::NotSignedIn)?;
            req.set_header("Authorization", &format!("Bearer {token}"));
        }
        if let Some(body) = body {
            req.set_header("Content-Type", "application/json");
            req.body = Some(body);
        }
        swiftly_jellyfin::OwnHeaders::apply(&mut req);
        Ok(req)
    }

    /// Sends and maps a non-2xx answer to the error; a 2xx answer comes back as is.
    async fn send_ok(&self, req: HttpRequest) -> Result<swiftly_net::HttpResponse, EngineError> {
        let method = req.method;
        let answer = self.transport.send(req).await;
        swiftly_net::note_start(&self.base, &answer);
        let response = answer?.of_server(method, &[401])?;
        if !response.is_success() {
            return Err(match serde_json::from_slice::<ErrorBody>(&response.body) {
                Ok(body) => EngineError::Api {
                    status: response.status,
                    code: ApiCode::from_code(&body.code),
                    body,
                },
                Err(_) => EngineError::Status {
                    status: response.status,
                    body: response.text_prefix(400),
                },
            });
        }
        Ok(response)
    }

    pub(crate) async fn call<D: DeserializeOwned>(
        &self,
        req: HttpRequest,
    ) -> Result<D, EngineError> {
        let response = self.send_ok(req).await?;
        serde_json::from_slice(&response.body).map_err(|e| EngineError::Decode(e.to_string()))
    }

    /// A call whose success answer has no body that matters (204 or an empty object).
    pub(crate) async fn call_unit(&self, req: HttpRequest) -> Result<(), EngineError> {
        self.send_ok(req).await.map(|_| ())
    }

    pub(crate) async fn get<D: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
        authed: bool,
    ) -> Result<D, EngineError> {
        self.call(self.request(Method::Get, path, query, None, authed)?)
            .await
    }

    fn json(body: &impl Serialize) -> Result<Vec<u8>, EngineError> {
        serde_json::to_vec(body).map_err(|e| EngineError::Decode(e.to_string()))
    }

    /// `GET /system`: product, `features[]`, status. Needs no sign-in. Detection with the short
    /// timeout stays in `swiftly-jellyfin`; this is the full typed answer.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn system(&self) -> Result<System, EngineError> {
        self.get("system", &[], false).await
    }

    /// `POST /auth/login`. Keeps the token for the calls that follow.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn login(
        &self,
        username: &str,
        password: Option<&str>,
    ) -> Result<LoginResponse, EngineError> {
        let body = LoginRequest {
            username: username.to_string(),
            password: password.map(RedactedString::new),
            device_id: Some(self.config.device_id.clone()),
            device_name: Some(self.config.device_name.clone()),
            client: Some(self.config.client.clone()),
            client_version: Some(self.config.client_version.clone()),
        };
        let req = self.request(
            Method::Post,
            "auth/login",
            &[],
            Some(Self::json(&body)?),
            false,
        )?;
        let out: LoginResponse = self.call(req).await?;
        self.set_token(Some(out.token.expose().to_string()));
        Ok(out)
    }

    /// `GET /me`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn me(&self) -> Result<Me, EngineError> {
        self.get("me", &[], true).await
    }

    /// `GET /libraries`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn libraries(&self) -> Result<LibraryList, EngineError> {
        self.get("libraries", &[], true).await
    }

    /// `GET /home`: continue watching, next up and the latest rows in one call.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn home(&self, limit: Option<u32>) -> Result<Home, EngineError> {
        let q: Vec<_> = limit
            .map(|l| ("limit", l.to_string()))
            .into_iter()
            .collect();
        self.get("home", &q, true).await
    }

    /// `GET /items`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn items(&self, query: &ItemsQuery) -> Result<ItemPage, EngineError> {
        let q: Vec<_> = query.pairs();
        self.get("items", &q, true).await
    }

    /// `GET /items/{id}`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn item(&self, id: &Id) -> Result<Item, EngineError> {
        self.get(&format!("items/{id}"), &[], true).await
    }

    /// `GET /items/latest`: the newest movies and episodes by file date, newest first. With
    /// `group` an episode run shows once, as its series.
    ///
    /// # Errors
    /// See [`EngineError`]; an Engine from before the call answers 404 as an API error.
    pub async fn latest(
        &self,
        library: Option<&Id>,
        limit: Option<u32>,
        group: bool,
    ) -> Result<LatestPage, EngineError> {
        let mut q: Vec<(&str, String)> = vec![("groupItems", group.to_string())];
        if let Some(l) = library {
            q.push(("libraryId", l.to_string()));
        }
        if let Some(l) = limit {
            q.push(("limit", l.to_string()));
        }
        self.get("items/latest", &q, true).await
    }

    /// One title as the detail page reads it, as the core model: `GET /items/{id}` with the cast
    /// (`GET /items/{id}/people`) and, for a season or an episode, its series (name, id and the
    /// pictures an episode borrows from it).
    ///
    /// # Errors
    /// See [`EngineError`]; [`EngineError::Decode`] if the kind is one this client does not know.
    pub async fn detail(&self, id: &Id) -> Result<swiftly_model::Item, EngineError> {
        let (item, cast) = futures_util::future::join(self.item(id), self.people(id)).await;
        let (item, cast) = (item?, cast?);
        if map::type_word(item.kind).is_none() {
            return Err(EngineError::Decode("unknown item kind".into()));
        }
        let mut out = map::item_with_people(&item, &cast);
        // An episode's parent is its season, whose parent is the series.
        let mut at = match (item.kind, &item.parent_id) {
            (ItemKind::Season | ItemKind::Episode, Some(p)) => Some(*p),
            _ => None,
        };
        if item.kind == ItemKind::Episode
            && let Some(season) = at.take()
        {
            at = self.item(&season).await?.parent_id;
        }
        if let Some(series) = at {
            map::with_series(&mut out, &self.item(&series).await?);
        }
        Ok(out)
    }

    /// `GET /user-data/{id}`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn user_data(&self, id: &Id) -> Result<UserData, EngineError> {
        self.get(&format!("user-data/{id}"), &[], true).await
    }

    /// `PATCH /user-data/{id}`: only the set fields change; answers the new state.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn patch_user_data(
        &self,
        id: &Id,
        patch: &UserDataPatch,
    ) -> Result<UserData, EngineError> {
        let req = self.request(
            Method::Patch,
            &format!("user-data/{id}"),
            &[],
            Some(Self::json(patch)?),
            true,
        )?;
        self.call(req).await
    }

    /// `POST /playback/plan`: how to play a file, with segments, trickplay and chapters.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn playback_plan(&self, request: &PlanRequest) -> Result<PlanResponse, EngineError> {
        let req = self.request(
            Method::Post,
            "playback/plan",
            &[],
            Some(Self::json(request)?),
            true,
        )?;
        self.call(req).await
    }

    /// `GET /sync`: changes since `since` (an opaque cursor; `None` = full sync).
    ///
    /// # Errors
    /// See [`EngineError`]; [`ApiCode::CursorExpired`] means start a full sync.
    pub async fn sync(
        &self,
        since: Option<&str>,
        limit: Option<u32>,
    ) -> Result<SyncPage, EngineError> {
        let mut q = Vec::new();
        if let Some(s) = since {
            q.push(("since", s.to_string()));
        }
        if let Some(l) = limit {
            q.push(("limit", l.to_string()));
        }
        self.get("sync", &q, true).await
    }

    /// `GET /items/{id}/people`: cast and crew of a title.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn people(&self, id: &Id) -> Result<PeoplePage, EngineError> {
        self.get(&format!("items/{id}/people"), &[], true).await
    }

    /// `GET /persons/{id}`: one person with the visible titles they are credited on.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn person(&self, id: &Id) -> Result<PersonDetail, EngineError> {
        self.get(&format!("persons/{id}"), &[], true).await
    }

    /// `GET /items/{id}/extras`: trailers, featurettes and other extras, trailers first.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn extras(&self, id: &Id) -> Result<ExtraList, EngineError> {
        self.get(&format!("items/{id}/extras"), &[], true).await
    }

    /// `GET /search?q&kinds&limit`: hits grouped by kind. `kinds` (snake_case words) narrows the
    /// groups; empty = all.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn search(
        &self,
        q: &str,
        kinds: &[String],
        limit: Option<u32>,
    ) -> Result<SearchResults, EngineError> {
        let mut query = vec![("q", q.to_string())];
        if !kinds.is_empty() {
            query.push(("kinds", kinds.join(",")));
        }
        if let Some(l) = limit {
            query.push(("limit", l.to_string()));
        }
        self.get("search", &query, true).await
    }

    /// `POST /playback/capabilities`: sends the device profile once; later plans carry only the id.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn playback_capabilities(
        &self,
        capabilities: &Capabilities,
    ) -> Result<CapabilitiesId, EngineError> {
        let req = self.request(
            Method::Post,
            "playback/capabilities",
            &[],
            Some(Self::json(capabilities)?),
            true,
        )?;
        self.call(req).await
    }

    /// `POST /playback/prepare`: warms a file up while the detail page is open; answers the play
    /// session the plan can reuse.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn playback_prepare(
        &self,
        request: &PrepareRequest,
    ) -> Result<PrepareResponse, EngineError> {
        let req = self.request(
            Method::Post,
            "playback/prepare",
            &[],
            Some(Self::json(request)?),
            true,
        )?;
        self.call(req).await
    }

    /// `POST /playback/{playSessionId}/progress`: position report, about every 10 seconds.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn playback_progress(
        &self,
        play_session_id: &str,
        progress: &ProgressRequest,
    ) -> Result<(), EngineError> {
        let req = self.request(
            Method::Post,
            &format!("playback/{}/progress", encode_segment(play_session_id)),
            &[],
            Some(Self::json(progress)?),
            true,
        )?;
        self.call_unit(req).await
    }

    /// `POST /playback/{playSessionId}/stop`: the final position; ends the session.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn playback_stop(
        &self,
        play_session_id: &str,
        stop: &StopRequest,
    ) -> Result<(), EngineError> {
        let req = self.request(
            Method::Post,
            &format!("playback/{}/stop", encode_segment(play_session_id)),
            &[],
            Some(Self::json(stop)?),
            true,
        )?;
        self.call_unit(req).await
    }

    /// `GET /playback/bandwidth`: the Engine answers with test bytes; this returns how many came.
    /// The caller times the call to get a speed.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn bandwidth_download(&self) -> Result<usize, EngineError> {
        let req = self.request(Method::Get, "playback/bandwidth", &[], None, true)?;
        Ok(self.send_ok(req).await?.body.len())
    }

    /// `GET /playback/bandwidth/last`: the speed of this account's last test, if a young one exists.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn bandwidth_last(&self) -> Result<BandwidthLast, EngineError> {
        self.get("playback/bandwidth/last", &[], true).await
    }

    /// `POST /auth/quick-connect`: this (new) device asks for a code. Needs no sign-in. `code` and
    /// `qr` go on screen; `secret` stays here and goes to [`Self::quick_connect_poll`].
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn quick_connect_start(&self) -> Result<QuickConnectStart, EngineError> {
        let body = QuickConnectRequest {
            device_id: Some(self.config.device_id.clone()),
            device_name: Some(self.config.device_name.clone()),
            client: Some(self.config.client.clone()),
            client_version: Some(self.config.client_version.clone()),
        };
        let req = self.request(
            Method::Post,
            "auth/quick-connect",
            &[],
            Some(Self::json(&body)?),
            false,
        )?;
        self.call(req).await
    }

    /// `POST /auth/quick-connect/poll`: the long poll. `Some` once approved (the token is kept, like
    /// [`Self::login`]); `None` when the wait ended without an answer (ask again). An unknown or
    /// dead code is an [`ApiCode::NotFound`] error.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn quick_connect_poll(
        &self,
        secret: &str,
    ) -> Result<Option<LoginResponse>, EngineError> {
        let body = QuickConnectPoll {
            secret: RedactedString::new(secret),
        };
        let mut req = self.request(
            Method::Post,
            "auth/quick-connect/poll",
            &[],
            Some(Self::json(&body)?),
            false,
        )?;
        // The Engine holds the poll for up to 25 s; the transport's 15 s default would cut it.
        req.timeout = Some(QUICK_CONNECT_POLL_TIMEOUT);
        let response = self.send_ok(req).await?;
        if response.status == 204 || response.body.is_empty() {
            return Ok(None);
        }
        let out: LoginResponse = serde_json::from_slice(&response.body)
            .map_err(|e| EngineError::Decode(e.to_string()))?;
        self.set_token(Some(out.token.expose().to_string()));
        Ok(Some(out))
    }

    /// `GET /auth/quick-connect/{code}`: what the approving device shows before it decides.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn quick_connect_info(&self, code: &str) -> Result<QuickConnectInfo, EngineError> {
        self.get(
            &format!("auth/quick-connect/{}", encode_segment(code)),
            &[],
            true,
        )
        .await
    }

    /// `POST /auth/quick-connect/{code}/approve`: the signed-in device lets the new device in. No
    /// body either way; 204 is success. A dead, unknown, already approved or malformed code is an
    /// [`ApiCode::NotFound`] error; no sign-in is [`EngineError::NotSignedIn`].
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn quick_connect_approve(&self, code: &str) -> Result<(), EngineError> {
        self.quick_connect_decide(code, "approve").await
    }

    /// `POST /auth/quick-connect/{code}/deny`: the signed-in device refuses the code. Same answers
    /// as [`Self::quick_connect_approve`].
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn quick_connect_deny(&self, code: &str) -> Result<(), EngineError> {
        self.quick_connect_decide(code, "deny").await
    }

    async fn quick_connect_decide(&self, code: &str, verb: &str) -> Result<(), EngineError> {
        let req = self.request(
            Method::Post,
            &format!("auth/quick-connect/{}/{verb}", encode_segment(code)),
            &[],
            None,
            true,
        )?;
        self.call_unit(req).await
    }
}

/// Percent-encodes one path segment (a code or a session id from the server).
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
