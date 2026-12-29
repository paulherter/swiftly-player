//! Whether library files may be deleted over a Seerr connection ("Vom Server löschen"): the one rule for the entry, for every
//! step of a delete and for every platform.
//!
//! - The account's media server is no Swiftly Engine as far as anybody knows, and the connection goes to none: yes, as ever.
//!   Nothing waits. A server stored as Jellyfin that has not said yet what it is gets asked behind the entry, and only a
//!   clear answer changes anything.
//! - It is an Engine, or the connection goes to a known one: the address of the connection says what it is (`GET swiftly/v1/system`). A Seerr of
//!   its own: yes. An Engine: only while it lists [`DELETE_FEATURE`], whoever answers the requests behind it. No clear answer:
//!   no, until the next question.
//! - The session was given up for an Engine meanwhile ([`MovedSessions`]): no, whatever the old address said.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_jellyfin::{EngineSystem, OwnHeaders, ServerKind};
use swiftly_net::{HttpRequest, HttpTransport, Method, Url};

use crate::client::{CookieJar, SeerrClient};
use crate::https_move::MovedSessions;

/// The entry of an Engine's `features` that says it deletes library files.
pub const DELETE_FEATURE: &str = "wish-delete-files";

/// What a connection knows about the rule.
#[derive(Default)]
pub(crate) struct DeleteWay {
    /// The servers and moves this run of the app knows.
    known: Arc<MovedSessions>,
    /// The media server of the account: address and stored kind.
    media: Mutex<Option<(String, ServerKind)>>,
    /// What the address of the connection said last; `None` without a clear answer.
    said: Mutex<Option<bool>>,
    /// One question at a time.
    asking: futures_util::lock::Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: HttpTransport, J: CookieJar> SeerrClient<T, J> {
    /// The same client knowing which servers are Engines and which sessions moved.
    #[must_use]
    pub fn with_sessions(mut self, known: Arc<MovedSessions>) -> Self {
        self.deletes.known = known;
        self
    }

    /// The media server of the account this connection belongs to, as the account is stored. A server stored as Jellyfin may
    /// still turn out to be an Engine.
    pub fn set_media_server(&self, address: &str, kind: ServerKind) {
        if kind == ServerKind::Swiftly {
            self.deletes.known.note_server(address, true);
        }
        *lock(&self.deletes.media) = Some((address.to_owned(), kind));
    }

    /// The address of a media server stored as Jellyfin that has not said yet what it is.
    fn unsettled_media(&self) -> Option<String> {
        match lock(&self.deletes.media).as_ref()? {
            (address, ServerKind::Jellyfin) if self.deletes.known.is_engine(address).is_none() => {
                Some(address.clone())
            }
            _ => None,
        }
    }

    /// No Engine is known anywhere near this connection: the delete is there without an answer.
    pub fn far_from_engines(&self) -> bool {
        let known = &self.deletes.known;
        let media = match lock(&self.deletes.media).as_ref() {
            None | Some((_, ServerKind::Swiftly)) => false,
            Some((_, ServerKind::Plex | ServerKind::Emby)) => true,
            Some((address, ServerKind::Jellyfin)) => known.is_engine(address) != Some(true),
        };
        media && known.is_engine(&self.access.address) != Some(true)
    }

    /// The rule as far as it is known now; [`ask_deletes_files`](Self::ask_deletes_files) asks.
    pub fn deletes_files(&self) -> bool {
        !self.deletes.known.left_for_engine(&self.access)
            && (self.far_from_engines() || *lock(&self.deletes.said) == Some(true))
    }

    /// The rule, asked anew where an answer is needed at all.
    pub async fn ask_deletes_files(&self) -> bool {
        let _one = self.deletes.asking.lock().await;
        let media = self.unsettled_media();
        if self.deletes.known.left_for_engine(&self.access)
            || (self.far_from_engines() && media.is_none())
        {
            return self.deletes_files();
        }
        let (_, own) =
            futures_util::future::join(self.settle_media(media), self.system_here()).await;
        let known = &self.deletes.known;
        *lock(&self.deletes.said) = own.and_then(|system| {
            if system.is_engine() {
                known.note_server(&self.access.address, true);
                Some(system.has(DELETE_FEATURE))
            } else if known.is_engine(&self.access.address) == Some(true) {
                // An Engine that says it is none is starting, or something in front of it answers.
                None
            } else {
                Some(true)
            }
        });
        self.deletes_files()
    }

    /// Asks the media server what it is while nobody knows.
    async fn settle_media(&self, media: Option<String>) {
        let Some(address) = media else { return };
        let Some(url) = system_url(&address) else {
            return;
        };
        let mut request = HttpRequest::new(Method::Get, url.clone());
        for header in OwnHeaders::of(&url) {
            request.set_own_header(&header.name, &header.value);
        }
        // A page where Jellyfin and an Engine have data is a gateway's.
        if let Some(system) = self.system(request, false).await {
            self.deletes.known.note_server(&address, system.is_engine());
        }
    }

    /// What answers at the address of this connection. Asked without the session, which the question does not need: so it is
    /// never led to where the session moved ([`MovedSessions::follow`]), and the answer is this address's own.
    async fn system_here(&self) -> Option<EngineSystem> {
        let mut request = self.petition("", Method::Get, &[], None).ok()?;
        request.url = system_url(&self.access.address)?;
        request
            .headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("cookie"));
        // Seerr shows a page of its own for a path it does not know.
        self.system(request, true).await
    }

    /// `None`: no clear answer. A server that does not know the question is none ([`EngineSystem::is_engine`] is false);
    /// `page` says whether any other content than data tells that as well.
    async fn system(&self, mut request: HttpRequest, page: bool) -> Option<EngineSystem> {
        request.timeout = Some(swiftly_jellyfin::ENGINE_PROBE_DEADLINE);
        let answer = self.timed(request).await.ok()?;
        match answer.status {
            _ if answer.elsewhere => None,
            200 => serde_json::from_slice(&answer.body)
                .ok()
                .or_else(|| page.then(EngineSystem::default)),
            404 => Some(EngineSystem::default()),
            _ => None,
        }
    }
}

fn system_url(address: &str) -> Option<Url> {
    let base = address.trim().trim_end_matches('/');
    Url::parse(&format!("{base}/swiftly/v1/system")).ok()
}
