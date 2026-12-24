//! The person page and the playlist page (`PersonView`, `PlaylistView`): the sans-I/O view
//! models of `swiftly-vm` plus the loads the Swift screens do (details, filmography pages,
//! playlist entries, the Seerr filmography).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use swiftly_jellyfin::{ItemsQuery, JellyfinClient};
use swiftly_l10n::Locale;
use swiftly_library::{ListRules, client_ext};
use swiftly_model::{Item, Person};
use swiftly_vm::{
    AccountRef, Host, PERSON_PAGE_SIZE, PersonDetail, PersonVm, PlaylistVm, RequestableHit, Shared,
    Tile,
};

use crate::error::CoreError;
use crate::seerr::SeerrModel;
use crate::transport::CoreTransport;
use swiftly_seerr::SeerrHit;

type Client = JellyfinClient<Shared<CoreTransport>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The cast entry the person page opens from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonInfo {
    /// Person id.
    pub id: String,
    /// Name.
    pub name: String,
    /// The role played in the title the tap came from.
    pub role: Option<String>,
    /// `Actor`, `Director` ...
    pub kind: Option<String>,
    /// Tag of the portrait.
    pub image_tag: Option<String>,
    /// Set for a cast member of a Seerr title (the TMDB person id): the page then has no library entry.
    pub tmdb: Option<i64>,
    /// The TMDB portrait address of such a person.
    pub image_url: Option<String>,
}

/// The one "open person" intent of a Seerr cast tile (title page of a title that is not on the server): what the person
/// page opens with. Every host passes the tapped tile here and opens its person page with the answer, so a Seerr cast
/// tile and a library cast tile end on the same page.
#[uniffi::export]
pub fn seerr_cast_person(cast: swiftly_vm::SeerrCast) -> PersonInfo {
    let seerr = cast.person_ref();
    PersonInfo {
        id: String::new(),
        name: cast.name,
        role: cast.role,
        kind: Some("Actor".into()),
        image_tag: None,
        tmdb: Some(seerr.tmdb),
        image_url: seerr.image,
    }
}

/// Formats a birthday for the language ("1. Mai 1980": `date.formatted(date: .long)`).
#[uniffi::export(with_foreign)]
pub trait DateText: Send + Sync {
    /// The long date for an ISO timestamp from the server, in the device's language; `None`
    /// when it cannot be read.
    fn long_date(&self, iso: String) -> Option<String>;
}

/// What the person page draws.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PersonPage {
    /// Grows with every change.
    pub version: u64,
    /// The name.
    pub name: String,
    /// "Rolle in Titel".
    pub role_line: Option<String>,
    /// The portrait address of a Seerr person (a library person has the picture tag of the host's own address).
    pub portrait_url: Option<String>,
    /// "Geboren ...".
    pub born_line: Option<String>,
    /// First production place.
    pub place: Option<String>,
    /// The biography.
    pub biography: Option<String>,
    /// Shown in full.
    pub biography_expanded: bool,
    /// "Mehr" or "Weniger".
    pub biography_toggle: String,
    /// "Auf deinem Server".
    pub rail_title: String,
    /// Titles on the own server.
    pub titles: Vec<Tile>,
    /// Server total.
    pub total: i64,
    /// "Kann angefragt werden".
    pub requestable_title: String,
    /// Seerr ids that can be requested.
    pub requestable: Vec<String>,
    /// The same titles as full Seerr hits (for the tiles), in the same order.
    pub requestable_hits: Vec<SeerrHit>,
    /// Address of the banner picture (first landscape image of the titles); `None` = no banner.
    pub banner: Option<String>,
    /// The server answered.
    pub loaded: bool,
    /// The server did not answer and nothing is shown.
    pub disrupted: bool,
    /// The empty text.
    pub empty_text: Option<String>,
}

/// One person page.
#[derive(uniffi::Object)]
pub struct PersonModel {
    vm: Mutex<PersonVm>,
    client: Client,
    locale: Locale,
    hits: Mutex<Vec<SeerrHit>>,
    loads: Newest,
}

/// Counts the loads of a page, so that only the newest lands: two changes in a row start two, and the older answer (read
/// before the second change) may come last.
#[derive(Default)]
struct Newest(std::sync::atomic::AtomicU64);

impl Newest {
    fn begin(&self) -> u64 {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }
    fn is(&self, load: u64) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst) == load
    }
}

/// A next page on its way. The host may drop the call half way (Android cancels it when somebody leaves the page); the
/// model hears of it either way, or it would wait for that page and never ask for another.
struct NextPage<'a> {
    vm: &'a Mutex<PersonVm>,
    since: i64,
    page: Option<(Vec<Item>, i64)>,
}

impl Drop for NextPage<'_> {
    fn drop(&mut self) {
        lock(self.vm).page_loaded(self.since, self.page.take());
    }
}

impl PersonModel {
    pub(crate) fn build(
        transport: CoreTransport,
        host: &Host,
        account: &AccountRef,
        person: PersonInfo,
        origin: Option<String>,
    ) -> Result<Arc<Self>, CoreError> {
        let client = swiftly_vm::account_client(&Arc::new(transport), host, account)?;
        let seerr = person.tmdb.map(|tmdb| swiftly_vm::SeerrPersonRef {
            tmdb,
            image: person.image_url.clone(),
        });
        let person = Person {
            id: person.id,
            name: person.name,
            role: person.role,
            type_: person.kind,
            primary_image_tag: person.image_tag,
        };
        let vm = match seerr {
            Some(seerr) => PersonVm::for_seerr(host.locale.clone(), person, seerr, origin),
            None => PersonVm::new(host.locale.clone(), person, origin),
        };
        Ok(Arc::new(Self {
            vm: Mutex::new(vm),
            client,
            locale: host.locale.clone(),
            hits: Mutex::new(Vec::new()),
            loads: Newest::default(),
        }))
    }

    async fn page(&self, id: &str, since: i64, limit: i64) -> Option<(Vec<Item>, i64)> {
        let q = ItemsQuery {
            limit,
            start_index: since,
            sort_by: "ProductionYear,SortName".into(),
            sort_order: "Descending".into(),
            recursive: true,
            include_item_types: vec!["Movie".into(), "Series".into()],
            person_ids: vec![id.to_owned()],
            ..ItemsQuery::default()
        };
        let answer = self.client.items(&q).await.ok()?;
        Some((
            ListRules::without_double(&answer.items),
            answer.total_record_count,
        ))
    }

    fn part_of(&self) -> PersonPage {
        let vm = lock(&self.vm);
        let p = vm.part();
        PersonPage {
            version: p.version,
            name: p.name.clone(),
            role_line: p.role_line.clone(),
            portrait_url: p.portrait_url.clone(),
            born_line: p.born_line.clone(),
            place: p.place.clone(),
            biography: p.biography.clone(),
            biography_expanded: p.biography_expanded,
            biography_toggle: p.biography_toggle.clone(),
            rail_title: p.rail_title.clone(),
            titles: swiftly_vm::poster_tiles(&p.titles, &self.client, self.locale.clone()),
            total: p.total,
            requestable_title: p.requestable_title.clone(),
            requestable: p.requestable.clone(),
            requestable_hits: {
                let all = lock(&self.hits);
                p.requestable
                    .iter()
                    .filter_map(|id| all.iter().find(|h| h.id.to_string() == *id).cloned())
                    .collect()
            },
            banner: swiftly_vm::banner_of(&p.titles, &self.client),
            loaded: p.loaded,
            disrupted: p.disrupted,
            empty_text: p.empty_text.clone(),
        }
    }
}

#[uniffi::export]
impl PersonModel {
    /// What the page draws now.
    pub fn page_now(&self) -> PersonPage {
        self.part_of()
    }

    /// Loads the details and the first page of the filmography; returns the new page.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn load(&self, dates: Arc<dyn DateText>) -> Result<PersonPage, CoreError> {
        if !lock(&self.vm).in_library() {
            lock(&self.vm).loaded_without_library();
            return Ok(self.part_of());
        }
        let load = self.loads.begin();
        let id = lock(&self.vm).person_id().to_owned();
        // An open page is asked for again as far as it was shown.
        let mut size = lock(&self.vm).load_size();
        let (item, mut page) =
            futures_util::future::join(self.client.item(&id), self.page(&id, 0, size)).await;
        let detail = item.ok().map(|i| PersonDetail {
            born: i.premiere_date.clone().and_then(|d| dates.long_date(d)),
            places: i.production_locations.clone().unwrap_or_default(),
            biography: i.overview.clone().filter(|t| !t.is_empty()),
            tmdb_id: i
                .provider_ids
                .as_ref()
                .and_then(|m| m.get("Tmdb"))
                .and_then(|t| t.parse().ok()),
        });
        while self.loads.is(load) {
            let Some(more) = lock(&self.vm).loaded_up_to(size, detail.clone(), page) else {
                break;
            };
            size = more;
            page = self.page(&id, 0, size).await;
        }
        Ok(self.part_of())
    }

    /// Asks Seerr (if connected) for the person's filmography once the details are in; hits the server has
    /// already are dropped by the page.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn load_seerr(
        &self,
        seerr: Option<Arc<SeerrModel>>,
    ) -> Result<PersonPage, CoreError> {
        let tmdb = lock(&self.vm).tmdb_id();
        // Not connected or no TMDB id: Seerr has nothing to say, and the page may say "nothing else".
        let (Some(seerr), Some(tmdb)) = (seerr, tmdb) else {
            lock(&self.vm).seerr_loaded(&[]);
            return Ok(self.part_of());
        };
        {
            let all = seerr.filmography(tmdb).await?;
            let hits: Vec<RequestableHit> = all
                .iter()
                .cloned()
                .map(|h| RequestableHit {
                    id: h.id.to_string(),
                    title: h.title,
                    already_present: h.state == swiftly_seerr::SeerrState::Present,
                })
                .collect();
            lock(&self.vm).seerr_loaded(&hits);
            *lock(&self.hits) = all;
        }
        Ok(self.part_of())
    }

    /// "Mehr" / "Weniger".
    pub fn toggle_biography(&self) -> PersonPage {
        lock(&self.vm).toggle_biography();
        self.part_of()
    }

    /// A title came into view; loads the next page when it is the end of the list.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn title_visible(&self, id: String) -> Result<PersonPage, CoreError> {
        let next = lock(&self.vm).title_visible(&id);
        if let Some(since) = next {
            let person = lock(&self.vm).person_id().to_owned();
            let mut on_its_way = NextPage {
                vm: &self.vm,
                since,
                page: None,
            };
            on_its_way.page = self.page(&person, since, PERSON_PAGE_SIZE).await;
        }
        Ok(self.part_of())
    }
}

/// The empty state of a playlist.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlaylistEmptyText {
    /// Headline.
    pub headline: String,
    /// Explanation.
    pub text: String,
    /// The quiet button that reloads.
    pub button: String,
}

/// What the playlist page draws.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlaylistPage {
    /// Grows with every change.
    pub version: u64,
    /// The playlist's name.
    pub title: String,
    /// The shown entries in order.
    pub shown: Vec<Tile>,
    /// The count mark; `None` while empty.
    pub count: Option<u64>,
    /// The first load is under way.
    pub loading: bool,
    /// The server did not answer and nothing was loaded before.
    pub disrupted: bool,
    /// Nothing to show and the server did answer.
    pub empty: Option<PlaylistEmptyText>,
}

/// One playlist page.
#[derive(uniffi::Object)]
pub struct PlaylistModel {
    vm: Mutex<PlaylistVm>,
    client: Client,
    locale: Locale,
}

impl PlaylistModel {
    pub(crate) fn build(
        transport: CoreTransport,
        host: &Host,
        account: &AccountRef,
        playlist: &Tile,
        art: Option<String>,
    ) -> Result<Arc<Self>, CoreError> {
        let client = swiftly_vm::account_client(&Arc::new(transport), host, account)?;
        let item = crate::detail::item_of(playlist);
        Ok(Arc::new(Self {
            vm: Mutex::new(PlaylistVm::new(host.locale.clone(), item, art)),
            client,
            locale: host.locale.clone(),
        }))
    }

    fn part_of(&self) -> PlaylistPage {
        let vm = lock(&self.vm);
        let p = vm.part();
        PlaylistPage {
            version: p.version,
            title: p.title.clone(),
            shown: swiftly_vm::poster_tiles(&p.shown, &self.client, self.locale.clone()),
            count: p.count.map(|c| c as u64),
            loading: p.loading,
            disrupted: p.disrupted,
            empty: p.empty.as_ref().map(|e| PlaylistEmptyText {
                headline: e.headline.clone(),
                text: e.text.clone(),
                button: e.button.clone(),
            }),
        }
    }
}

#[uniffi::export]
impl PlaylistModel {
    /// What the page draws now.
    pub fn page_now(&self) -> PlaylistPage {
        self.part_of()
    }

    /// Loads (or reloads) the entries; returns the new page.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn load(&self) -> Result<PlaylistPage, CoreError> {
        let id = lock(&self.vm).playlist_id().to_owned();
        let found = client_ext::playlist_entries_video(&self.client, &id, true).await;
        let failure = found.as_ref().err().map(CoreError::page);
        lock(&self.vm).loaded(found.ok());
        // The page keeps its own state (`disrupted`); the error tells the shell why, so a refused token is not "the server went dark".
        match failure {
            Some(error) => Err(error),
            None => Ok(self.part_of()),
        }
    }

    /// "Play": the first shown entry.
    pub fn start(&self) -> Option<Tile> {
        let vm = lock(&self.vm);
        let first = vm.start()?;
        swiftly_vm::poster_tiles(
            std::slice::from_ref(first),
            &self.client,
            self.locale.clone(),
        )
        .into_iter()
        .next()
    }
}

#[cfg(test)]
mod seerr_person_tests {
    use super::*;

    #[test]
    fn only_the_newest_load_of_a_person_page_lands() {
        let loads = Newest::default();
        let (first, second) = (loads.begin(), loads.begin());
        assert!(loads.is(second) && !loads.is(first));
    }

    #[test]
    fn a_seerr_cast_tile_opens_the_person_page_with_its_tmdb_id() {
        let info = seerr_cast_person(swiftly_vm::SeerrCast {
            person: 1234,
            name: "Anna Test".into(),
            role: Some("Mara".into()),
            image: Some("https://image.example/185/a.jpg".into()),
        });
        assert_eq!(info.tmdb, Some(1234));
        assert!(info.id.is_empty());
        assert_eq!(info.role.as_deref(), Some("Mara"));
        assert_eq!(
            info.image_url.as_deref(),
            Some("https://image.example/185/a.jpg")
        );
    }
}

#[cfg(test)]
mod person_paging_tests {
    use super::*;
    use crate::transport::{HttpClient, HttpFailure, NetRequest, NetResponse};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// A person with 150 films; while `hang` is set, a page of the filmography never comes.
    #[derive(Default)]
    struct Server {
        hang: AtomicBool,
    }

    #[async_trait::async_trait]
    impl HttpClient for Server {
        async fn send(&self, r: NetRequest) -> Result<NetResponse, HttpFailure> {
            let url = swiftly_net::Url::parse(&r.url).unwrap();
            let number = |name: &str| {
                url.query_pairs()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .and_then(|(_, v)| v.parse::<usize>().ok())
            };
            let body = match number("limit") {
                None => serde_json::json!({"Id": "p1", "Name": "Mara Brandt"}),
                Some(limit) => {
                    let since = number("startIndex").unwrap_or(0);
                    if self.hang.load(Ordering::SeqCst) {
                        std::future::pending::<()>().await;
                    }
                    let items: Vec<_> = (since..150.min(since + limit))
                        .map(|n| serde_json::json!({"Id": format!("m{n}"), "Name": format!("Film {n}"), "Type": "Movie"}))
                        .collect();
                    serde_json::json!({"Items": items, "TotalRecordCount": 150})
                }
            };
            Ok(NetResponse {
                status: 200,
                headers: vec![],
                body: body.to_string().into_bytes(),
                url: None,
            })
        }
    }

    struct NoDates;
    impl DateText for NoDates {
        fn long_date(&self, _: String) -> Option<String> {
            None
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

    struct Spawn;
    impl swiftly_vm::Spawner for Spawn {
        fn spawn(&self, task: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>) {
            drop(tokio::spawn(task));
        }
    }

    fn model(server: &Arc<Server>) -> Arc<PersonModel> {
        let host = Host {
            spawner: Arc::new(Spawn),
            clock: Arc::new(swiftly_vm::SystemClock),
            store: Arc::new(NoStore),
            locale: Locale::parse("en"),
            device_name: "test".into(),
            client_version: "1".into(),
            zone: swiftly_vm::utc_zone(),
            cache: None,
        };
        let account = AccountRef {
            base_url: "https://person.example".into(),
            user_id: "u1".into(),
            token: "tok".into(),
            server_kind: swiftly_jellyfin::ServerKind::Jellyfin,
            device_id: "dev".into(),
            plex_machine_id: None,
            plex_account_token: None,
            plex_is_local: None,
        };
        let transport = CoreTransport::new(Arc::clone(server) as Arc<dyn HttpClient>);
        let person = PersonInfo {
            id: "p1".into(),
            name: "Mara Brandt".into(),
            role: None,
            kind: None,
            image_tag: None,
            tmdb: None,
            image_url: None,
        };
        PersonModel::build(transport, &host, &account, person, None).unwrap()
    }

    /// Android asks for the next page in the scope of the page: somebody who leaves it cancels the request, and the
    /// model is kept for the way back.
    #[tokio::test]
    async fn a_cancelled_next_page_does_not_end_the_filmography() {
        let server = Arc::new(Server::default());
        let m = model(&server);
        assert_eq!(m.load(Arc::new(NoDates)).await.unwrap().titles.len(), 60);
        server.hang.store(true, Ordering::SeqCst);
        let left = tokio::time::timeout(Duration::from_millis(50), m.title_visible("m59".into()));
        assert!(left.await.is_err(), "the page was still on its way");
        server.hang.store(false, Ordering::SeqCst);
        let back = m.title_visible("m59".into()).await.unwrap();
        assert_eq!(back.titles.len(), 120);
    }
}
