//! The scripted server behind `--demo home`: a `MockTransport` that answers the start page requests from generated
//! Jellyfin JSON, and a `HomeVm` over it. No network is touched.
//! l10n:demo-file (made-up demo content, never shown by the real app).

use futures_executor::ThreadPool;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_jellyfin::ServerKind;
use swiftly_library::MemoryStore;
use swiftly_net::{ErrorKind, MockTransport};
use swiftly_vm::{AccountRef, Clock, HomeIntent, HomePrefs, HomeVm, Host, Spawner, Status};

/// The address the offline state names.
pub const SERVER: &str = "tv.example.test";

/// What the scripted server does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// Answers with the catalogue (the view model has loaded when it is handed out).
    Ready,
    /// Not asked yet: the status stays `Loading`.
    Loading,
    /// Every request fails: the status ends as `Offline` with no rails.
    Offline,
    /// The server answers with nothing: ready and empty.
    Empty,
    /// Worst-case names and missing posters (`break-ui`).
    Worst,
}

struct Pool(ThreadPool);

impl Spawner for Pool {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        self.0.spawn_ok(task);
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> f64 {
        1000.0
    }
}

const TITLES: [&str; 14] = [
    "Nordlicht",
    "Sommerregen",
    "Die Brücke",
    "Der Weg zurück",
    "Stilles Wasser",
    "Letzte Ausfahrt",
    "Papierschiffe",
    "Das andere Ufer",
    "Winterlicht",
    "Halbe Wahrheit",
    "Ein ruhiger Ort",
    "Fremde Küste",
    "Goldener Herbst",
    "Nachtzug",
];

fn movie(i: usize, resume: bool) -> String {
    let name = TITLES[i % TITLES.len()];
    let user = match i % 5 {
        1 => r#""UserData":{"Played":true,"IsFavorite":true}"#.to_owned(),
        2 => r#""UserData":{"Played":true}"#.to_owned(),
        _ if resume => format!(
            r#""UserData":{{"PlaybackPositionTicks":{},"PlayedPercentage":{}.0,"Played":false}}"#,
            (i as u64 + 2) * 3_000_000_000_u64,
            20 + (i * 13) % 60
        ),
        _ => r#""UserData":{"Played":false}"#.to_owned(),
    };
    format!(
        r#"{{"Id":"m{i}","Name":"{name}","Type":"Movie","ProductionYear":{},"RunTimeTicks":54000000000,"ImageTags":{{"Primary":"p-m{i}"}},"BackdropImageTags":["b-m{i}"],{user}}}"#,
        2015 + i % 10
    )
}

fn episode(i: usize) -> String {
    format!(
        r#"{{"Id":"e{i}","Name":"Folge {i}","Type":"Episode","SeriesId":"s{i}","SeriesName":"{}","ParentIndexNumber":{},"IndexNumber":{},"RunTimeTicks":27000000000,"ImageTags":{{"Primary":"p-e{i}"}},"BackdropImageTags":["b-e{i}"],"UserData":{{"PlaybackPositionTicks":{},"PlayedPercentage":{}.0,"Played":false}}}}"#,
        TITLES[(i + 5) % TITLES.len()],
        1 + i % 3,
        2 + i,
        (i as u64 + 1) * 2_000_000_000_u64,
        15 + (i * 17) % 70
    )
}

fn series(i: usize) -> String {
    format!(
        r#"{{"Id":"s{i}","Name":"{}","Type":"Series","ProductionYear":{},"ChildCount":3,"ImageTags":{{"Primary":"p-s{i}"}},"UserData":{{"UnplayedItemCount":{},"Played":false}}}}"#,
        TITLES[(i + 7) % TITLES.len()],
        2018 + i % 6,
        1 + i % 9
    )
}

fn list(items: &[String]) -> String {
    format!(
        r#"{{"Items":[{}],"TotalRecordCount":{}}}"#,
        items.join(","),
        items.len()
    )
}

pub(crate) fn transport(scenario: Scenario) -> MockTransport {
    // The demo server's libraries are named like an English server names them; the library title shows this name.
    let (movies, shows) = (swiftly_l10n::tr("Filme"), swiftly_l10n::tr("Serien"));
    let views = format!(
        r#"{{"Items":[{{"Id":"lib-movies","Name":"{movies}","Type":"CollectionFolder","CollectionType":"movies"}},{{"Id":"lib-shows","Name":"{shows}","Type":"CollectionFolder","CollectionType":"tvshows"}}],"TotalRecordCount":2}}"#
    );
    let views = views.as_str();
    match scenario {
        Scenario::Offline => ["UserViews", "UserItems/Resume", "Shows/NextUp", "/Items"]
            .iter()
            .fold(MockTransport::new(), |m, p| {
                m.route_error(p, ErrorKind::Network { code: -1009 })
            }),
        Scenario::Empty => MockTransport::new()
            .route("UserViews", 200, views)
            .route("UserItems/Resume", 200, &list(&[]))
            .route("Shows/NextUp", 200, &list(&[]))
            .route("/Items", 200, &list(&[])),
        _ => {
            let worst = scenario == Scenario::Worst;
            let w = |j: String| {
                if worst {
                    crate::browse::worstify(&j)
                } else {
                    j
                }
            };
            let resume: Vec<String> = (0..2)
                .map(|i| movie(3 + i * 5, true))
                .chain((0..3).map(|i| episode(i + 1)))
                .chain((0..3).map(|i| movie(i * 4 + 4, true)))
                .collect();
            let next: Vec<String> = (4..9).map(episode).collect();
            let recent: Vec<String> = (0..14)
                .map(|i| {
                    if i % 4 == 3 {
                        series(i)
                    } else {
                        movie(i, false)
                    }
                })
                .collect();
            MockTransport::new()
                .route("UserViews", 200, views)
                .route("UserItems/Resume", 200, &w(list(&resume)))
                .route("Shows/NextUp", 200, &w(list(&next)))
                .route("/Items", 200, &w(list(&recent)))
        }
    }
}

/// The account the demo signs in with.
pub fn account() -> AccountRef {
    AccountRef {
        base_url: format!("https://{SERVER}"),
        user_id: "demo-user".into(),
        token: "DEMO".into(),
        server_kind: ServerKind::Jellyfin,
        device_id: "demo-device".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

/// A `HomeVm` over the scripted server. For every scenario but `Loading` the load has finished when this returns
/// (`Ready`: confirmed by the server, `Offline`: failed).
///
/// # Panics
/// If the view model cannot be built or does not settle within ten seconds.
pub fn home_vm(scenario: Scenario) -> HomeVm<crate::net::AppTransport> {
    if let Some(w) = crate::live::current() {
        let vm = HomeVm::new(
            Arc::clone(&w.core.net),
            w.core.host(),
            live_prefs(&w),
            Some(w.account.clone()),
        )
        .unwrap_or_else(|e| panic!("home vm: {e:?}"));
        vm.set_start_libraries(live_libraries(&w));
        vm.set_libraries_off(live_libraries_off(&w));
        vm.set_hidden_rails(live_hidden(&w));
        vm.set_row_order(live_order(&w));
        vm.set_downloaded(live_downloaded(&w));
        return vm;
    }
    mock_vm(transport(scenario), scenario != Scenario::Loading)
}

/// A `HomeVm` over a scripted server of the caller's (tests make the server refuse a request); the load has finished
/// when this returns.
///
/// # Panics
/// If the view model cannot be built or does not settle within ten seconds.
pub fn home_vm_over(server: MockTransport) -> HomeVm<crate::net::AppTransport> {
    mock_vm(server, true)
}

/// Like [`home_vm_over`] over a transport of the caller's (tests hold an answer back for as long as they like).
///
/// # Panics
/// If the view model cannot be built or does not settle within ten seconds.
#[cfg(test)]
pub fn home_vm_through(transport: crate::net::AppTransport) -> HomeVm<crate::net::AppTransport> {
    build_vm(transport, true)
}

fn mock_vm(server: MockTransport, load: bool) -> HomeVm<crate::net::AppTransport> {
    build_vm(crate::net::AppTransport::Mock(server), load)
}

/// The host of the scripted server: two worker threads, a fixed clock, a store in memory.
pub(crate) fn scripted_host() -> Host {
    let pool = ThreadPool::builder().pool_size(2).create();
    Host {
        spawner: Arc::new(Pool(pool.unwrap_or_else(|e| panic!("thread pool: {e}")))),
        clock: Arc::new(FixedClock),
        store: Arc::new(MemoryStore::new()),
        locale: swiftly_l10n::current_locale(),
        device_name: "Demo".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::system_zone(),
        cache: None,
    }
}

fn build_vm(transport: crate::net::AppTransport, load: bool) -> HomeVm<crate::net::AppTransport> {
    let vm = HomeVm::new(
        Arc::new(transport),
        scripted_host(),
        HomePrefs::default(),
        Some(account()),
    )
    .unwrap_or_else(|e| panic!("home vm: {e:?}"));
    if load {
        vm.send(HomeIntent::Load);
        wait_settled(&vm);
    }
    vm
}

/// Polls until the load of the vm has ended (ready, or offline).
pub fn wait_settled(vm: &HomeVm<crate::net::AppTransport>) {
    let started = Instant::now();
    loop {
        let s = vm.status();
        if matches!(s.status, Status::Ready | Status::Offline) && !s.preview && !s.refreshing {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "home vm did not settle: {s:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The finished downloads of this account, newest first (`HomeModel.downloadedJSON`): while the server does not answer they are
/// the first Start row, "Geladen" (`HomeVm::set_downloaded`). Not on a scripted run (no account store to read).
pub(crate) fn live_downloaded(w: &crate::live::Wiring) -> Vec<swiftly_model::Item> {
    let mut done: Vec<_> =
        crate::live_downloads::read_list(&crate::live_downloads::downloads_dir())
            .into_iter()
            .filter(|i| {
                i.account == w.account.key() && i.state == swiftly_downloads::DownloadState::Done
            })
            .collect();
    done.sort_by(|a, b| {
        b.recent
            .unwrap_or(b.created)
            .partial_cmp(&a.recent.unwrap_or(a.created))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    done.iter()
        .map(swiftly_downloads::DownloadItem::as_item)
        .collect()
}

/// The picture of a tile of the row "Geladen": the cover saved beside the download in `dir`, as the Downloads page shows it
/// (an episode wears its series' poster). The entries of the list carry no picture address, and without a server there is
/// nobody to ask for one. `None` without a file.
pub(crate) fn saved_cover(
    dir: &std::path::Path,
    account: &str,
    tile: &swiftly_vm::Tile,
) -> Option<swiftly_vm::ImageRef> {
    [tile.facts.series_id.as_deref(), Some(tile.id.as_str())]
        .into_iter()
        .flatten()
        .find_map(|id| {
            let path = dir.join(swiftly_downloads::DownloadItem::image_name(account, id));
            let stamp = crate::live_downloads::file_stamp(&path)?;
            let mut url = swiftly_images::Url::from_file_path(&path).ok()?;
            // Another file under the same name is another picture.
            url.set_query(Some(&format!("v={stamp}")));
            Some(swiftly_vm::ImageRef {
                address: url.into(),
                kind: swiftly_vm::ImageKind::Poster,
                wanted_width: 0,
                wanted_height: 0,
            })
        })
}

/// Everything the Start page reads from the settings, as one comparable text: when it changes while the app runs
/// (Appearance page, a setting synced from another device), Start loads again (`HomeView.task(id:)`).
pub fn live_fingerprint(w: &crate::live::Wiring) -> String {
    let p = live_prefs(w);
    format!(
        "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        p.disconnected,
        p.genre_chips,
        p.start_genres,
        live_hidden(w),
        live_order(w),
        live_libraries(w),
        live_libraries_off(w),
        // A finished download changes the "Geladen" row of the offline Start (the core is fed when the page is built).
        live_downloaded(w)
            .iter()
            .map(|i| i.id.clone())
            .collect::<Vec<_>>()
    )
}

/// The Start page settings of the stored account: genre chips and the chosen genres.
fn live_prefs(w: &crate::live::Wiring) -> HomePrefs {
    use swiftly_settings::{KeyValueStore, Value};
    let store = &w.core.settings;
    let chips = matches!(store.get("genreChips"), Some(Value::Bool(true)));
    let genres = match store.get("startGenres") {
        Some(Value::StrList(g)) => g,
        _ => Vec::new(),
    };
    HomePrefs {
        // Together by default? No: `neuGetrennt` is on by default (separate rows), as the core key says.
        disconnected: !matches!(store.get("neuGetrennt"), Some(Value::Bool(false))),
        genre_chips: chips,
        start_genres: genres,
        next_up_skip_rewatched: !matches!(
            store.get("naechsteWiederschauen"),
            Some(Value::Bool(true))
        ),
        one_row: matches!(store.get("weiterschauenEineReihe"), Some(Value::Bool(true))),
        next_up_max_days: match store.get("naechsteMaxTage") {
            Some(Value::Int(d)) => Some(d),
            _ => None,
        },
    }
}

/// The genre chips above the rails of Start (`HomeView.genreChips`): only when the Appearance page shows genres "as chips"
/// and at least one genre is chosen, and then exactly the chosen genres in their order. Without a chosen genre there is no
/// chips row (the first version asked the server for its genres and showed the first eight of them, chosen or not).
pub fn live_chips(w: &crate::live::Wiring) -> Vec<String> {
    let p = live_prefs(w);
    chips_for(&p)
}

fn chips_for(p: &HomePrefs) -> Vec<String> {
    if p.genre_chips {
        p.start_genres.clone()
    } else {
        Vec::new()
    }
}

/// The fixed rows switched off (`startAus`).
fn live_hidden(w: &crate::live::Wiring) -> Vec<String> {
    use swiftly_settings::{KeyValueStore, Value};
    match w.core.settings.get("startAus") {
        Some(Value::StrList(l)) => l,
        _ => Vec::new(),
    }
}

/// The row order of this server as the settings page reads it (`home_rows::stored_order`; empty = the basic order).
fn live_order(w: &crate::live::Wiring) -> Vec<String> {
    let server = w.core.active_entry().map_or_else(
        || w.account.base_url.clone(),
        |e| e.server_part().to_owned(),
    );
    let settings =
        swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(std::sync::Arc::<
            swiftly_settings::JsonFileStore,
        >::clone(
            &w.core.settings
        )));
    swiftly_vm::home_rows::stored_order(&settings, &server)
}

/// The libraries switched off for this server and profile (`bibliothekenAus`, synced from the other devices). The core's
/// `LibraryScope` turns the list into the Start rails and the search it leaves out.
pub(crate) fn live_libraries_off(w: &crate::live::Wiring) -> Vec<String> {
    let server = w.core.active_entry().map_or_else(
        || w.account.base_url.clone(),
        |e| e.server_part().to_owned(),
    );
    swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(std::sync::Arc::<
        swiftly_settings::JsonFileStore,
    >::clone(
        &w.core.settings
    )))
    .get_for_server_only(&swiftly_settings::keys::BIBLIOTHEKEN_AUS, &server)
}

/// The chosen libraries and collections of this server (`startBibliotheken` is stored per server as `<key>|<server>`).
fn live_libraries(w: &crate::live::Wiring) -> Vec<swiftly_library::start_libraries::StartLibrary> {
    use swiftly_settings::{KeyValueStore, Value, key::server_key};
    // Per server: the address for Jellyfin and Emby, `plex:<machine id>` for Plex (a Plex address can change).
    let suffix = w.core.active_entry().map_or_else(
        || w.account.base_url.clone(),
        |e| e.server_part().to_owned(),
    );
    let chosen = match w
        .core
        .settings
        .get(&server_key("startBibliotheken", &suffix))
    {
        Some(Value::Data(d)) => Some(d),
        _ => None,
    };
    swiftly_library::start_libraries::StartLibraries::read(chosen.as_deref())
}

#[cfg(test)]
mod saved_cover_tests {
    use super::*;
    use crate::hub::{ImageHub, RemoteSlot};
    use swiftly_downloads::DownloadItem;
    use swiftly_images::{Device, ImageLoader, Priority};
    use swiftly_vm::{ImageRef, Tile, TileFacts};

    fn png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 8, 12);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().expect("header");
        w.write_image_data(&[200u8; 8 * 12 * 4]).expect("data");
        drop(w);
        out
    }

    fn tile(id: &str, series: Option<&str>) -> Tile {
        Tile {
            id: id.into(),
            row_key: id.into(),
            title: id.into(),
            subtitle: None,
            progress: None,
            image: None,
            badges: Vec::new(),
            remaining: None,
            facts: TileFacts {
                series_id: series.map(str::to_owned),
                ..TileFacts::default()
            },
        }
    }

    /// F-329: without a server the tiles of "Geladen" show the covers saved beside the downloads, read from the disk alone.
    #[test]
    fn the_downloaded_row_shows_the_saved_covers_without_a_server() {
        let dir = crate::testdir::TestDir::new("swiftly-start-covers");
        let outside = crate::testdir::TestDir::new("swiftly-start-outside");
        for id in ["f1", "s1", "e1"] {
            std::fs::write(dir.join(DownloadItem::image_name("acc", id)), png()).expect("cover");
        }
        std::fs::write(outside.join("x.jpg"), png()).expect("picture");
        let film = saved_cover(&dir, "acc", &tile("f1", None)).expect("the film's cover");
        let episode = saved_cover(&dir, "acc", &tile("e1", Some("s1"))).expect("a cover");
        assert!(
            episode
                .address
                .contains(&DownloadItem::image_name("acc", "s1")),
            "an episode wears its series' poster"
        );
        assert!(saved_cover(&dir, "acc", &tile("f2", None)).is_none());

        // Every request fails, as without a server.
        let net = crate::net::SavedPictures {
            net: Arc::new(crate::net::AppTransport::Mock(transport(Scenario::Offline))),
            dir: dir.to_path_buf(),
        };
        let cx = swiftly_ui::Cx::deterministic();
        let hub = ImageHub::new(
            Box::new(ImageLoader::new(Arc::new(net), None, Device::Mac)),
            &cx,
            1.0,
            Device::Mac,
        );
        let stray = ImageRef {
            address: swiftly_images::Url::from_file_path(outside.join("x.jpg"))
                .expect("address")
                .into(),
            ..film.clone()
        };
        let slot = |i: &ImageRef| hub.slot(Some(i), 80.0, 120.0, Priority::Visible);
        for image in [&film, &episode, &stray] {
            let _ = slot(image);
        }
        hub.settle(0.0);
        assert!(matches!(slot(&film), RemoteSlot::Ready { .. }));
        assert!(matches!(slot(&episode), RemoteSlot::Ready { .. }));
        assert_eq!(slot(&stray), RemoteSlot::Failed, "only the covers' folder");
    }
}

#[cfg(test)]
mod chips_tests {
    use super::*;

    fn prefs(chips: bool, genres: &[&str]) -> HomePrefs {
        HomePrefs {
            disconnected: true,
            genre_chips: chips,
            start_genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            ..HomePrefs::default()
        }
    }

    #[test]
    fn chips_show_only_the_chosen_genres_and_only_in_chip_mode() {
        // Nothing chosen: no chips, whatever the mode (the server's own genre list never shows up on its own).
        assert!(chips_for(&prefs(true, &[])).is_empty());
        assert!(chips_for(&prefs(false, &[])).is_empty());
        // Rows mode: the genres are rails, not chips.
        assert!(chips_for(&prefs(false, &["Drama"])).is_empty());
        // Chip mode: the chosen ones in their order.
        assert_eq!(
            chips_for(&prefs(true, &["Krimi", "Drama"])),
            ["Krimi", "Drama"]
        );
    }
}
