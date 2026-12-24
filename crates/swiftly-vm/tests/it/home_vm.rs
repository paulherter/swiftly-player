//! The home view model against a scripted server: cold load, preview then network, account
//! switch in the middle of a load, offline fallback, the 30 s refresh rule, and `changed`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use common::{Net, account, rig, until};
use swiftly_library::{HomeStore, MemoryStore};
use swiftly_vm::{Badge, FailKind, HomeIntent, HomeVm, ImageKind, Load, RailKind, Status, part};

const REFUSED: &str = "Das Entfernen hat nicht geklappt.";

fn continue_ids(vm: &HomeVm<Net>) -> Vec<String> {
    vm.rails()
        .rails
        .iter()
        .find(|r| r.kind == RailKind::ContinueWatching)
        .map(|r| r.ids.clone())
        .unwrap_or_default()
}

fn remove(id: &str) -> HomeIntent {
    HomeIntent::RemoveFromContinue { item_id: id.into() }
}

fn titles(vm: &HomeVm<Net>) -> Vec<String> {
    vm.rails().rails.iter().map(|r| r.title.clone()).collect()
}

fn tile_titles(vm: &HomeVm<Net>) -> Vec<String> {
    vm.rails()
        .rails
        .iter()
        .flat_map(|r| r.tiles.iter().map(|t| t.title.clone()))
        .collect()
}

#[test]
fn cold_load_fills_the_rails_with_display_ready_tiles() {
    let rig = rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    assert_eq!(vm.status().status, Status::Loading);
    assert!(vm.rails().rails.is_empty());

    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);

    assert_eq!(
        titles(vm),
        ["Weiterschauen", "Nächste Folge", "Zuletzt hinzugefügt"]
    );
    let rails = vm.rails();
    let resume = &rails.rails[0];
    assert_eq!(
        (resume.id.as_str(), resume.kind),
        ("weiterschauen", RailKind::ContinueWatching)
    );
    assert_eq!(resume.title_key, "Weiterschauen");
    assert_eq!(resume.ids, ["r1", "e1", "r2", "r3"]);
    // A movie in continue watching: year line, progress, backdrop.
    let movie = &resume.tiles[0];
    assert_eq!(
        (movie.title.as_str(), movie.subtitle.as_deref()),
        ("Der Weg zurück", Some("2019"))
    );
    assert!((movie.progress.unwrap() - 0.4).abs() < 1e-6);
    let image = movie.image.as_ref().unwrap();
    assert_eq!(image.kind, ImageKind::Backdrop);
    assert!(image.address.contains("/Items/r1/Images/Backdrop?tag=b-r1"));
    assert_eq!((image.wanted_width, image.wanted_height), (640, 360));
    // An episode: series name and "S1 · F3".
    let episode = &resume.tiles[1];
    assert_eq!(
        (episode.title.as_str(), episode.subtitle.as_deref()),
        ("Dark Matter", Some("S1 · F3"))
    );
    // The continue-watching line with the time left (`continueWatchingRow`).
    assert_eq!(movie.remaining.as_deref(), Some("2019 · noch 54 Min."));
    assert_eq!(episode.remaining.as_deref(), Some("S1 · F3 · noch 34 Min."));
    // What continue watching has is not repeated in next up.
    assert_eq!(rails.rails[1].ids, ["e3", "e4", "e5"]);
    // The shared new-additions row, with marks.
    let recent = &rails.rails[2];
    assert_eq!(recent.kind, RailKind::NewArrivals);
    assert_eq!(recent.ids.len(), 12);
    assert_eq!(recent.ids[..3], ["m1", "m2", "m3"]);
    let seen = recent.tiles.iter().find(|t| t.id == "m2").unwrap();
    assert_eq!(seen.badges, [Badge::Watched, Badge::Favorite]);
    assert_eq!(seen.image.as_ref().unwrap().kind, ImageKind::Poster);

    // The page of this account is remembered for the next launch. The snapshot goes to the store after the page is
    // published (outside the lock), so wait for it.
    until(vm, "snapshot stored", |_| {
        HomeStore::load(&*rig.store, &account("TOKEN-A").key()).is_some()
    });
    // The token travels in the header, never in the query of a data request.
    for request in rig.net.seen.lock().unwrap().iter() {
        let header = request.header("Authorization").unwrap();
        assert!(header.contains("Token=\"TOKEN-A\""));
        assert!(!request.url.as_str().contains("TOKEN-A"), "{}", request.url);
    }
}

#[test]
fn the_text_follows_the_locale() {
    let rig = rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "en",
        Some("TOKEN-A"),
    );
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "ready", common::ready);
    assert_eq!(titles(&rig.vm)[0], "Continue watching");
    assert_eq!(rig.vm.rails().rails[0].title_key, "Weiterschauen");
}

#[test]
fn the_stored_preview_shows_first_then_the_network_takes_over() {
    let store = Arc::new(MemoryStore::new());
    let first = rig(Net::new(true), store.clone(), "de", Some("TOKEN-A"));
    first.vm.send(HomeIntent::Load);
    until(&first.vm, "first ready", common::ready);
    let remembered = tile_titles(&first.vm);
    // "Ready" is published just before the preview is written: the next launch comes after the write.
    until(&first.vm, "the stored preview", |_| {
        HomeStore::load(&*store, &account("TOKEN-A").key()).is_some()
    });

    // Next launch: the server is slow (gate closed).
    let net = Net::new(false);
    let second = rig(net.clone(), store, "de", Some("TOKEN-A"));
    let seen = second.vm.version();
    second.vm.send(HomeIntent::Load);
    until(&second.vm, "preview", |vm| {
        vm.status().preview && !vm.rails().rails.is_empty()
    });
    let status = second.vm.status();
    assert_eq!((status.status, status.preview), (Status::Loading, true));
    assert_eq!(tile_titles(&second.vm), remembered);
    let change = futures_executor::block_on(second.vm.changed(seen));
    assert_eq!(change.parts, part::RAILS | part::STATUS);

    net.gate.open();
    until(&second.vm, "network", common::ready);
    assert!(!second.vm.status().preview);
}

#[test]
fn an_account_switch_in_the_middle_of_a_load_shows_only_the_new_account() {
    let net = Net::new(false);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "requests in flight", |_| net.requests() > 0);

    vm.send(HomeIntent::AccountSwitched {
        account: Some(account("TOKEN-B")),
    });
    assert!(vm.rails().rails.is_empty(), "the page is empty at once");
    assert_eq!(vm.status().status, Status::Loading);

    net.gate.open();
    until(vm, "ready", common::ready);
    // The second account has two titles: its started one stays a personal row, the new one is the small-library row.
    assert_eq!(titles(vm), ["Weiterschauen", "Deine Filme"]);
    assert_eq!(tile_titles(vm), ["Zweiter Film", "Neues Konto"]);
    // Nothing of the first account was stored for the second.
    assert!(HomeStore::load(&*rig.store, &account("TOKEN-A").key()).is_none());
    assert!(HomeStore::load(&*rig.store, &account("TOKEN-B").key()).is_some());

    // The aborted run was ended: the refresh rule works again.
    let before = net.requests();
    rig.clock.set(1031.0);
    vm.send(HomeIntent::Refresh);
    until(vm, "reload", |_| net.requests() > before);

    // Signed out: nothing to show.
    vm.send(HomeIntent::AccountSwitched { account: None });
    assert_eq!(vm.status().status, Status::SignedOut);
    assert!(vm.rails().rails.is_empty());
}

#[test]
fn offline_the_preview_stays_and_the_status_says_so() {
    let store = Arc::new(MemoryStore::new());
    let first = rig(Net::new(true), store.clone(), "de", Some("TOKEN-A"));
    first.vm.send(HomeIntent::Load);
    until(&first.vm, "ready", common::ready);
    let remembered = titles(&first.vm);
    // The snapshot goes to the store after the page is published: the second launch reads it only once it is there
    // (2 of 20 runs started too early and found no old page).
    until(&first.vm, "snapshot stored", |_| {
        HomeStore::load(&*store, &account("TOKEN-A").key()).is_some()
    });

    let net = Net::new(true);
    net.offline.store(true, Ordering::SeqCst);
    let second = rig(net.clone(), store, "de", Some("TOKEN-A"));
    second.vm.send(HomeIntent::Load);
    until(&second.vm, "offline", |vm| {
        vm.status().status == Status::Offline
    });
    assert_eq!(titles(&second.vm), remembered);
    assert!(second.vm.status().preview, "what is shown is the old state");

    // Without a stored page: offline and empty.
    let bare = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    bare.vm.send(HomeIntent::Load);
    until(&bare.vm, "offline", |vm| {
        vm.status().status == Status::Offline
    });
    assert!(bare.vm.rails().rails.is_empty());
}

#[test]
fn refresh_reloads_only_after_thirty_seconds() {
    /// The request count once the page has stopped asking (the collections are asked for after the rows are up).
    fn settled(net: &Net) -> usize {
        let mut last = net.requests();
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let now = net.requests();
            if now == last {
                return now;
            }
            last = now;
        }
    }
    let net = Net::new(true);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let loaded = settled(&net);

    rig.clock.set(1029.9);
    vm.send(HomeIntent::Refresh);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(net.requests(), loaded, "29.9 s: still fresh");

    rig.clock.set(1030.0);
    vm.send(HomeIntent::Refresh);
    until(vm, "reload", |_| net.requests() > loaded);
    until(vm, "ready again", common::ready);
    let reloaded = settled(&net);

    // `Load` (pull to refresh) is not bound by the rule.
    vm.send(HomeIntent::Load);
    until(vm, "forced reload", |_| net.requests() > reloaded);
}

#[test]
fn the_window_grows_when_a_rail_is_visible() {
    let net = Net::new(true);
    net.many.store(true, Ordering::SeqCst);
    let rig = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let rails = vm.rails();
    let recent = rails.rails.iter().find(|r| r.id == "neuzugaenge").unwrap();
    assert_eq!(
        (recent.count, recent.ids.len(), recent.tiles.len()),
        (24, 24, 12)
    );

    let seen = vm.version();
    vm.send(HomeIntent::Visible {
        rail: "neuzugaenge".into(),
    });
    let change = futures_executor::block_on(vm.changed(seen));
    assert_eq!(change.parts, part::RAILS, "only the rails part moved");
    let rails = vm.rails();
    let grown = rails.rails.iter().find(|r| r.id == "neuzugaenge").unwrap();
    assert_eq!(grown.tiles.len(), 24);
    // Beyond the window, on demand.
    let tail = vm.tiles("neuzugaenge", 20, 10);
    assert_eq!(tail.len(), 4);
    assert_eq!(tail[0].id, recent.ids[20]);
}

#[test]
fn changed_coalesces_and_a_dropped_future_unparks() {
    let rig = rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    // Newer than 0 at once.
    assert!(futures_executor::block_on(vm.changed(0)).version > 0);
    // Not newer: parked.
    let now = vm.version();
    let mut parked = Box::pin(vm.changed(now));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(matches!(parked.as_mut().poll(&mut cx), Poll::Pending));
    assert_eq!(vm.waiters(), 1);
    // Several changes while parked: one answer.
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let Poll::Ready(change) = parked.as_mut().poll(&mut cx) else {
        panic!("woken by the load");
    };
    assert_eq!(change.version, vm.version());
    assert_eq!(change.parts, part::RAILS | part::STATUS);
    drop(parked);
    let mut again = Box::pin(vm.changed(vm.version()));
    assert!(matches!(again.as_mut().poll(&mut cx), Poll::Pending));
    assert_eq!(vm.waiters(), 1);
    drop(again);
    assert_eq!(vm.waiters(), 0);
}

/// F4 (dossier 16, `b2db80d5`): a host callback must never run under a lock the UI thread can wait
/// for. The host store blocks its `write`; while it blocks, `rails()` and `status()` (what the main
/// thread reads) must still answer.
#[test]
fn a_blocked_host_store_write_does_not_block_the_readers() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;
    use swiftly_library::Store;

    struct Blocking {
        inner: MemoryStore,
        writing: AtomicBool,
        release: AtomicBool,
    }
    impl Store for Blocking {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            self.inner.read(name)
        }
        fn write(&self, name: &str, data: &[u8]) {
            self.writing.store(true, Ordering::SeqCst);
            let until = Instant::now() + Duration::from_secs(10);
            while !self.release.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(2));
            }
            self.inner.write(name, data);
        }
        fn remove(&self, name: &str) {
            self.inner.remove(name);
        }
    }

    let store = Arc::new(Blocking {
        inner: MemoryStore::new(),
        writing: AtomicBool::new(false),
        release: AtomicBool::new(false),
    });
    let host = swiftly_vm::Host {
        spawner: Arc::new(common::Pool(common::pool())),
        clock: common::Manual::at(1000.0),
        store: store.clone(),
        locale: swiftly_l10n::Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        zone: swiftly_vm::utc_zone(),
        cache: None,
    };
    let vm = HomeVm::new(
        Net::new(true),
        host,
        swiftly_vm::HomePrefs::default(),
        Some(account("TOKEN-A")),
    )
    .unwrap();
    vm.send(HomeIntent::Load);
    let start = Instant::now();
    while !store.writing.load(Ordering::SeqCst) {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "the store was never written"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    // The write is blocked now: the readers answer from another thread within a second.
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = vm.clone();
    std::thread::spawn(move || {
        let _ = reader.rails();
        let _ = reader.status();
        let _ = reader.version();
        let _ = tx.send(());
    });
    let answered = rx.recv_timeout(Duration::from_secs(2)).is_ok();
    store.release.store(true, Ordering::SeqCst);
    assert!(
        answered,
        "rails()/status() waited for the host's blocked store write"
    );
}

#[test]
fn chosen_libraries_are_rails_after_the_fixed_ones_and_default_prefs_have_none() {
    use swiftly_library::start_libraries::StartLibrary;
    let rig = common::rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.set_start_libraries(vec![StartLibrary::new("lib-1", "", false)]);
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let rails = vm.rails();
    // The fixed rows first, then the chosen library, titled with its current server name (only the id is stored); it reuses the genre kind.
    assert_eq!(
        rails
            .rails
            .iter()
            .map(|r| r.title.as_str())
            .collect::<Vec<_>>(),
        [
            "Weiterschauen",
            "Nächste Folge",
            "Zuletzt hinzugefügt",
            "Filme aktuell"
        ]
    );
    let lib = rails.rails.last().unwrap();
    assert!(lib.is_library() && !lib.is_genre());
    assert_eq!(
        (lib.id.as_str(), lib.kind),
        ("library:lib-1", RailKind::Genre)
    );
    assert!(!lib.ids.is_empty());
    // The library was asked for by its id.
    assert!(
        rig.net
            .seen
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.url.as_str().contains("ParentId=lib-1"))
    );
}

#[test]
fn one_stored_order_places_fixed_and_library_rows_together() {
    use swiftly_library::start_libraries::StartLibrary;
    let rig = common::rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.set_start_libraries(vec![StartLibrary::new("lib-1", "", false)]);
    vm.set_row_order(vec![
        "library:lib-1".into(),
        "neuzugaenge".into(),
        "library:unknown".into(),
    ]);
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let titles = |vm: &swiftly_vm::HomeVm<_>| {
        vm.rails()
            .rails
            .iter()
            .map(|r| r.title.clone())
            .collect::<Vec<_>>()
    };
    // Library first, then the new-arrivals row, the rest of the fixed rows after (healed list).
    assert_eq!(
        titles(vm),
        [
            "Filme aktuell",
            "Zuletzt hinzugefügt",
            "Weiterschauen",
            "Nächste Folge"
        ]
    );
    // Moving it back at runtime republishes at once; an empty order is the old default.
    vm.set_row_order(Vec::new());
    assert_eq!(
        titles(vm),
        [
            "Weiterschauen",
            "Nächste Folge",
            "Zuletzt hinzugefügt",
            "Filme aktuell"
        ]
    );
}

#[test]
fn a_failed_load_names_its_kind_and_unreachable_stays_offline() {
    let cases = [
        (500, "{}", Load::Failed(FailKind::Server)),
        (401, "{}", Load::Failed(FailKind::Denied)),
        (200, "not json", Load::Failed(FailKind::Unreadable)),
    ];
    for (status, body, expected) in cases {
        let net = Net::new(true);
        *net.force.lock().unwrap() = Some((status, body.to_owned()));
        let rig = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
        rig.vm.send(HomeIntent::Load);
        until(&rig.vm, "failed", |vm| {
            vm.status().status == Status::Offline
        });
        assert_eq!(rig.vm.load(), expected, "status {status}");
    }
    let net = Net::new(true);
    net.offline.store(true, Ordering::SeqCst);
    let rig = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "offline", |vm| {
        vm.status().status == Status::Offline
    });
    assert_eq!(rig.vm.load(), Load::Offline);
}

/// Line 7 / Continue watching: a title watched to its end leaves the rail when the page is pulled
/// to refresh, and an account that has nothing started shows no "Weiterschauen" rail at all.
#[test]
fn continue_watching_drops_a_finished_title_on_refresh() {
    let net = Net::new(true);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    assert_eq!(vm.rails().rails[0].ids, ["r1", "e1", "r2", "r3"]);
    net.r1_finished.store(true, Ordering::SeqCst);
    let before = net.requests();
    vm.send(HomeIntent::Load);
    until(vm, "reloaded", |_| net.requests() > before);
    until(vm, "ready again", common::ready);
    let rails = vm.rails();
    let resume = rails
        .rails
        .iter()
        .find(|r| r.kind == RailKind::ContinueWatching)
        .unwrap();
    assert_eq!(
        resume.ids,
        ["e1", "r2", "r3"],
        "the finished film is still on the rail"
    );
    assert_eq!(resume.tiles.len(), 3);
}

#[test]
fn a_failed_home_names_why_for_its_error_text() {
    use swiftly_vm::{FailKind, LoadFailure};
    let (t, x) = LoadFailure::Offline.copy("nas.local");
    assert_eq!(t, "Server ist abgetaucht");
    assert_eq!(
        x,
        "nas.local antwortet nicht. Läuft er noch, oder hängt das WLAN?"
    );
    assert_eq!(
        LoadFailure::Failed(FailKind::Denied).copy("x").0,
        "Anmeldung abgelehnt"
    );
    assert_eq!(
        LoadFailure::Failed(FailKind::Unreadable).copy("x").0,
        "Antwort unlesbar"
    );
}

/// A child outside its hours: Home says why in our own words, in the language of the app. The server's text is English and
/// never shown; for a reason we do not know the words stay neutral. Never the sign-in.
#[test]
fn a_403_says_why_in_our_own_words_and_never_asks_to_sign_in_again() {
    use swiftly_vm::{FailKind, LoadFailure};
    let forbidden = LoadFailure::Failed(FailKind::Forbidden);
    let neutral = ["Das hat nicht geklappt.", "That didn\u{2019}t work."];
    let words = |language: &str| {
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(language)));
        let copy = forbidden.copy("nas.local");
        swiftly_l10n::set_thread_locale(None);
        copy
    };
    for (body, text) in [
        (
            "User is not allowed access at this time.",
            [
                "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.",
                "You\u{2019}re not allowed to use Swiftly at this time.",
            ],
        ),
        (
            "User is not allowed access from this device.",
            [
                "Von diesem Gerät aus darfst du dich nicht anmelden.",
                "You\u{2019}re not allowed to sign in from this device.",
            ],
        ),
        (
            "User is at their maximum number of sessions.",
            [
                "Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist.",
                "You\u{2019}re already signed in on as many devices as allowed.",
            ],
        ),
        // The same three reasons as the Engine's own `/api` sends them.
        (
            r#"{"code":"forbidden","message":"Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.","requestId":"r"}"#,
            [
                "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.",
                "You\u{2019}re not allowed to use Swiftly at this time.",
            ],
        ),
        (
            r#"{"code":"forbidden","message":"Von diesem Gerät aus darfst du dich nicht anmelden.","requestId":"r"}"#,
            [
                "Von diesem Gerät aus darfst du dich nicht anmelden.",
                "You\u{2019}re not allowed to sign in from this device.",
            ],
        ),
        (
            r#"{"code":"forbidden","message":"Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist.","requestId":"r"}"#,
            [
                "Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist.",
                "You\u{2019}re already signed in on as many devices as allowed.",
            ],
        ),
        ("No access for you today.", neutral),
        (r#"{"message":"No access for you today."}"#, neutral),
        ("", neutral),
        ("{}", neutral),
    ] {
        let net = Net::new(true);
        *net.force.lock().unwrap() = Some((403, body.to_owned()));
        let rig = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
        rig.vm.send(HomeIntent::Load);
        until(&rig.vm, "failed", |vm| {
            vm.status().status == Status::Offline
        });
        assert_eq!(rig.vm.load(), Load::Failed(FailKind::Forbidden), "{body}");
        // The last 403 is one note for the process, and another test's 403 may land in between: then ask again.
        let expected = ("Nicht verfügbar", text[0].to_owned());
        let english = ("Not available", text[1].to_owned());
        for _ in 0..3 {
            if words("de") == expected && words("en") == english {
                break;
            }
            let version = rig.vm.status().version;
            rig.vm.send(HomeIntent::Load);
            until(&rig.vm, "failed again", |vm| {
                vm.status().version > version && vm.status().status == Status::Offline
            });
        }
        assert_eq!(words("de"), expected, "{body}");
        assert_eq!(words("en"), english, "{body}");
    }
}

const OUTSIDE_HOURS: &str = "User is not allowed access at this time.";

/// A store with the page of an earlier start in it, and that page's titles.
fn remembered() -> (Arc<MemoryStore>, Vec<String>) {
    let store = Arc::new(MemoryStore::new());
    let first = rig(Net::new(true), store.clone(), "de", Some("TOKEN-A"));
    first.vm.send(HomeIntent::Load);
    until(&first.vm, "ready", common::ready);
    until(&first.vm, "snapshot stored", |_| {
        HomeStore::load(&*store, &account("TOKEN-A").key()).is_some()
    });
    (store, titles(&first.vm))
}

fn status_is(vm: &HomeVm<Net>, status: Status) {
    until(vm, "status", |vm| {
        vm.status().status == status && !vm.status().refreshing
    });
}

/// F-211: the server refuses the account (a child outside its hours) and there is a remembered page. The page then says why,
/// as without one: no rows, not even the downloads, or the hosts show the old page without a word. The account stays, the
/// remembered page is kept, and the rows are back once the server lets it in.
#[test]
fn a_refused_account_sees_why_and_not_the_remembered_page() {
    for body in [OUTSIDE_HOURS, "account locked"] {
        let (store, before) = remembered();
        let net = Net::new(false);
        *net.force.lock().unwrap() = Some((403, body.into()));
        let rig = rig(net.clone(), store.clone(), "de", Some("TOKEN-A"));
        let vm = &rig.vm;
        vm.set_downloaded(vec![swiftly_model::Item {
            id: "d1".into(),
            ..Default::default()
        }]);
        vm.send(HomeIntent::Load);
        until(vm, "preview", |vm| vm.status().preview);
        assert_eq!(titles(vm), before, "until the server has answered");
        net.gate.open();
        status_is(vm, Status::Offline);
        assert_eq!(vm.load(), Load::Failed(FailKind::Forbidden));
        assert!(vm.rails().rails.is_empty(), "{:?}", titles(vm));
        assert!(vm.launch_pictures(3).is_empty());
        assert!(HomeStore::load(&*store, &account("TOKEN-A").key()).is_some());

        // Asking again does not bring the old rows back while it runs.
        net.gate.close();
        let asked = net.requests();
        vm.send(HomeIntent::Load);
        until(vm, "asked again", |_| net.requests() > asked);
        assert_eq!(vm.status().status, Status::Loading);
        assert!(vm.rails().rails.is_empty());
        *net.force.lock().unwrap() = None;
        net.gate.open();
        until(vm, "refused once more", |vm| {
            vm.status().status != Status::Loading
        });
        vm.send(HomeIntent::Load);
        status_is(vm, Status::Ready);
        assert_eq!(titles(vm), before);
    }
}

/// F-211: only a server that refuses the page takes it away. A 403 on one request, or on one while the other got no real
/// answer, leaves the rows.
#[test]
fn a_single_403_or_a_short_outage_leaves_the_rows() {
    let refuse = |end: &'static str| (end, 403, OUTSIDE_HOURS.to_owned());
    let broken = |end: &'static str| (end, 502, String::new());
    let cases = [
        (vec![refuse("/Resume")], Status::Ready),
        (vec![refuse("/NextUp")], Status::Ready),
        (vec![refuse("/Resume"), refuse("/NextUp")], Status::Ready),
        (vec![refuse("/Latest"), refuse("/Views")], Status::Ready),
        (
            vec![
                refuse("/Resume"),
                broken("/NextUp"),
                broken("/Items"),
                broken("/Latest"),
            ],
            Status::Offline,
        ),
    ];
    for (paths, status) in cases {
        let (store, before) = remembered();
        let net = Net::new(true);
        let said = format!("{paths:?}");
        *net.force_path.lock().unwrap() = paths;
        let rig = rig(net, store, "de", Some("TOKEN-A"));
        rig.vm.send(HomeIntent::Load);
        until(&rig.vm, "settled", |vm| {
            vm.status().status != Status::Loading && !vm.status().refreshing
        });
        assert_eq!(rig.vm.status().status, status, "{said}");
        assert_eq!(titles(&rig.vm), before, "{said}");
        if status == Status::Offline {
            assert_eq!(rig.vm.load(), Load::Failed(FailKind::Server), "{said}");
        }
    }
}

/// A21: in an English app the whole-page error is English (1.1.1 on Windows showed "Server ist abgetaucht").
#[test]
fn the_home_error_text_follows_the_app_language() {
    use swiftly_vm::{FailKind, LoadFailure};
    swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse("en")));
    let (t, x) = LoadFailure::Offline.copy("nas.local");
    let denied = LoadFailure::Failed(FailKind::Denied).copy("nas.local");
    swiftly_l10n::set_thread_locale(None);
    assert_eq!(t, "The server went dark");
    assert_eq!(
        x,
        "nas.local isn\u{2019}t answering. Is it still running, or is the Wi-Fi stuck?"
    );
    assert_eq!(denied.0, "Sign-in refused");
    assert!(
        denied.1.starts_with("nas.local refused the sign-in"),
        "{}",
        denied.1
    );
}

/// "Remove from Continue Watching": the title is gone from the rails part in the very call that sends the intent,
/// before the request is even answered; a success changes nothing more.
#[test]
fn removing_from_continue_is_gone_at_once_and_a_success_changes_nothing_more() {
    let net = Net::new(true);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    assert_eq!(continue_ids(vm), ["r1", "e1", "r2", "r3"]);

    // The server is slow: the request stays out while the page already shows the change.
    net.gate.close();
    let seen = vm.version();
    vm.send(remove("r1"));
    assert_eq!(
        continue_ids(vm),
        ["e1", "r2", "r3"],
        "gone in the first frame, no round trip"
    );
    let change = futures_executor::block_on(vm.changed(seen));
    assert_eq!(change.parts, part::RAILS, "one update, rails only");
    assert_eq!(vm.rails().rails[0].tiles.len(), 3);
    until(vm, "request out", |_| net.user_data_posts("r1") == 1);
    assert_eq!(continue_ids(vm), ["e1", "r2", "r3"]);

    net.gate.open();
    until(vm, "server knows", |_| {
        net.r1_removed.load(Ordering::SeqCst)
    });
    // A load after the confirmation shows what the server says: still without it, no hint.
    vm.send(HomeIntent::Load);
    until(vm, "ready again", common::ready);
    assert_eq!(continue_ids(vm), ["e1", "r2", "r3"]);
    assert_eq!(vm.notice().message, None);
    assert_eq!(net.user_data_posts("r1"), 1);
}

#[test]
fn a_refused_removal_puts_the_title_back_in_place_with_one_hint_in_the_same_update() {
    let net = Net::new(true);
    net.refuse_user_data.store(true, Ordering::SeqCst);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    assert_eq!(vm.notice().message, None);

    // e1 sits at index 1: it must come back there, not first or last by accident.
    net.gate.close();
    vm.send(remove("e1"));
    assert_eq!(continue_ids(vm), ["r1", "r2", "r3"]);
    let seen = vm.version();
    net.gate.open();
    until(vm, "hint", |vm| vm.notice().message.is_some());
    assert_eq!(
        continue_ids(vm),
        ["r1", "e1", "r2", "r3"],
        "back at its old place"
    );
    let notice = vm.notice();
    assert_eq!(notice.message.as_deref(), Some(REFUSED));
    assert_eq!(notice.seq, 1);
    // The rails and the hint arrived in one update: no frame shows the title back without the hint or the reverse.
    assert_eq!(vm.rails().version, notice.version);
    let change = futures_executor::block_on(vm.changed(seen));
    assert_eq!(change.parts, part::RAILS | part::NOTICE);

    // The host shows it once and dismisses it; a second refusal is a new hint.
    vm.send(HomeIntent::DismissNotice);
    assert_eq!(vm.notice().message, None);
    vm.send(remove("r1"));
    until(vm, "second hint", |vm| vm.notice().message.is_some());
    assert_eq!(vm.notice().seq, 2);
    assert_eq!(continue_ids(vm), ["r1", "e1", "r2", "r3"]);
    assert_eq!(net.user_data_posts("r1"), 1);
}

#[test]
fn a_second_remove_of_the_same_title_sends_no_second_request() {
    let net = Net::new(true);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    net.gate.close();
    vm.send(remove("r1"));
    let version = vm.version();
    vm.send(remove("r1"));
    vm.send(remove("not-on-the-page"));
    assert_eq!(vm.version(), version, "the second tap changes nothing");
    assert_eq!(continue_ids(vm), ["e1", "r2", "r3"]);
    until(vm, "request out", |_| net.user_data_posts("r1") == 1);
    net.gate.open();
    until(vm, "server knows", |_| {
        net.r1_removed.load(Ordering::SeqCst)
    });
    // The title is gone for good: asking again is still nothing.
    vm.send(remove("r1"));
    assert_eq!(net.user_data_posts("r1"), 1);
}

/// A reload whose answer was fetched before the server knew about the removal lands while the request is out: it must
/// not bring the title back, and a refusal afterwards still restores it.
#[test]
fn a_refresh_that_lands_while_the_removal_is_out_does_not_bring_the_title_back() {
    let net = Net::new(true);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);

    net.gate.close();
    let before = net.requests();
    vm.send(HomeIntent::Load);
    until(vm, "refresh requests out", |_| net.requests() >= before + 3);
    vm.send(remove("r1"));
    assert_eq!(continue_ids(vm), ["e1", "r2", "r3"]);
    until(vm, "removal out", |_| net.user_data_posts("r1") == 1);

    net.gate.open();
    until(vm, "refresh landed", common::ready);
    assert_eq!(
        continue_ids(vm),
        ["e1", "r2", "r3"],
        "the stale answer still had it"
    );
    until(vm, "server knows", |_| {
        net.r1_removed.load(Ordering::SeqCst)
    });
    vm.send(HomeIntent::Load);
    until(vm, "ready again", common::ready);
    assert_eq!(continue_ids(vm), ["e1", "r2", "r3"]);
    assert_eq!(vm.notice().message, None);
}

#[test]
fn a_refusal_after_a_refresh_landed_still_restores_the_title() {
    let net = Net::new(true);
    net.refuse_user_data.store(true, Ordering::SeqCst);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);

    net.gate.close();
    let before = net.requests();
    vm.send(HomeIntent::Load);
    until(vm, "refresh requests out", |_| net.requests() >= before + 3);
    vm.send(remove("r1"));
    until(vm, "removal out", |_| net.user_data_posts("r1") == 1);
    net.gate.open();
    until(vm, "hint", |vm| vm.notice().message.is_some());
    until(vm, "ready", common::ready);
    assert_eq!(
        continue_ids(vm),
        ["r1", "e1", "r2", "r3"],
        "the refusal wins over the refresh"
    );
}

#[test]
fn an_answer_for_an_account_that_was_switched_away_is_dropped() {
    let net = Net::new(true);
    net.refuse_user_data.store(true, Ordering::SeqCst);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    net.gate.close();
    vm.send(remove("r1"));
    until(vm, "removal out", |_| net.user_data_posts("r1") == 1);
    vm.send(HomeIntent::AccountSwitched {
        account: Some(account("TOKEN-B")),
    });
    net.gate.open();
    until(vm, "ready", common::ready);
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(
        vm.notice().message,
        None,
        "the other account's page gets no hint"
    );
    assert_eq!(tile_titles(vm), ["Zweiter Film", "Neues Konto"]);
}

#[test]
fn the_hint_follows_the_language() {
    let net = Net::new(true);
    net.refuse_user_data.store(true, Ordering::SeqCst);
    let rig = rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "en",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    vm.send(remove("r1"));
    until(vm, "hint", |vm| vm.notice().message.is_some());
    assert_eq!(vm.notice().message.as_deref(), Some("Couldn't remove it."));
}

/// The very first "next episode" request of a freshly built model carries the stored options: the
/// host hands them over with the model, so no earlier request can go out without them.
#[test]
fn the_first_next_up_request_carries_the_stored_settings() {
    let net = Net::new(true);
    let prefs = swiftly_vm::HomePrefs {
        next_up_skip_rewatched: true,
        next_up_max_days: Some(7),
        ..swiftly_vm::HomePrefs::default()
    };
    let rig = common::rig_with(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
        prefs,
    );
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "ready", common::ready);
    let seen = net.seen.lock().unwrap();
    let next_up: Vec<String> = seen
        .iter()
        .map(|r| r.url.to_string())
        .filter(|u| u.contains("/Shows/NextUp"))
        .collect();
    assert!(!next_up.is_empty(), "no next-up request");
    for url in &next_up {
        assert!(url.contains("NextUpDateCutoff="), "cutoff missing: {url}");
        assert!(
            !url.contains("EnableRewatching"),
            "rewatching sent although switched off: {url}"
        );
    }
}

/// ub-thumbs2 = ub-thumbs1 (#66): two user libraries named like genres ("Action", "Animation"), pinned to Home, whose
/// items carry `ImageTags.Primary`. The core hands every tile of every rail its poster address, so a placeholder on
/// the page can only come from a shell that did not pass the row's tiles on (`Werkzeuge/lint-rail-looks.py` guards that).
#[test]
fn pinned_libraries_named_like_genres_give_every_tile_its_poster() {
    use swiftly_library::start_libraries::StartLibrary;
    let rig = common::rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.set_start_libraries(vec![
        StartLibrary::new("lib-3", "Action", false),
        StartLibrary::new("lib-2", "Animation", false),
    ]);
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let rails = vm.rails();
    let libraries: Vec<_> = rails.rails.iter().filter(|r| r.is_library()).collect();
    assert_eq!(libraries.len(), 2, "both pinned libraries are rails");
    for rail in &rails.rails {
        assert!(!rail.tiles.is_empty(), "{} has tiles", rail.id);
        for tile in &rail.tiles {
            assert!(
                tile.image.is_some(),
                "{}: tile {} has no image",
                rail.id,
                tile.id
            );
        }
    }
    for rail in libraries {
        for tile in &rail.tiles {
            let address = &tile.image.as_ref().expect("image").address;
            assert!(
                address.contains(&format!("/Items/{}/Images/Primary", tile.id)),
                "{address}"
            );
            assert!(
                address.contains("tag=p"),
                "the tag of the DTO is in the address: {address}"
            );
        }
    }
}

/// An automatic row appears from three titles on. Every genre the user chose is a row, however many they are.
#[test]
fn a_row_needs_three_titles_and_every_chosen_genre_is_a_row() {
    let net = Net::new(true);
    net.thin.store(true, Ordering::SeqCst);
    let rig = common::rig(
        net.clone(),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    // Two started titles are a row too (personal rows ignore the three-title rule); next up and the twelve new ones stay.
    assert_eq!(
        titles(vm),
        ["Weiterschauen", "Nächste Folge", "Zuletzt hinzugefügt"]
    );
    assert_eq!(continue_ids(vm), ["r1", "e1"]);

    // Nine chosen genres on a big server: three fixed rows and all nine genres.
    let net = Net::new(true);
    net.many.store(true, Ordering::SeqCst);
    let prefs = swiftly_vm::HomePrefs {
        start_genres: (1..=9).map(|n| format!("Genre {n}")).collect(),
        ..swiftly_vm::HomePrefs::default()
    };
    let rig = common::rig_with(
        net,
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
        prefs,
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let all = titles(vm);
    assert_eq!(all.len(), 12, "{all:?}");
    assert_eq!(
        all[..3],
        ["Weiterschauen", "Nächste Folge", "Zuletzt hinzugefügt"]
    );
    assert_eq!(all[11], "Genre 9");
}

/// A server with fewer than twelve titles shows its discovery titles as one row, not several thin ones.
#[test]
fn a_small_server_is_one_row_with_everything() {
    let net = Net::new(true);
    let rig = common::rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-B"));
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    assert_eq!(titles(vm), ["Weiterschauen", "Deine Filme"]);
    assert_eq!(tile_titles(vm), ["Zweiter Film", "Neues Konto"]);
    let rails = vm.rails();
    assert_eq!(rails.rails[1].id, "mediathek");
    // The tiles can be asked for like any row's.
    assert_eq!(vm.tiles("mediathek", 0, 5).len(), 1);
}

/// Pauls rule: "Weiterschauen" and "Nächste Folge" are personal. They show whenever they have a title, with fewer than
/// three tiles and on a small server too; the three-title rule and the small-server row cover only the discovery rows.
#[test]
fn personal_rows_stay_with_few_titles_and_on_a_small_server() {
    // Small server: one started title and two new ones.
    let rig = common::rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-B"),
    );
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let rails = vm.rails();
    let ids: Vec<_> = rails.rails.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["weiterschauen", "mediathek"]);
    assert_eq!(rails.rails[0].ids.len(), 1);
    assert_eq!(rails.rails[1].title, "Deine Filme");
    // The small-library row holds only discovery titles, not the started one.
    assert!(!rails.rails[1].ids.contains(&rails.rails[0].ids[0]));

    // Big server with two started titles: the row stays although it has fewer than three tiles.
    let net = Net::new(true);
    net.thin.store(true, Ordering::SeqCst);
    let rig = common::rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    let vm = &rig.vm;
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    assert_eq!(continue_ids(vm), ["r1", "e1"]);
}

#[test]
fn the_header_facts_of_the_last_start_are_there_before_the_server_answers() {
    let store = Arc::new(MemoryStore::new());
    let first = rig(Net::new(true), store.clone(), "de", Some("TOKEN-A"));
    first.vm.send(HomeIntent::Load);
    until(&first.vm, "first ready", common::ready);
    let ids = continue_ids(&first.vm);
    assert!(!ids.is_empty());
    let asked = futures_executor::block_on(first.vm.tile_details_many(&ids));
    assert!(!asked.is_empty());
    // The episode "e1" brings its series "s1" along: the header shows the series' facts for an episode.
    assert!(ids.iter().any(|i| i == "e1"));
    let series = asked
        .iter()
        .find(|d| d.id == "s1")
        .expect("the episode's series is in the answer");
    assert_eq!(series.year, Some(2022));

    // Next launch, the server not answering yet: the facts come from the store.
    let second = rig(Net::new(false), store, "de", Some("TOKEN-A"));
    second.vm.send(HomeIntent::Load);
    until(&second.vm, "preview", |vm| vm.status().preview);
    assert_eq!(second.vm.cached_tile_details(), asked);
}

#[test]
fn asking_for_one_title_keeps_the_facts_of_the_rows() {
    let rig = rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "ready", common::ready);
    let ids = continue_ids(&rig.vm);
    let rows = futures_executor::block_on(rig.vm.tile_details_many(&ids));
    assert!(rows.len() > 1);
    // A title's own page asks for its one id.
    let one = futures_executor::block_on(rig.vm.tile_details_many(&ids[..1]));
    assert!(!one.is_empty());
    let kept = rig.vm.cached_tile_details();
    assert_eq!(kept[0], one[0]);
    assert_eq!(kept.len(), rows.len());
    for row in &rows {
        assert_eq!(kept.iter().filter(|k| k.id == row.id).count(), 1);
    }
}

/// The one chip rule on the HomeVm path: stored "chips" shows no genre rows on a phone (the host draws chips), and on a
/// TV the same stored value gives the genre rows. The stored value is the same in both runs.
#[test]
fn a_tv_with_genre_chips_stored_gets_genre_rows_and_a_phone_gets_chips() {
    struct NotTv;
    impl Drop for NotTv {
        fn drop(&mut self) {
            swiftly_vm::set_device_is_tv(false);
        }
    }
    let run = |tv: bool| -> Vec<String> {
        swiftly_vm::set_device_is_tv(tv);
        let net = Net::new(true);
        net.many.store(true, Ordering::SeqCst);
        let prefs = swiftly_vm::HomePrefs {
            genre_chips: true,
            start_genres: vec!["Genre 1".into(), "Genre 2".into()],
            ..swiftly_vm::HomePrefs::default()
        };
        let rig = common::rig_with(
            net,
            Arc::new(MemoryStore::new()),
            "de",
            Some("TOKEN-A"),
            prefs,
        );
        let vm = &rig.vm;
        vm.send(HomeIntent::Load);
        until(vm, "ready", common::ready);
        titles(vm)
    };
    let _reset = NotTv;
    let phone = run(false);
    assert!(!phone.iter().any(|t| t.starts_with("Genre ")), "{phone:?}");
    let tv = run(true);
    assert!(tv.contains(&"Genre 1".to_owned()), "{tv:?}");
    assert!(tv.contains(&"Genre 2".to_owned()), "{tv:?}");
}

/// The ids of the rows after a load with these chosen libraries and collections (id, how many titles the server has).
fn rows_with_chosen(shelves: &[(&str, usize)], off: &[&str]) -> Vec<String> {
    use swiftly_library::start_libraries::StartLibrary;
    let net = Net::new(true);
    *net.shelves.lock().unwrap() = shelves
        .iter()
        .map(|(id, len)| ((*id).to_owned(), *len))
        .collect();
    let rig = common::rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    let vm = &rig.vm;
    vm.set_start_libraries(
        shelves
            .iter()
            .map(|(id, _)| StartLibrary::new(id, "", id.starts_with("set")))
            .collect(),
    );
    vm.set_libraries_off(off.iter().map(|id| (*id).to_owned()).collect());
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    vm.rails().rails.iter().map(|r| r.id.clone()).collect()
}

/// A chosen library that is switched off for this device stays away however many titles it has; the others stay.
#[test]
fn a_chosen_library_that_is_switched_off_stays_away() {
    let rows = rows_with_chosen(&[("lib-movies", 3), ("set-2", 3)], &["lib-movies"]);
    assert_eq!(rows[3..], ["library:set-2"], "{rows:?}");
}

/// A library or collection the user chose shows from its first title on, an empty one stays away (F-57).
#[test]
fn a_chosen_row_shows_from_one_title_on() {
    let rows = rows_with_chosen(&[("lib-one", 1), ("set-2", 2), ("set-0", 0)], &[]);
    assert_eq!(rows[3..], ["library:lib-one", "library:set-2"], "{rows:?}");
}

/// The limit of eight rows is for the automatic ones: six chosen collections push nothing out and are not cut.
#[test]
fn chosen_rows_do_not_use_up_the_limit_of_the_automatic_ones() {
    let shelves: Vec<(String, usize)> = (1..=6).map(|n| (format!("set-{n}"), 3)).collect();
    let shelves: Vec<(&str, usize)> = shelves.iter().map(|(id, n)| (id.as_str(), *n)).collect();
    let rows = rows_with_chosen(&shelves, &[]);
    assert_eq!(rows.len(), 9, "{rows:?}");
    assert_eq!(
        rows[..3],
        ["weiterschauen", "naechsteFolge", "neuzugaenge"],
        "{rows:?}"
    );
    for (id, _) in shelves {
        assert!(rows.contains(&format!("library:{id}")), "{id}: {rows:?}");
    }
}

/// Four collections and six genres chosen: all ten are there below the fixed rows, in the chosen order. The genres stand
/// last and used to be cut without a word.
#[test]
fn ten_chosen_rows_are_ten_rows() {
    use swiftly_library::start_libraries::StartLibrary;
    let net = Net::new(true);
    net.many.store(true, Ordering::SeqCst);
    *net.shelves.lock().unwrap() = (1..=4).map(|n| (format!("set-{n}"), 3)).collect();
    let prefs = swiftly_vm::HomePrefs {
        start_genres: (1..=6).map(|n| format!("Genre {n}")).collect(),
        ..swiftly_vm::HomePrefs::default()
    };
    let rig = common::rig_with(
        net,
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
        prefs,
    );
    let vm = &rig.vm;
    vm.set_start_libraries(
        (1..=4)
            .map(|n| StartLibrary::new(&format!("set-{n}"), "", true))
            .collect(),
    );
    vm.send(HomeIntent::Load);
    until(vm, "ready", common::ready);
    let rows: Vec<String> = vm.rails().rails.iter().map(|r| r.id.clone()).collect();
    let chosen: Vec<&str> = rows
        .iter()
        .map(String::as_str)
        .filter(|id| id.starts_with("library:") || id.starts_with("genre:"))
        .collect();
    assert_eq!(
        chosen,
        [
            "library:set-1",
            "library:set-2",
            "library:set-3",
            "library:set-4",
            "genre:Genre 1",
            "genre:Genre 2",
            "genre:Genre 3",
            "genre:Genre 4",
            "genre:Genre 5",
            "genre:Genre 6"
        ],
        "{rows:?}"
    );
    assert_eq!(rows.len(), 13, "the three fixed rows stay: {rows:?}");
}

/// F-426: "Folgenbild in Listen" reaches the rows that are already loaded, without a new question to the server. The switch
/// is process-wide, so the test runs in a process of its own.
#[test]
fn the_episode_picture_switch_changes_the_loaded_rows_at_once() {
    if swiftly_test_support::alone(
        module_path!(),
        "the_episode_picture_switch_changes_the_loaded_rows_at_once",
    ) {
        return;
    }
    let rig = rig(
        Net::new(true),
        Arc::new(MemoryStore::new()),
        "de",
        Some("TOKEN-A"),
    );
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "ready", common::ready);
    let picture = || {
        let rails = rig.vm.rails();
        let tile = rails.rails[1].tiles.iter().find(|t| t.id == "e3").unwrap();
        tile.image.as_ref().unwrap().address.clone()
    };
    assert!(picture().contains("/Items/s2/"), "{}", picture());
    // The page still fetches further rows after "ready": count once it has gone quiet.
    let count = || rig.net.seen.lock().unwrap().len();
    let mut asked = 0;
    while count() != asked {
        asked = count();
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let seen = rig.vm.version();

    swiftly_model::switches::set_episode_images_in_lists(true);
    assert!(picture().contains("/Items/e3/"), "{}", picture());
    assert!(rig.vm.version() > seen, "the page is told");
    swiftly_model::switches::set_episode_images_in_lists(false);
    assert!(picture().contains("/Items/s2/"), "{}", picture());
    assert_eq!(count(), asked, "nothing asked");
}

/// F-426: "Leere Serien ausblenden" reaches the loaded rows; they stand while the page asks again.
#[test]
fn the_empty_series_switch_changes_the_loaded_rows() {
    if swiftly_test_support::alone(
        module_path!(),
        "the_empty_series_switch_changes_the_loaded_rows",
    ) {
        return;
    }
    let net = Net::new(true);
    let mut titles: Vec<_> = (1..5)
        .map(|n| serde_json::json!({"Id": format!("r{n}"), "Name": format!("Film {n}"), "Type": "Movie"}))
        .collect();
    titles
        .push(serde_json::json!({"Id": "leer", "Name": "Leer", "Type": "Series", "ChildCount": 0}));
    let body = serde_json::json!({"Items": titles, "TotalRecordCount": 5}).to_string();
    net.force_path
        .lock()
        .unwrap()
        .push(("UserItems/Resume", 200, body));
    let rig = rig(net, Arc::new(MemoryStore::new()), "de", Some("TOKEN-A"));
    rig.vm.send(HomeIntent::Load);
    until(&rig.vm, "ready", common::ready);
    let shown = || {
        let rails = rig.vm.rails();
        assert!(
            rails
                .rails
                .iter()
                .any(|r| r.tiles.iter().any(|t| t.id == "r1")),
            "the rows stand"
        );
        rails
            .rails
            .iter()
            .any(|r| r.tiles.iter().any(|t| t.id == "leer"))
    };
    assert!(!shown());
    swiftly_model::switches::set_hide_empty_series(false);
    until(&rig.vm, "the empty series", |_| shown());
    swiftly_model::switches::set_hide_empty_series(true);
    until(&rig.vm, "without it", |_| !shown());
}
