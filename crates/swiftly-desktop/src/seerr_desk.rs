//! The Seerr screens of the core (`swiftly_vm::seerr_io`: hub, lists, title page with its request sheet) over the
//! desktop's transport and the stored Seerr session of the Settings page. The core runs the calls and keeps every state
//! machine; this type only gives the core's futures a place to run and tells the pages that something changed.
//! Without a stored session there is no desk and nothing Seerr shows at all (an add-on leaves no hole).

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient};
use swiftly_settings::{KeyValueStore, Value, keys};
use swiftly_vm::{SeerrAdminScreen, SeerrHub, SeerrListsScreen, SeerrTitleScreen};

use crate::seerr_start::Seated;

/// The connection of the screens.
pub type Hub = SeerrHub<Seated, NoCookies>;
/// The lists: discover rails, search block, "Meine Anfragen", the home block.
pub type Lists = SeerrListsScreen<Seated, NoCookies>;
/// The administrator's queue and problems.
pub type Admin = SeerrAdminScreen<Seated, NoCookies>;
/// One title page with its request sheet.
pub type Title = SeerrTitleScreen<Seated, NoCookies>;

/// How many calls are out and how often one came back.
#[derive(Default)]
struct Work {
    pending: AtomicU32,
    changed: AtomicU64,
}

/// Title pages read ahead, by kind and TMDB id.
type ReadAhead = std::collections::BTreeMap<(String, i64), Arc<Title>>;

/// The core's Seerr screens of one signed-in desktop.
#[derive(Clone)]
pub struct Desk {
    core: Arc<crate::live::Core>,
    /// The connection it speaks to.
    access: SeerrAccess,
    /// The signed-in media server account: the home block looks its arrivals up there.
    account: Option<swiftly_vm::AccountRef>,
    hub: Arc<Hub>,
    lists: Arc<Lists>,
    admin: Arc<Admin>,
    work: Arc<Work>,
    /// The two Start switches (arrival banners, "Meine Anfragen") the block was last read or set with.
    applied: Arc<std::sync::Mutex<Option<(bool, bool)>>>,
    /// The titles of the rails and the search that the own library has (`SeerrSearchFlow.own`), by art and TMDB id, and
    /// the ones already asked about.
    own: Arc<std::sync::Mutex<Own>>,
    /// Title pages read while the pointer rested on their tile (kind and TMDB id), until one is opened.
    ahead: Arc<std::sync::Mutex<ReadAhead>>,
}

/// What the library lookup of the tiles has found so far.
#[derive(Default)]
struct Own {
    found: std::collections::BTreeMap<(String, i64), swiftly_vm::LibraryHit>,
    asked: std::collections::BTreeSet<(String, i64)>,
}

impl Desk {
    /// The desk of the connection in use; `None` when Seerr is not connected.
    pub fn stored(core: &Arc<crate::live::Core>) -> Option<Desk> {
        Some(Desk::over(core, core.seerr_access()?))
    }

    /// The screens over the connection `access`.
    pub(crate) fn over(core: &Arc<crate::live::Core>, access: SeerrAccess) -> Desk {
        // The last answers of every read are kept in the core's cache: a screen paints them before the live read.
        let stash = core.host().cache.map(|cache| {
            swiftly_vm::SeerrStash::for_connection(cache, &access.address, &access.cookie)
        });
        let sessions = core.seerr_start.sessions();
        let accounts = core.accounts_list();
        // The Seerr address of any account may be the Engine of another one.
        for e in accounts.iter().filter(|e| core.lives_at_engine(e)) {
            sessions.note_server(&e.server, true);
        }
        let mut client = SeerrClient::with_jar(access.clone(), Seated::of(core), NoCookies)
            .with_sessions(sessions);
        if let Some(e) = accounts.iter().find(|e| e.active) {
            client.set_media_server(&e.server, e.kind);
        }
        if let Some(stash) = stash {
            client = client.with_stash(stash);
        }
        // The desktop's log is stderr: one `[Seerr]` line per call and per screen (path, status, milliseconds).
        client = client.with_log(Arc::new(|line: &str| eprintln!("{line}")));
        let hub = Hub::new(Some(client), core.host().locale.tag());
        let lists = Lists::new(Arc::clone(&hub));
        let admin = Admin::new(Arc::clone(&hub));
        Desk {
            core: Arc::clone(core),
            access,
            account: None,
            hub,
            lists,
            admin,
            work: Arc::new(Work::default()),
            applied: Arc::new(std::sync::Mutex::new(None)),
            own: Arc::default(),
            ahead: Arc::default(),
        }
    }

    /// The connection the desk speaks to.
    pub(crate) fn access(&self) -> &SeerrAccess {
        &self.access
    }

    /// The same desk, with the account whose library the home block looks arrivals up in.
    pub fn with_account(mut self, account: swiftly_vm::AccountRef) -> Desk {
        self.account = Some(account);
        self
    }

    /// The key of the account the desk was made for (tests).
    pub(crate) fn account_key(&self) -> Option<String> {
        self.account.as_ref().map(swiftly_vm::AccountRef::key)
    }

    /// The device's settings (the arrival switch and the closed banners).
    /// The "Meine Anfragen" switch as the Start page honours it (off until the user switches it on).
    fn requests_rail_on(st: &swiftly_settings::Settings<crate::settings_screen::Mem>) -> bool {
        st.get(&keys::SEERR_REQUESTS_RAIL)
            && swiftly_library::SeerrSection::Requests.on_start(swiftly_library::HomeForm::Desktop)
    }

    /// The "ist da" switch as the Start page honours it (`SeerrSection::on_start` decides per device form; the desktop
    /// shows the cards like the iPad).
    fn arrival_on(st: &swiftly_settings::Settings<crate::settings_screen::Mem>) -> bool {
        st.get(&keys::SEERR_ARRIVAL_HINT)
            && swiftly_library::SeerrSection::Arrival.on_start(swiftly_library::HomeForm::Desktop)
    }

    fn settings(&self) -> swiftly_settings::Settings<crate::settings_screen::Mem> {
        swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(Arc::clone(
            &self.core.settings,
        )
            as Arc<dyn swiftly_settings::KeyValueStore>))
    }

    /// The library lookup of the home block (arrival banners): this account's Jellyfin/Emby server by TMDB id.
    fn finder(
        &self,
    ) -> impl Fn(
        String,
        i64,
    )
        -> std::pin::Pin<Box<dyn Future<Output = Option<swiftly_vm::LibraryHit>> + Send>>
    + Clone
    + Send
    + Sync
    + 'static {
        let (core, account) = (Arc::clone(&self.core), self.account.clone());
        move |art: String, tmdb: i64| {
            let (core, account) = (Arc::clone(&core), account.clone());
            Box::pin(async move {
                let account = account?;
                if account.server_kind == swiftly_jellyfin::ServerKind::Plex {
                    return None;
                }
                // Films, series, people and collections (`AppModel.ownTarget`): the library kind comes from the core.
                let kind = swiftly_vm::own_kind(&art);
                let client = core.client_for(&account).ok()?;
                let id = client.item_id_by_tmdb(tmdb, kind).await.ok().flatten()?;
                let cover = client.image_url_by_id(&id, 360).map(|u| u.to_string());
                let item = client.item(&id).await.ok();
                Some(swiftly_vm::LibraryHit {
                    id,
                    cover,
                    year: item.as_ref().and_then(|i| i.production_year),
                    progress: item
                        .as_ref()
                        .and_then(|i| i.watched_share())
                        .map(|s| s.clamp(0.0, 1.0) as f32),
                    mark: item.as_ref().and_then(swiftly_vm::library_mark),
                    name: item.map(|i| i.name).filter(|n| !n.is_empty()),
                })
            })
        }
    }

    /// Looks the films, series, people and collections of `cards` (`art`, TMDB id) up in the own library, once each: a title
    /// the server has is a normal poster tile that opens its own page, never a Seerr tile (`SeerrDiscoverView.tile`,
    /// `ownTarget`); a person or collection it has stands in the "Auf deinem Server" block of the search.
    pub fn resolve_own(&self, cards: &[(String, i64)]) {
        let todo: Vec<(String, i64)> = {
            let mut own = self.own.lock().unwrap_or_else(|e| e.into_inner());
            cards
                .iter()
                .filter(|(art, _)| matches!(art.as_str(), "movie" | "tv" | "person" | "collection"))
                .filter(|c| own.asked.insert((*c).clone()))
                .cloned()
                .collect()
        };
        if todo.is_empty() {
            return;
        }
        let (find, own) = (self.finder(), Arc::clone(&self.own));
        self.run(async move {
            for (art, tmdb) in todo {
                if let Some(hit) = find(art.clone(), tmdb).await {
                    own.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .found
                        .insert((art, tmdb), hit);
                }
            }
        });
    }

    /// The library titles found so far, by art and TMDB id.
    pub fn own(&self) -> std::collections::BTreeMap<(String, i64), swiftly_vm::LibraryHit> {
        self.own
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .found
            .clone()
    }

    /// The rails of the empty Search page: the last visit's rails first (stash), then the live read.
    pub fn load_discover(&self) {
        let (lists, work) = (Arc::clone(&self.lists), Arc::clone(&self.work));
        self.run(async move {
            if lists.restore_discover().await {
                work.changed.fetch_add(1, Ordering::SeqCst);
            }
            let _ = lists.load_discover().await;
        });
    }

    /// "Meine Anfragen": the last visit's list first (stash; the filter pills work on it at once), then the live read.
    pub fn load_requests(&self) {
        let (lists, work) = (Arc::clone(&self.lists), Arc::clone(&self.work));
        let hub = Arc::clone(&self.hub);
        self.run(async move {
            if lists.restore_requests().await {
                work.changed.fetch_add(1, Ordering::SeqCst);
            }
            let _ = lists.load_requests().await;
            // This page's hub is its own: the tab row's "Anfragen 2" (`Catalyst ManagementHubView` shows the count from the
            // profile entry) needs the counts here too, not only on the page of the reports.
            let _ = hub.refresh_counts().await;
        });
    }

    /// The admin page: the last visit's queue and problems first (stash), then one live read of counts, queue and
    /// problems side by side.
    pub fn load_admin(&self) {
        let (admin, work) = (Arc::clone(&self.admin), Arc::clone(&self.work));
        self.run(async move {
            if admin.restore_all().await {
                work.changed.fetch_add(1, Ordering::SeqCst);
            }
            let _ = admin.load_all().await;
        });
    }

    /// Reads the home block again from the core (`SeerrListsScreen::load_home`: the same call the iPhone makes): the
    /// request ids closed on this device and the setting `seerrArrivalHint` go in, the library lookup by TMDB id is this
    /// account's Jellyfin/Emby server. A Plex account has no such call and never shows an arrival.
    pub fn load_home(&self) {
        let st = self.settings();
        let dismissed: Vec<i64> = st
            .get(&keys::SEERR_ARRIVAL_DISMISSED)
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect();
        let on = Self::arrival_on(&st);
        let requests_on = Self::requests_rail_on(&st);
        *self.applied.lock().unwrap_or_else(|e| e.into_inner()) = Some((on, requests_on));
        let find = self.finder();
        // The first frame already knows the block's room: what the last start of this profile showed is reserved
        // until the answer is in (`SeerrHomeState::Pending`), and the answer's shape is stored for the next start.
        let key =
            swiftly_vm::seerr_home_memory_key(self.account.as_ref().map(|a| a.key()).as_deref());
        let remembered = match KeyValueStore::get(&*self.core.settings, &key) {
            Some(Value::Str(code)) => code,
            _ => String::new(),
        };
        self.lists.begin_home(&remembered);
        // The stack stays as it was left (the core shows it open only with two or more cards).
        self.lists
            .set_arrivals_expanded(st.get(&keys::SEERR_ARRIVAL_EXPANDED));
        let (lists, store) = (Arc::clone(&self.lists), Arc::clone(&self.core.settings));
        let (work, again) = (Arc::clone(&self.work), find.clone());
        let hub = Arc::clone(&self.hub);
        self.run(async move {
            // What the last start showed is there at once (the core's stash, no call); the live read replaces it.
            if lists
                .restore_home(dismissed.clone(), on, requests_on, again)
                .await
            {
                work.changed.fetch_add(1, Ordering::SeqCst);
            }
            let info = lists.load_home(dismissed, on, requests_on, find).await;
            if info.state != swiftly_vm::SeerrHomeState::Pending {
                let _ = KeyValueStore::set(&*store, &key, Value::Str(info.memory));
            }
            // Start stands: the first Seerr read of this start fills the stash for every other Seerr page (the core
            // runs it once at a time; the pages wait for it instead of reading the same calls again).
            hub.warm_up().await;
        });
    }

    /// Start follows its two switches at once (Settings > Darstellung > Startseite), not at the next read: "Meine Anfragen"
    /// is applied to the block as it stands (its requests are in already); the arrival banners need the library lookup, so
    /// switching them on reads the block again. Returns whether anything changed.
    pub fn follow_switches(&self) -> bool {
        let st = self.settings();
        let now = (Self::arrival_on(&st), Self::requests_rail_on(&st));
        let before = *self.applied.lock().unwrap_or_else(|e| e.into_inner());
        match before {
            Some(b) if b == now => false,
            None => false,
            Some((arrival, _)) if arrival != now.0 => {
                self.load_home();
                true
            }
            Some(_) => {
                self.lists.set_requests_enabled(now.1);
                *self.applied.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
                true
            }
        }
    }

    /// The X on the arrival banner: the core hides that request for good, the device keeps the ids.
    pub fn dismiss_arrival(&self, request_id: i64) {
        let ids = self.lists.dismiss_arrival(request_id);
        let _ = self.settings().set(
            &keys::SEERR_ARRIVAL_DISMISSED,
            ids.iter().map(i64::to_string).collect(),
        );
        let home = self.lists.home();
        // The core closes a stack of fewer than two cards: keep the stored state in step.
        let _ = self
            .settings()
            .set(&keys::SEERR_ARRIVAL_EXPANDED, home.arrivals_expanded);
        // The next start reserves the room the block has now, not the one with the card gone.
        let key =
            swiftly_vm::seerr_home_memory_key(self.account.as_ref().map(|a| a.key()).as_deref());
        let _ = KeyValueStore::set(&*self.core.settings, &key, Value::Str(home.memory));
    }

    /// The one Profile entry for this account right now (the sections of the management page and what waits on them).
    pub fn entry(&self) -> Option<swiftly_vm::ProfileEntry> {
        crate::server_admin_link::entry_for(&self.core, &self.hub.info())
    }

    /// The click or select on the closed stack, or "Weniger anzeigen": the core opens or closes it, the device keeps the
    /// state (the core shows it open only with two or more cards).
    pub fn set_arrivals_expanded(&self, on: bool) {
        let info = self.lists.set_arrivals_expanded(on);
        let _ = self
            .settings()
            .set(&keys::SEERR_ARRIVAL_EXPANDED, info.arrivals_expanded);
    }

    /// The hub (account, rights, counts).
    pub fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    /// The list screens.
    pub fn lists(&self) -> &Arc<Lists> {
        &self.lists
    }

    /// The administrator screens (queue, request detail, problems with their thread).
    pub fn admin(&self) -> &Arc<Admin> {
        &self.admin
    }

    /// The page of one title (`art` is `movie` or `tv`, `tmdb` its id).
    pub fn title(&self, art: &str, tmdb: i64) -> Arc<Title> {
        Title::new(Arc::clone(&self.hub), art.to_owned(), tmdb)
    }

    /// Reads the title page of a tile the pointer rests on, so that the page starts from it. Once until it is opened.
    pub fn prefetch_title(&self, art: &str, tmdb: i64) {
        let Ok(mut ahead) = self.ahead.lock() else {
            return;
        };
        ahead.entry((art.to_owned(), tmdb)).or_insert_with(|| {
            let title = self.title(art, tmdb);
            let t = Arc::clone(&title);
            self.run(async move {
                let _ = t.load().await;
            });
            title
        });
    }

    /// The title page read ahead for a tile, handed out once: each opened page has its own request sheet.
    pub fn take_ahead(&self, art: &str, tmdb: i64) -> Option<Arc<Title>> {
        self.ahead.lock().ok()?.remove(&(art.to_owned(), tmdb))
    }

    /// Runs one of the core's calls on the network runtime; the page draws again when it is done.
    pub fn run(&self, call: impl Future<Output = ()> + Send + 'static) {
        let work = Arc::clone(&self.work);
        work.pending.fetch_add(1, Ordering::SeqCst);
        self.core.spawn(async move {
            call.await;
            work.changed.fetch_add(1, Ordering::SeqCst);
            work.pending.fetch_sub(1, Ordering::SeqCst);
        });
    }

    /// This start decides first whether Seerr moves to https ([`crate::seerr_start`]).
    pub fn waits_for_move(&self) -> bool {
        self.core.seerr_start.used()
    }

    /// Grows whenever a call came back.
    pub fn changed(&self) -> u64 {
        self.work.changed.load(Ordering::SeqCst)
    }

    /// Seerr has said who the account is; until then no list has an answer.
    pub(crate) fn signed_in(&self) -> bool {
        self.hub.available()
    }

    /// A call is still out, so the screen keeps asking for frames.
    pub fn busy(&self) -> bool {
        self.work.pending.load(Ordering::SeqCst) > 0
    }
}

/// The similar titles a library page adds to its own: what is not on the server, without the page's own title
/// (`missing(besides:)`).
pub(crate) fn missing_titles(
    cards: &[swiftly_vm::SeerrTileCard],
    own: Option<i64>,
) -> Vec<swiftly_vm::SeerrTileCard> {
    cards
        .iter()
        .filter(|c| !c.on_server && Some(c.tmdb) != own)
        .cloned()
        .collect()
}

/// What a library page has asked Seerr about: once per title, and again while Seerr has not signed the account in and another
/// connection is stored by now. A page can be there before the sign-in to Seerr is through.
#[derive(Default)]
pub(crate) struct Asked {
    tmdb: Option<i64>,
    access: Option<SeerrAccess>,
}

impl Asked {
    /// Whether the page asks now about `tmdb`; notes that it did. `stored` is read only when it matters.
    pub(crate) fn due(
        &mut self,
        tmdb: i64,
        signed_in: bool,
        stored: impl FnOnce() -> Option<SeerrAccess>,
    ) -> bool {
        let same = self.tmdb == Some(tmdb);
        if same && signed_in {
            return false;
        }
        let access = stored();
        if same && (access.is_none() || access == self.access) {
            return false;
        }
        self.tmdb = Some(tmdb);
        self.access = access;
        true
    }

    /// The title asked about.
    pub(crate) fn tmdb(&self) -> Option<i64> {
        self.tmdb
    }

    /// The connection it was asked with (`None`: there was none).
    pub(crate) fn access(&self) -> Option<SeerrAccess> {
        self.access.clone()
    }
}

/// Seerr's similar titles for a film page of the library (`SeerrSimilarFeed`): only the list is asked, never the whole Seerr
/// page; without Seerr it stays empty, so the library's tiles never wait for it.
pub(crate) struct SimilarFeed {
    desk: Desk,
    cards: Arc<std::sync::Mutex<Arc<Vec<swiftly_vm::SeerrTileCard>>>>,
    /// The count of answers the page last read the cards at.
    read_at: std::cell::Cell<u64>,
}

impl SimilarFeed {
    /// Keeps the page's feed on the film `tmdb`: asks when `asked` says so.
    pub(crate) fn follow(
        feed: &mut Option<SimilarFeed>,
        asked: &mut Asked,
        core: &Arc<crate::live::Core>,
        tmdb: i64,
        stored: impl FnOnce() -> Option<SeerrAccess>,
    ) {
        if !core.requests_offered() {
            (*feed, *asked) = (None, Asked::default());
            return;
        }
        let signed_in = feed.as_ref().is_some_and(|f| f.desk.signed_in());
        if asked.due(tmdb, signed_in, stored) {
            *feed = asked
                .access()
                .map(|access| SimilarFeed::film(core, access, tmdb));
        }
    }

    /// Asks for the film `tmdb`.
    fn film(core: &Arc<crate::live::Core>, access: SeerrAccess, tmdb: i64) -> SimilarFeed {
        let desk = Desk::over(core, access);
        let cards = Arc::new(std::sync::Mutex::new(Arc::default()));
        let (lists, out) = (Arc::clone(&desk.lists), Arc::clone(&cards));
        desk.run(async move {
            let found = lists.similar("movie".to_owned(), tmdb).await;
            *out.lock().unwrap_or_else(|e| e.into_inner()) =
                Arc::new(missing_titles(&found, Some(tmdb)));
        });
        SimilarFeed {
            desk,
            cards,
            read_at: std::cell::Cell::new(0),
        }
    }

    /// What came so far.
    pub(crate) fn cards(&self) -> Arc<Vec<swiftly_vm::SeerrTileCard>> {
        // The count first: an answer that lands in between is read once more, never missed.
        self.read_at.set(self.desk.changed());
        Arc::clone(&self.cards.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The answer is still out, or came and the page has not read it yet.
    pub(crate) fn fills(&self) -> bool {
        self.desk.busy() || self.desk.changed() != self.read_at.get()
    }
}

/// Where a Seerr entry point of the Profile or Start leads; the suite opens that page over the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeerrRoute {
    /// "Meine Anfragen".
    Requests,
    /// "Verwaltung": the queue and the problems (only with the right to manage).
    Admin,
    /// "Verwaltung" on its reports tab.
    Issues,
}

#[cfg(test)]
mod missing_tests {
    use super::{Asked, SimilarFeed, missing_titles};
    use std::sync::Arc;
    use swiftly_net::MockTransport;
    use swiftly_seerr::SeerrAccess;

    fn access(cookie: &str) -> SeerrAccess {
        SeerrAccess {
            address: "https://seerr.example".into(),
            cookie: cookie.into(),
            headers: Vec::new(),
        }
    }

    const REQUESTS_OFF: &str = r#"{"product":"swiftly-engine","requestsEnabled":false}"#;

    /// An app over a scripted Seerr: `me` are its answers to "who am I", the film 1000 has one similar title that is on the
    /// server and one that is not.
    fn core(name: &str, me: &[u16]) -> Arc<crate::live::Core> {
        let mut net = MockTransport::new().route(
            "movie/1000/recommendations",
            200,
            r#"{"results":[
                {"id":1,"mediaType":"movie","title":"Nordstern","releaseDate":"2024-01-01"},
                {"id":2,"mediaType":"movie","title":"Hier","releaseDate":"2024-01-01","mediaInfo":{"status":5}}
            ]}"#,
        );
        net = net.route("swiftly/v1/system", 200, REQUESTS_OFF);
        for status in me {
            let body = r#"{"id":2,"displayName":"demo","permissions":32}"#;
            net = net.route("auth/me", *status, body);
        }
        let dir =
            std::env::temp_dir().join(format!("swiftly-similar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let core =
            crate::store::open_in_config_dir(&dir, || crate::live::Core::open_with(Some(net)));
        Arc::new(core.expect("core"))
    }

    /// How often Seerr was asked so far.
    fn calls(core: &crate::live::Core) -> usize {
        // The core reads the 401 answers over its transport.
        let mut net = &*core.net;
        while let crate::net::AppTransport::Watched(inner, _) = net {
            net = inner;
        }
        let crate::net::AppTransport::Mock(net) = net else {
            panic!("a scripted transport");
        };
        let host = Some("seerr.example");
        let all = net.requests();
        all.iter().filter(|r| r.url.host_str() == host).count()
    }

    /// Waits for the feed and reads its titles, as the page's frames do.
    fn titles(feed: &SimilarFeed) -> Vec<String> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while feed.fills() && std::time::Instant::now() < end {
            let _ = feed.cards();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!feed.fills(), "Seerr never answered");
        feed.cards().iter().map(|c| c.title.clone()).collect()
    }

    /// F-297: a film page builds its own connection, which knows nobody yet; it signs in first and then asks for the list.
    #[test]
    fn a_film_page_shows_what_seerr_could_fetch() {
        let core = core("first", &[200]);
        let (mut feed, mut asked) = (None, Asked::default());
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("a=1")));
        assert_eq!(titles(feed.as_ref().expect("a feed")), ["Nordstern"]);
        // Answered: the next frames ask nothing more, whatever is stored.
        let before = calls(&core);
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("a=2")));
        assert_eq!(titles(feed.as_ref().expect("a feed")), ["Nordstern"]);
        assert_eq!(calls(&core), before);
    }

    /// F-297: the page was there before the sign-in to Seerr; the titles come once the connection is stored.
    #[test]
    fn a_film_page_opened_before_the_sign_in_to_seerr_asks_again_after_it() {
        let core = core("early", &[401, 200]);
        let (mut feed, mut asked) = (None, Asked::default());
        for _ in 0..3 {
            SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || None);
        }
        assert!(feed.is_none() && calls(&core) == 0);
        // An ended session is asked with once, not on every frame.
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("old=1")));
        assert!(titles(feed.as_ref().expect("a feed")).is_empty());
        let before = calls(&core);
        for _ in 0..3 {
            SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("old=1")));
        }
        assert!(titles(feed.as_ref().expect("a feed")).is_empty());
        assert_eq!(calls(&core), before);
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("new=1")));
        assert_eq!(titles(feed.as_ref().expect("a feed")), ["Nordstern"]);
    }

    /// The Engine's requests go off under an open film page: its Seerr titles go, and nothing is asked with the old session.
    #[test]
    fn an_open_film_page_loses_its_seerr_titles_when_requests_go_off() {
        use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
        let core = core("off", &[200]);
        let mut all = ServerBundles::default();
        add_account(
            &mut all,
            Account::new(swiftly_jellyfin::Session {
                access_token: "t".into(),
                user_id: "1".into(),
                user_name: "tester".into(),
                server_url: "https://tv.example.de".into(),
                kind: swiftly_jellyfin::ServerKind::Swiftly,
            }),
        );
        save_bundles(&*core.secrets, &all);
        core.seerr_suffix_renew();
        let (mut feed, mut asked) = (None, Asked::default());
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("a=1")));
        assert_eq!(titles(feed.as_ref().expect("a feed")), ["Nordstern"]);
        crate::seerr_engine::refresh(&core);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while core.requests_offered() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let before = calls(&core);
        SimilarFeed::follow(&mut feed, &mut asked, &core, 1000, || Some(access("a=1")));
        assert!(feed.is_none() && asked.tmdb().is_none());
        assert_eq!(calls(&core), before);
    }

    #[test]
    fn a_library_page_adds_only_what_is_not_on_the_server_and_never_itself() {
        let card = |tmdb: i64, on_server: bool| swiftly_vm::SeerrTileCard {
            art: "tv".into(),
            tmdb,
            title: format!("Titel {tmdb}"),
            year: None,
            poster: None,
            badge: None,
            media_id: None,
            on_server,
            announcement: String::new(),
        };
        let cards = [card(1, false), card(2, true), card(3, false)];
        let ids =
            |own| -> Vec<i64> { missing_titles(&cards, own).iter().map(|c| c.tmdb).collect() };
        assert_eq!(ids(Some(3)), [1]);
        assert_eq!(ids(None), [1, 3]);
    }
}
