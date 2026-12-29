//! **"Merken" on a Plex account: the account's own Plex Watchlist** (plex.tv discover provider).
//!
//! The endpoints are the ones python-plexapi's `MyPlexAccount` uses (pkkid/python-plexapi at
//! aa5bf6742eb8, `plexapi/myplex.py`): hosts `DISCOVER` / `METADATA` (:128-129); add and remove
//! are `PUT {DISCOVER}/actions/addToWatchlist|removeFromWatchlist?ratingKey=<last part of the
//! guid>` (:996, :1017); the state of one title is `GET {METADATA}/library/metadata/<key>/userState`
//! with `watchlistedAt` (:1020-1028, :2618); the list is `GET {DISCOVER}/library/sections/
//! watchlist/all` (:966). All of them carry the plex.tv token of the account (`X-Plex-Token`,
//! :244-246), not the server's token. A rating is never touched.

use futures_util::future::join_all;
use swiftly_model::Item;
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method};
use url::Url;

use crate::client::{PlexClient, PlexPage};
use crate::identity::PlexError;
use crate::media_server::Parent;
use crate::wire::{PlexListing, PlexMetadata, PlexSection};

/// How long the heart lookup on the detail page may take before the page opens without it.
const HEART_TIMEOUT_SECS: u64 = 2;
/// With a timer at hand the lookup is dropped after this, whatever the transport does.
const HEART_DEADLINE: std::time::Duration = std::time::Duration::from_millis(1500);
/// The most entries of the watchlist that are looked up on the server.
const WATCHLIST_CAP: i64 = 300;
const PAGE: i64 = 100;
/// Lookups on the server at the same time.
const AT_ONCE: usize = 4;
/// Titles in one lookup on the server.
const BATCH: usize = 50;

/// One lookup on the server: library, query.
type Ask = (String, Vec<(String, String)>);

/// The two plex.tv hosts of the discover provider (changeable for tests).
#[derive(Debug, Clone)]
pub(crate) struct Providers {
    pub discover: String,
    pub metadata: String,
}

impl Default for Providers {
    /// The real hosts; in a debug build `SWIFTLY_PLEX_FIXTURE` points both at the fixture server
    /// ([`crate::fixture::fixture_base`], never in a release build).
    fn default() -> Self {
        Self::from_fixture(crate::fixture::fixture_base())
    }
}

impl Providers {
    fn from_fixture(base: Option<String>) -> Self {
        match base {
            Some(b) => Self {
                discover: b.clone(),
                metadata: b,
            },
            None => Self {
                discover: "https://discover.provider.plex.tv".into(),
                metadata: "https://metadata.provider.plex.tv".into(),
            },
        }
    }
}

impl<T: HttpTransport + 'static> PlexClient<T> {
    /// Other plex.tv hosts, for tests.
    #[must_use]
    pub fn with_provider_hosts(mut self, discover: &str, metadata: &str) -> Self {
        self.providers = Providers {
            discover: discover.trim_end_matches('/').into(),
            metadata: metadata.trim_end_matches('/').into(),
        };
        self
    }

    /// The plex.tv token of the profile; a client built from an address alone only has the one.
    fn watchlist_token(&self) -> String {
        self.account_token().unwrap_or_else(|| self.access_token())
    }

    fn tv_request(
        &self,
        method: Method,
        base: &str,
        path: &str,
        query: &[(&str, String)],
        container: Option<(i64, i64)>,
        timeout_secs: u64,
    ) -> Result<HttpRequest, PlexError> {
        let mut url =
            Url::parse(&format!("{base}{path}")).map_err(|_| ErrorKind::InvalidServerUrl)?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        let mut req = HttpRequest::new(method, url);
        req.timeout = Some(std::time::Duration::from_secs(timeout_secs));
        let token = self.watchlist_token();
        for (name, value) in self
            .identity
            .headers((!token.is_empty()).then_some(token.as_str()), None)
        {
            req.set_header(&name, &value);
        }
        if let Some((start, size)) = container {
            req.set_header("X-Plex-Container-Start", &start.to_string());
            req.set_header("X-Plex-Container-Size", &size.to_string());
        }
        Ok(req)
    }

    async fn tv_send(&self, req: HttpRequest) -> Result<Vec<u8>, PlexError> {
        let method = req.method;
        let response = self
            .transport()
            .send(req)
            .await?
            .of_server(method, &[401])?;
        if !response.is_success() {
            return Err(ErrorKind::Http {
                status: response.status,
                body: response.text_prefix(300),
            }
            .into());
        }
        Ok(response.body)
    }

    /// The key the Watchlist knows a title by: the last part of its `plex://` guid.
    pub(crate) fn watchlistable(guid: &str) -> bool {
        Self::watchlist_key(guid).is_some()
    }

    fn watchlist_key(guid: &str) -> Option<&str> {
        let rest = guid.strip_prefix("plex://")?;
        let (kind, key) = rest.split_once('/')?;
        (matches!(kind, "movie" | "show") && !key.is_empty() && !key.contains('/')).then_some(key)
    }

    /// The guid of a title on this server (`GET /library/metadata/{key}`).
    async fn plex_guid_of(&self, rating_key: &str) -> Result<String, PlexError> {
        let answer = self
            .listing(&format!("/library/metadata/{rating_key}"), &[], None, None)
            .await?;
        answer
            .metadata
            .into_iter()
            .next()
            .and_then(|m| m.plex_guid)
            .filter(|g| Self::watchlist_key(g).is_some())
            .ok_or_else(|| ErrorKind::Decoding("plex guid".into()).into())
    }

    /// Merken: put the title on the account's Plex Watchlist, or take it off
    /// (myplex.py:978-1017).
    pub async fn set_favorite(&self, rating_key: &str, favorite: bool) -> Result<(), PlexError> {
        let guid = self.plex_guid_of(rating_key).await?;
        let key = Self::watchlist_key(&guid).unwrap_or_default().to_string();
        let action = if favorite {
            "addToWatchlist"
        } else {
            "removeFromWatchlist"
        };
        let req = self.tv_request(
            Method::Put,
            &self.providers.discover,
            &format!("/actions/{action}"),
            &[("ratingKey", key)],
            None,
            20,
        )?;
        self.tv_send(req).await?;
        self.forget_resolved();
        Ok(())
    }

    /// Whether the title is on the account's watchlist (`userState.watchlistedAt`).
    async fn on_watchlist(&self, guid: &str) -> Result<bool, PlexError> {
        let key = Self::watchlist_key(guid).ok_or(ErrorKind::Decoding("plex guid".into()))?;
        let req = self.tv_request(
            Method::Get,
            &self.providers.metadata,
            &format!("/library/metadata/{key}/userState"),
            &[],
            None,
            HEART_TIMEOUT_SECS,
        )?;
        let body = self.tv_send(req).await?;
        let root: serde_json::Value =
            serde_json::from_slice(&body).map_err(|e| ErrorKind::Decoding(e.to_string()))?;
        let state = root.pointer("/MediaContainer/UserState/0");
        Ok(state
            .and_then(|s| s.get("watchlistedAt"))
            .is_some_and(|v| !v.is_null() && v.as_i64() != Some(0) && v.as_str() != Some("")))
    }

    /// Whether the title is on the watchlist; plex.tv not answering (or not within the deadline)
    /// counts as no.
    pub(crate) async fn heart_of(&self, guid: &str) -> bool {
        use futures_util::future::{Either, FutureExt, select};
        let lookup = Box::pin(self.on_watchlist(guid).map(|r| r.unwrap_or(false)));
        let timer = self.sleep.clone();
        match timer {
            Some(sleep) => match select(lookup, sleep(HEART_DEADLINE)).await {
                Either::Left((on, _)) => on,
                Either::Right(_) => false,
            },
            None => lookup.await,
        }
    }

    /// Sets the heart of one title from the watchlist (`early`: already asked in parallel). The
    /// page must open whatever plex.tv does.
    pub(crate) async fn mark_watchlisted(
        &self,
        item: &mut Item,
        metadata: &PlexMetadata,
        early: Option<bool>,
    ) {
        let on = match (early, metadata.plex_guid.as_deref()) {
            (Some(on), _) => on,
            (None, Some(guid)) if Self::watchlistable(guid) => self.heart_of(guid).await,
            _ => false,
        };
        item.user_data
            .get_or_insert_with(Default::default)
            .is_favorite = Some(on);
    }

    /// The account's watchlist, newest first, as guids (myplex.py:924-967).
    async fn watchlist_guids(&self) -> Result<Vec<String>, PlexError> {
        let mut guids: Vec<String> = Vec::new();
        let mut start = 0;
        loop {
            let req = self.tv_request(
                Method::Get,
                &self.providers.discover,
                "/library/sections/watchlist/all",
                &[
                    ("includeCollections", "1".into()),
                    ("includeExternalMedia", "1".into()),
                    ("sort", "watchlistedAt:desc".into()),
                ],
                Some((start, PAGE)),
                20,
            )?;
            let body = self.tv_send(req).await?;
            let page = PlexListing::from_body(&body)?;
            let got = page.metadata.len() as i64;
            guids.extend(page.metadata.into_iter().filter_map(|m| m.plex_guid));
            let total = page.total_size.unwrap_or(page.size);
            start += got;
            if got == 0 || start >= total || start >= WATCHLIST_CAP {
                break;
            }
        }
        Ok(guids)
    }
}

impl<T: HttpTransport + 'static> PlexClient<T> {
    /// The watchlist titles this server has in these libraries, in watchlist order, mapped back
    /// by guid (python-plexapi library.py:678-679 looks a title up with `search(guid=...)`).
    /// `filters` (`inProgress`, `unwatched`, `actor`, `type`, ...) go into every lookup, so the
    /// server decides whether the one title passes them; `genres` are turned into the library's
    /// genre keys like on the normal path. Titles the server does not have are left out.
    pub(crate) async fn watchlist_metadata(
        &self,
        sections: &[PlexSection],
        types: &[String],
        filters: &[(String, String)],
        genres: &[String],
    ) -> Result<Vec<PlexMetadata>, PlexError> {
        let guids = self.watchlist_guids().await?;
        // Watchlist order, whatever section answered first.
        let order: std::collections::HashMap<&str, usize> = guids
            .iter()
            .enumerate()
            .map(|(i, g)| (g.as_str(), i))
            .collect();
        let mut found: Vec<(usize, PlexMetadata)> = Vec::new();
        for section in sections {
            let Some(base) = self.section_query(section, types, filters, genres).await? else {
                continue;
            };
            let kind = match section.type_.as_str() {
                "movie" => "plex://movie/",
                "show" => "plex://show/",
                _ => continue,
            };
            // The cache says which titles this section has: guid -> ratingKey, or "not here".
            let mut known: Vec<(String, String)> = Vec::new();
            let mut unknown: Vec<String> = Vec::new();
            for guid in guids.iter().filter(|g| g.starts_with(kind)) {
                match self.resolved_key(&section.key, guid) {
                    Some(Some(key)) => known.push((guid.clone(), key)),
                    Some(None) => {}
                    None => unknown.push(guid.clone()),
                }
            }
            // Unknown titles: `guid=a,b,c` in batches (python-plexapi comma-joins filter values,
            // library.py:1102; `getGuid` library.py:643 asks for one). Known ones: `id=k1,k2`
            // (the "Rating Key" filter, library.py:2808) with the filters of the page.
            let mut asks: Vec<Ask> = Vec::new();
            for batch in unknown.chunks(BATCH) {
                let mut q = base.clone();
                q.push(("guid".into(), batch.join(",")));
                asks.push((section.key.clone(), q));
            }
            for batch in known.chunks(BATCH) {
                let mut q = base.clone();
                let keys: Vec<&str> = batch.iter().map(|(_, k)| k.as_str()).collect();
                q.push(("id".into(), keys.join(",")));
                asks.push((section.key.clone(), q));
            }
            // Only an unfiltered answer proves that a title is missing from this server.
            let unfiltered = base.is_empty();
            let mut answered: Vec<PlexMetadata> = Vec::new();
            for chunk in asks.chunks(AT_ONCE) {
                let answers = join_all(chunk.iter().map(|(section, q)| async move {
                    let refs: Vec<(&str, &str)> =
                        q.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                    self.listing(
                        &format!("/library/sections/{section}/all"),
                        &refs,
                        Some(0),
                        Some(BATCH as i64),
                    )
                    .await
                }))
                .await;
                for answer in answers {
                    let answer = answer?;
                    self.remember_guids(&answer.metadata);
                    answered.extend(answer.metadata);
                }
            }
            for m in &answered {
                if let Some(g) = m.plex_guid.as_deref() {
                    self.remember_resolved(&section.key, g, Some(m.rating_key.clone()));
                }
            }
            if unfiltered {
                for guid in &unknown {
                    if !answered
                        .iter()
                        .any(|m| m.plex_guid.as_deref() == Some(guid))
                    {
                        self.remember_resolved(&section.key, guid, None);
                    }
                }
            }
            for m in answered {
                if found.iter().any(|(_, f)| f.rating_key == m.rating_key) {
                    continue;
                }
                let at = m
                    .plex_guid
                    .as_deref()
                    .and_then(|g| order.get(g).copied())
                    .unwrap_or(usize::MAX);
                found.push((at, m));
            }
        }
        found.sort_by_key(|(i, _)| *i);
        Ok(found.into_iter().map(|(_, m)| m).collect())
    }

    fn hearts(&self, metadata: &[PlexMetadata]) -> Vec<Item> {
        let items: Vec<Item> = metadata.iter().map(|m| self.mapper.item(m)).collect();
        swiftly_model::switches::without_hollow_series(items)
            .into_iter()
            .map(|mut i| {
                i.user_data.get_or_insert_with(Default::default).is_favorite = Some(true);
                i
            })
            .collect()
    }

    /// `list(.., LibraryFilter::Watchlist, ..)` for one library: the sort, the type and the
    /// genre of the page are kept.
    pub(crate) async fn watchlist_list(
        &self,
        section: &str,
        type_: Option<&str>,
        sort: &str,
        genre_id: Option<&str>,
        start: i64,
        size: i64,
    ) -> Result<PlexPage, PlexError> {
        let sections: Vec<PlexSection> = self
            .sections()
            .await?
            .into_iter()
            .filter(|s| s.key == section)
            .collect();
        let mut filters: Vec<(String, String)> = Vec::new();
        if let Some(number) = type_.and_then(crate::mapping::PlexMapper::plex_type_number) {
            filters.push(("type".into(), number.to_string()));
        }
        if let Some(g) = genre_id {
            filters.push(("genre".into(), g.to_string()));
        }
        let found = self
            .watchlist_metadata(&sections, &[], &filters, &[])
            .await?;
        let runs: Vec<Vec<PlexMetadata>> = found.into_iter().map(|m| vec![m]).collect();
        let sorted = crate::merge::merged(&runs, Some(sort));
        let total = sorted.len() as i64;
        let page: Vec<PlexMetadata> = sorted
            .into_iter()
            .skip(usize::try_from(start).unwrap_or(0))
            .take(usize::try_from(size).unwrap_or(0))
            .collect();
        Ok(PlexPage {
            items: self.hearts(&page),
            total,
            start,
        })
    }

    /// `items_page` with the `IsFavorite` filter: the Merkliste. `query` is what the normal path
    /// would send (sort, `inProgress`, `unwatched`, `actor`); every part of it is kept.
    pub(crate) async fn watchlist_items(
        &self,
        q: &swiftly_jellyfin::ItemsQuery,
        query: &[(String, String)],
    ) -> Result<swiftly_model::ItemsResponse, PlexError> {
        let sort = query
            .iter()
            .find(|(k, _)| k == "sort")
            .map(|(_, v)| v.clone());
        let filters: Vec<(String, String)> =
            query.iter().filter(|(k, _)| k != "sort").cloned().collect();
        let all: Vec<PlexSection> = self
            .sections()
            .await?
            .into_iter()
            .filter(|s| s.type_ == "movie" || s.type_ == "show")
            .collect();
        let sections = match &q.parent_id {
            None => all,
            Some(id) => match self.parent(id, q.recursive).await? {
                Parent::Section(s) => vec![s],
                // A collection (or the children of a title): the ones of it that are on the
                // watchlist, in the collection's order.
                inner @ (Parent::Collection(_) | Parent::Children(_)) => {
                    let inside = match inner {
                        Parent::Collection(id) => self.collection_items(&id).await?,
                        Parent::Children(id) => self.children(&id).await?,
                        Parent::Section(_) => unreachable!(),
                    };
                    let on: Vec<PlexMetadata> =
                        self.watchlist_metadata(&all, &[], &[], &[]).await?;
                    let kept: Vec<Item> = inside
                        .into_iter()
                        .filter(|i| on.iter().any(|m| m.rating_key == i.id))
                        .map(|mut i| {
                            i.user_data.get_or_insert_with(Default::default).is_favorite =
                                Some(true);
                            i
                        })
                        .collect();
                    return Ok(Self::slice(
                        &kept,
                        q.start_index,
                        q.limit,
                        &q.include_item_types,
                    ));
                }
            },
        };
        let found = self
            .watchlist_metadata(&sections, &q.include_item_types, &filters, &q.genres)
            .await?;
        let runs: Vec<Vec<PlexMetadata>> = found.into_iter().map(|m| vec![m]).collect();
        let sorted = crate::merge::merged(&runs, sort.as_deref());
        let total = sorted.len() as i64;
        let page: Vec<PlexMetadata> = sorted
            .into_iter()
            .skip(usize::try_from(q.start_index).unwrap_or(0))
            .take(if q.limit > 0 {
                usize::try_from(q.limit).unwrap_or(0)
            } else {
                usize::MAX
            })
            .collect();
        Ok(swiftly_model::ItemsResponse::new(self.hearts(&page), total).of_delivered(page.len()))
    }
}

#[cfg(test)]
mod provider_tests {
    use super::Providers;

    #[test]
    fn the_fixture_redirects_both_provider_hosts_and_nothing_else_does() {
        let p = Providers::from_fixture(Some("http://127.0.0.1:4242".into()));
        assert_eq!(
            (p.discover.as_str(), p.metadata.as_str()),
            ("http://127.0.0.1:4242", "http://127.0.0.1:4242")
        );
        let real = Providers::from_fixture(None);
        assert_eq!(real.discover, "https://discover.provider.plex.tv");
        assert_eq!(real.metadata, "https://metadata.provider.plex.tv");
    }
}
