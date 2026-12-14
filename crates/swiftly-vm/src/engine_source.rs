//! A Swiftly Engine account: the Jellyfin client stays as the fallback, and the v1 client answers
//! the calls the Engine lists (`uses_v1`). The page gets the same core models either way
//! (`swiftly_engine_client::map`), so no screen changes.
//!
//! One decision per call: ask `uses_v1(system, method)`; if v1 cannot answer (the Engine does not
//! list the call, the query has a filter v1 lacks, v1 failed with an API error, the list is longer
//! than one page) the Jellyfin client answers. Only a transport failure is returned as it is: the
//! Jellyfin path would not get through either.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use swiftly_engine_client::{
    EngineClient, EngineConfig, EngineError, EngineMethod, map, uses_v1, v1,
};
use swiftly_jellyfin::{EngineSystem, ItemsQuery};
use swiftly_library::ListRules;
use swiftly_library::home::{HomePageSource, NextUpOptions};
use swiftly_model::{Item, ItemsResponse};
use swiftly_net::{ErrorKind, HttpTransport};

use crate::account::AccountRef;
use crate::home::Client;
use crate::host::{Host, Shared};

/// How long one `GET /home` answer serves the rows of one load (resume, next up, latest).
const HOME_MEMO: Duration = Duration::from_secs(3);

/// The Engine's id of the client in the device list.
const CLIENT_NAME: &str = "Swiftly Player";

/// The sources of one Engine account.
pub(crate) struct EngineSource<T: HttpTransport + 'static> {
    jelly: Arc<Client<T>>,
    engine: EngineClient<Shared<T>>,
    system: Mutex<Option<Arc<EngineSystem>>>,
    libraries: Mutex<Option<Vec<String>>>,
    home: Mutex<Option<(Instant, Arc<v1::Home>)>>,
}

/// The v1 client of `account`, signed in with the account's token (the Engine accepts the token of
/// the Jellyfin-compatible sign-in as its bearer token).
pub(crate) fn engine_client<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<EngineClient<Shared<T>>, ErrorKind> {
    let engine = EngineClient::new(
        Shared(Arc::clone(transport)),
        &account.base_url,
        EngineConfig {
            device_id: account.device_id.clone(),
            device_name: host.device_name.clone(),
            client: CLIENT_NAME.into(),
            client_version: host.client_version.clone(),
        },
    )
    .map_err(|_| ErrorKind::InvalidServerUrl)?;
    engine.set_token(Some(account.token.clone()));
    Ok(engine)
}

/// The v1 client for Live TV if `account` is a Swiftly Engine account, else `None`.
///
/// # Errors
/// [`ErrorKind::InvalidServerUrl`] if the address cannot be used.
pub fn engine_live_client_for<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<Option<Arc<EngineClient<Shared<T>>>>, ErrorKind> {
    if account.server_kind != swiftly_jellyfin::ServerKind::Swiftly {
        return Ok(None);
    }
    engine_client(transport, host, account).map(|c| Some(Arc::new(c)))
}

/// What a v1 call came to: its answer, "use the Jellyfin path", or a failure to pass on.
enum Way<R> {
    V1(R),
    Fallback,
    Failed(ErrorKind),
}

fn way<R>(answer: Result<R, EngineError>) -> Way<R> {
    match answer {
        Ok(r) => Way::V1(r),
        Err(EngineError::Transport(kind)) => Way::Failed(kind),
        Err(_) => Way::Fallback,
    }
}

impl<T: HttpTransport + 'static> EngineSource<T> {
    /// The v1 client of `account`, next to its Jellyfin client.
    ///
    /// # Errors
    /// [`ErrorKind::InvalidServerUrl`] if the address cannot be used.
    pub(crate) fn new(
        transport: &Arc<T>,
        host: &Host,
        account: &AccountRef,
        jelly: Arc<Client<T>>,
    ) -> Result<Self, ErrorKind> {
        let engine = engine_client(transport, host, account)?;
        Ok(Self {
            jelly,
            engine,
            system: Mutex::new(None),
            libraries: Mutex::new(None),
            home: Mutex::new(None),
        })
    }

    /// Whether `method` goes to v1: the Engine says what it offers once, then the table decides.
    /// A failed question is not remembered; this call stays on the Jellyfin path.
    async fn use_v1(&self, method: EngineMethod) -> bool {
        let known = self
            .system
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let system = match known {
            Some(s) => s,
            None => match self.jelly.engine_system().await {
                Ok(s) => {
                    let s = Arc::new(s);
                    *self.system.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some(Arc::clone(&s));
                    s
                }
                Err(_) => return false,
            },
        };
        uses_v1(&system, method)
    }

    async fn home_v1(&self) -> Way<Arc<v1::Home>> {
        if !self.use_v1(EngineMethod::Home).await {
            return Way::Fallback;
        }
        let memo = self
            .home
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((at, home)) = memo
            && at.elapsed() < HOME_MEMO
        {
            return Way::V1(home);
        }
        match way(self.engine.home(None).await) {
            Way::V1(h) => {
                let h = Arc::new(h);
                *self.home.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((Instant::now(), Arc::clone(&h)));
                Way::V1(h)
            }
            Way::Fallback => Way::Fallback,
            Way::Failed(k) => Way::Failed(k),
        }
    }

    /// The library ids, to tell a library from a folder in a list query.
    async fn library_ids(&self) -> Option<Vec<String>> {
        let known = self
            .libraries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if known.is_some() {
            return known;
        }
        self.libraries_v1().await?;
        self.libraries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn libraries_v1(&self) -> Option<Vec<Item>> {
        if !self.use_v1(EngineMethod::Libraries).await {
            return None;
        }
        let list = self.engine.libraries().await.ok()?;
        *self
            .libraries
            .lock()
            .unwrap_or_else(PoisonError::into_inner) =
            Some(list.libraries.iter().map(|l| l.id.to_string()).collect());
        Some(map::libraries(&list))
    }

    /// `GET Items` of the library list: v1 for a plain list that fits one page, else Jellyfin.
    pub(crate) async fn items(&self, q: &ItemsQuery) -> Result<ItemsResponse, ErrorKind> {
        if self.use_v1(EngineMethod::Items).await
            && let Some(ids) = self.library_ids().await
            && let Some(v1q) = map::items_query(q, |p| ids.iter().any(|i| i == p))
        {
            match way(self.engine.items(&v1q).await) {
                Way::V1(page) if page.next_cursor.is_none() => return Ok(map::page(&page)),
                Way::Failed(kind) => return Err(kind),
                // A longer list is paged by offset on the Jellyfin path so every page has one order.
                Way::V1(_) | Way::Fallback => {}
            }
        }
        self.jelly.items(q).await
    }

    /// The search of the library page: v1, or Jellyfin when the search is narrowed to libraries.
    pub(crate) async fn search(&self, term: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        if self.use_v1(EngineMethod::Search).await {
            let limit = u32::try_from(limit).ok().filter(|l| *l > 0);
            match way(self.engine.search(term, &[], limit).await) {
                Way::V1(found) => return Ok(map::search(&found)),
                Way::Failed(kind) => return Err(kind),
                Way::Fallback => {}
            }
        }
        self.jelly.search(term, limit).await
    }

    /// One title as the detail page reads it: v1 with its cast, genres, studios and tracks. A
    /// title v1 cannot answer (an id that is no Engine id, a kind it lacks, an API error) comes
    /// from the Jellyfin path.
    pub(crate) async fn item(&self, id: &str) -> Result<Item, ErrorKind> {
        if self.use_v1(EngineMethod::Item).await
            && let Ok(v1id) = id.parse::<v1::Id>()
        {
            match way(self.engine.detail(&v1id).await) {
                Way::V1(item) => return Ok(item),
                Way::Failed(kind) => return Err(kind),
                Way::Fallback => {}
            }
        }
        self.jelly.item(id).await
    }
}

fn capped(mut items: Vec<Item>, limit: i64) -> Vec<Item> {
    items.truncate(usize::try_from(limit).unwrap_or(0));
    items
}

impl<T: HttpTransport + 'static> HomePageSource for EngineSource<T> {
    async fn resume_items(&self, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        match self.home_v1().await {
            Way::V1(h) => Ok(capped(map::items(&h.continue_watching), limit)),
            Way::Failed(kind) => Err(kind),
            Way::Fallback => HomePageSource::resume_items(&*self.jelly, limit).await,
        }
    }

    async fn next_up_with(
        &self,
        limit: i64,
        options: &NextUpOptions,
    ) -> Result<Vec<Item>, ErrorKind> {
        // v1 has neither the rewatching nor the max-days choice: asked the old way only.
        if *options == NextUpOptions::default() {
            match self.home_v1().await {
                Way::V1(h) => return Ok(capped(map::items(&h.next_up), limit)),
                Way::Failed(kind) => return Err(kind),
                Way::Fallback => {}
            }
        }
        HomePageSource::next_up_with(&*self.jelly, limit, options).await
    }

    async fn last_added(
        &self,
        library: Option<&str>,
        fetch: i64,
        show_item: i64,
    ) -> Option<Vec<Item>> {
        // v1 answers like the Jellyfin route's latest list, an episode run shown once as its series;
        // one entry per title and `show_item` of them, as the Jellyfin path cuts its list.
        if self.use_v1(EngineMethod::Latest).await {
            let lib = match library {
                None => Some(None),
                Some(l) => l.parse::<v1::Id>().ok().map(Some),
            };
            if let Some(lib) = lib {
                let limit = u32::try_from(fetch.clamp(1, 1000)).ok();
                if let Way::V1(page) = way(self.engine.latest(lib.as_ref(), limit, true).await) {
                    let shown = usize::try_from(show_item).unwrap_or(0);
                    return Some(ListRules::je_title_in_times(&map::latest(&page), shown));
                }
            }
        }
        HomePageSource::last_added(&*self.jelly, library, fetch, show_item).await
    }

    async fn libraries(&self) -> Option<Vec<Item>> {
        match self.libraries_v1().await {
            Some(list) => Some(list),
            None => HomePageSource::libraries(&*self.jelly).await,
        }
    }

    // No v1 call for these (genre rows, new-arrival rows, per-library rows): Jellyfin.
    async fn title(&self, genre: &str, limit: i64) -> Option<Vec<Item>> {
        HomePageSource::title(&*self.jelly, genre, limit).await
    }
    async fn new_arrivals(&self, genre: &str, fetch: i64, show_item: i64) -> Option<Vec<Item>> {
        HomePageSource::new_arrivals(&*self.jelly, genre, fetch, show_item).await
    }
    async fn new_series(&self, library: Option<&str>, show_item: i64) -> Option<Vec<Item>> {
        HomePageSource::new_series(&*self.jelly, library, show_item).await
    }
    async fn latest_title(
        &self,
        library: &str,
        collection: bool,
        show_item: i64,
    ) -> Option<Vec<Item>> {
        HomePageSource::latest_title(&*self.jelly, library, collection, show_item).await
    }
    async fn resume_items_in(&self, library: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        HomePageSource::resume_items_in(&*self.jelly, library, limit).await
    }
    async fn next_up_in(
        &self,
        library: &str,
        limit: i64,
        options: &NextUpOptions,
    ) -> Result<Vec<Item>, ErrorKind> {
        HomePageSource::next_up_in(&*self.jelly, library, limit, options).await
    }
    async fn title_in(&self, genre: &str, library: &str, limit: i64) -> Option<Vec<Item>> {
        HomePageSource::title_in(&*self.jelly, genre, library, limit).await
    }
    async fn new_arrivals_in(
        &self,
        genre: &str,
        library: &str,
        fetch: i64,
        show_item: i64,
    ) -> Option<Vec<Item>> {
        HomePageSource::new_arrivals_in(&*self.jelly, genre, library, fetch, show_item).await
    }
    fn merges_libraries(&self) -> bool {
        HomePageSource::merges_libraries(&*self.jelly)
    }
    fn log(&self, line: &str) {
        HomePageSource::log(&*self.jelly, line);
    }
}
