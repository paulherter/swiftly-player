//! The first starts over the profile of an older version (`tests/fixtures/update`): the account, the settings, the look, the
//! recent searches and the download are there, and stay as they are changed here.
#![allow(clippy::unwrap_used)]
#![cfg(not(target_os = "macos"))]

use crate::common;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use swiftly_desktop::live::Core;
use swiftly_desktop::{live_downloads, store};
use swiftly_settings::{KeyValueStore as _, Settings, Value, keys, server_key};
use swiftly_support::look::LookSelection;

const SERVER: &str = "https://jellyfin.example";
const USER: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
const TITLE: &str = "f00dfeed00000000000000000000beef";

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of the profile `name`, in a folder of its own: two tests start from the same one at the same time.
fn profile(name: &str) -> PathBuf {
    static COPIES: AtomicU32 = AtomicU32::new(0);
    let copy_number = COPIES.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "swiftly-update-{name}-{}-{copy_number}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy(
        &common::manifest_dir()
            .join("tests/fixtures/update")
            .join(name),
        &dir,
    );
    dir
}

/// Removes the folder of a test. A core that was just dropped may still finish a write in it.
fn tidy(dir: &Path) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while let Err(e) = std::fs::remove_dir_all(dir) {
        if e.kind() == std::io::ErrorKind::NotFound {
            return;
        }
        assert!(std::time::Instant::now() < end, "{}: {e}", dir.display());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn start(dir: &Path) -> Core {
    store::open_in_config_dir(dir, Core::open).unwrap()
}

/// What both profiles were left with.
fn everything_is_there(core: &Core, dir: &Path) {
    let account = core.account().unwrap();
    assert_eq!(account.base_url, SERVER);
    assert_eq!(account.user_id, USER);
    assert_eq!(account.token, "made-up-token");
    let s = Settings::new(swiftly_desktop::settings_screen::Mem::shared(
        std::sync::Arc::<swiftly_settings::JsonFileStore>::clone(&core.settings),
    ));
    assert_eq!(s.get(&keys::VOR_SEK), 15);
    assert!(s.get(&keys::TITEL_ALS_LOGO));
    assert_eq!(s.get(&keys::UT_SPRACHE), "ger");
    assert_eq!(s.get(&keys::PLAYER_LAUTSTAERKE), 0.7);
    assert_eq!(s.get(&keys::START_GENRES), ["Drama"]);
    assert_eq!(s.get(&keys::OBERFLAECHE_GROESSE), 115);
    let own = |name: &str| core.settings.get(&server_key(name, SERVER));
    assert_eq!(own("immerDirectPlay"), Some(Value::Bool(false)));
    assert_eq!(own("bitratenGrenze"), Some(Value::Int(8)));
    let look = LookSelection::decoded(core.settings.get_data("look.selection").as_deref());
    assert_eq!(look.look_id, "sunset");
    assert_eq!(
        core.settings.get("look.owned"),
        Some(Value::StrList(vec!["sunset".into()]))
    );
    assert_eq!(core.kv.get("sortierung.movies").as_deref(), Some("neueste"));
    assert_eq!(
        core.kv
            .get(&format!("letzteSuchen.{SERVER}|{USER}"))
            .as_deref(),
        Some("Testfilm")
    );
    // Asked for as the pages ask: under address and user id.
    let (film, file) =
        live_downloads::finished(&dir.join("downloads"), &account.key(), TITLE).unwrap();
    assert_eq!(film.title, "Testfilm");
    assert_eq!(film.point_ticks, Some(20_000_000));
    let size = std::fs::metadata(&file).unwrap().len();
    assert_eq!(i64::try_from(size).unwrap(), film.bytes);
    // The Downloads page over it: the row is there with its file, and opening the page deletes nothing.
    let was = files(&dir.join("downloads"));
    let vm = live_downloads::build(
        dir.join("downloads"),
        &account.key(),
        core.handle(),
        std::sync::Arc::new(|_, _, _, _| Err("no server".into())),
    );
    let rows: Vec<String> = vm.entries().into_iter().map(|i| i.id).collect();
    assert_eq!(rows, [TITLE]);
    assert!(vm.file_for(TITLE).is_some());
    live_downloads::shutdown(&dir.join("downloads"), &account.key());
    let now = files(&dir.join("downloads"));
    for file in was.iter().filter(|(path, _)| !path.ends_with("liste.json")) {
        assert!(now.contains(file), "{}", file.0.display());
    }
}

/// Every file below `dir` with what is in it.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.path().is_dir() {
            all.extend(files(&entry.path()));
        } else {
            all.push((entry.path(), std::fs::read(entry.path()).unwrap()));
        }
    }
    all
}

#[test]
fn the_profile_of_the_public_1_1_1_is_complete() {
    let dir = profile("rust-1.1.1");
    for _ in 0..2 {
        everything_is_there(&start(&dir), &dir);
    }
    tidy(&dir);
}

#[test]
fn the_profile_of_the_gtk_app_comes_along_once() {
    let dir = profile("gtk-1.0.9");
    let core = start(&dir);
    everything_is_there(&core, &dir);
    assert_eq!(core.settings.get("neuGetrennt"), Some(Value::Bool(false)));
    assert_eq!(core.settings.get("fortschritt"), Some(Value::Bool(false)));
    assert_eq!(
        core.settings.get("endzeitImPlayer"),
        Some(Value::Bool(true))
    );
    assert_eq!(core.kv.get("filter.tvshows").as_deref(), Some("ungesehen"));
    assert_eq!(core.kv.get("gattung.merkliste").as_deref(), Some("movies"));
    // Untouched in the old app: nothing is stored for it.
    assert!(core.settings.get("merklisteAn").is_none());
    #[cfg(feature = "test-support-key")]
    assert!(
        swiftly_support::support::SupportStore::new(swiftly_desktop::settings_screen::Mem::shared(
            core.settings.clone()
        ))
        .status()
        .is_supporter()
    );
    // Changed or put back here: the next start leaves it so.
    core.settings.set("vorSek", Value::Int(30)).unwrap();
    core.settings.remove("titelAlsLogo").unwrap();
    core.settings.remove("look.selection").unwrap();
    std::fs::write(dir.join("downloads/liste.json"), "[]").unwrap();
    drop(core);
    let core = start(&dir);
    assert_eq!(core.settings.get("vorSek"), Some(Value::Int(30)));
    assert!(core.settings.get("titelAlsLogo").is_none());
    assert!(core.settings.get("look.selection").is_none());
    let key = core.account().unwrap().key();
    assert!(live_downloads::finished(&dir.join("downloads"), &key, TITLE).is_none());
    drop(core);
    // The old files are as they were.
    let was = common::manifest_dir().join("tests/fixtures/update/gtk-1.0.9");
    let film = format!("Downloads/{USER}-{TITLE}.mkv");
    for name in [
        "konten.json",
        "support.json",
        "wahlen.json",
        "downloads.json",
        film.as_str(),
    ] {
        assert!(
            std::fs::read(was.join(name)).unwrap() == std::fs::read(dir.join(name)).unwrap(),
            "{name}"
        );
    }
    tidy(&dir);
}

/// A version that took the downloads over under the user id alone ran before: marker set, entry and files without address.
#[test]
fn downloads_a_version_took_over_without_their_address_are_back() {
    let dir = profile("gtk-1.0.9");
    drop(start(&dir));
    let new = dir.join("downloads");
    // Only the old names, also where both folders are one (Windows).
    for (path, _) in files(&new) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with(&format!("{USER}-")) {
            std::fs::remove_file(path).unwrap();
        }
    }
    for (path, bytes) in files(&dir.join("Downloads")) {
        let target = new.join(path.file_name().unwrap());
        if !target.exists() {
            std::fs::write(target, bytes).unwrap();
        }
    }
    std::fs::copy(dir.join("downloads.json"), new.join("liste.json")).unwrap();
    let films = |dir: &Path| {
        let mut all = files(&dir.join("Downloads"));
        all.extend(files(&dir.join("downloads")));
        all.retain(|(path, _)| !path.ends_with("liste.json"));
        all
    };
    let before = films(&dir);
    assert_eq!(before.len(), 4, "film and picture, old folder and new");
    for _ in 0..2 {
        let core = start(&dir);
        assert!(matches!(
            core.settings.get(swiftly_desktop::old_app_settings::TAKEN),
            Some(Value::StrList(done)) if done.iter().any(|d| d == "downloads")
        ));
        everything_is_there(&core, &dir);
        drop(core);
        let after = films(&dir);
        assert!(before.iter().all(|f| after.contains(f)), "as they were");
    }
    tidy(&dir);
}

/// Changes the choices the old app left in `dir`.
fn old_choices(dir: &Path, change: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) {
    let file = dir.join("wahlen.json");
    let mut all = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    change(&mut all);
    std::fs::write(file, serde_json::to_string(&all).unwrap()).unwrap();
}

/// Whether subtitles come by themselves, at the first start and at the next one.
fn automatic(dir: &Path) -> bool {
    let read = || {
        let core = start(dir);
        Settings::new(swiftly_desktop::settings_screen::Mem::shared(
            std::sync::Arc::<swiftly_settings::JsonFileStore>::clone(&core.settings),
        ))
        .get(&keys::UT_AUTO)
    };
    let first = read();
    assert_eq!(read(), first, "the next start");
    first
}

/// The old app had them off until they were switched on, whether the file says so or not, and also with a language chosen.
#[test]
fn automatic_subtitles_stay_as_they_were_in_the_old_app() {
    const NAME: &str = "untertitelAutomatisch";
    let dir = profile("gtk-1.0.9");
    assert!(!automatic(&dir), "off in the file");
    tidy(&dir);

    let dir = profile("gtk-1.0.9");
    old_choices(&dir, |all| drop(all.remove(NAME)));
    assert!(!automatic(&dir), "not in the file");
    tidy(&dir);

    let dir = profile("gtk-1.0.9");
    std::fs::remove_file(dir.join("wahlen.json")).unwrap();
    assert!(!automatic(&dir), "nothing was ever changed");
    tidy(&dir);

    let dir = profile("gtk-1.0.9");
    old_choices(&dir, |all| drop(all.insert(NAME.into(), true.into())));
    assert!(automatic(&dir), "switched on there");
    tidy(&dir);
}

#[test]
fn automatic_subtitles_chosen_here_stay_and_new_profiles_have_them_on() {
    for (key, value, on) in [
        ("utAuto", Value::Bool(true), true),
        ("utAuto", Value::Bool(false), false),
        // A language chosen here, where they are on.
        ("utSprache", Value::Str("fre".into()), true),
        // Nothing chosen: they were on here all the same.
        ("vorSek", Value::Int(15), true),
    ] {
        let dir = profile("gtk-1.0.9");
        let store = swiftly_settings::JsonFileStore::open(dir.join("settings.json")).unwrap();
        store.set(key, value).unwrap();
        // Every start of this app notes that.
        store.set("utAutoNachgezogen", Value::Bool(true)).unwrap();
        drop(store);
        assert_eq!(automatic(&dir), on, "{key}");
        tidy(&dir);
    }
    // The same without the old settings, only with the old sign-in.
    let dir = profile("gtk-1.0.9");
    std::fs::remove_file(dir.join("wahlen.json")).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"utAutoNachgezogen":true}"#).unwrap();
    assert!(automatic(&dir), "used here before, no old settings");
    tidy(&dir);
    let dir = profile("rust-1.1.1");
    assert!(automatic(&dir), "no old app");
    tidy(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(automatic(&dir), "a new profile");
    tidy(&dir);
}

/// The profile of the old app in a folder of its own, with the stops its server was not told of and, beside the folder, the
/// tracks picked per series. Nobody answers at its server.
fn with_stops_and_tracks() -> (PathBuf, PathBuf) {
    let base = profile("gtk-1.0.9");
    let dir = base.join("swiftly");
    copy(
        &common::manifest_dir().join("tests/fixtures/update/gtk-1.0.9"),
        &dir,
    );
    let accounts = std::fs::read_to_string(dir.join("konten.json")).unwrap();
    std::fs::write(
        dir.join("konten.json"),
        accounts.replace(SERVER, "http://127.0.0.1:9"),
    )
    .unwrap();
    (base, dir)
}

fn lay_stops_and_tracks(base: &Path, dir: &Path) -> (String, String) {
    let stops =
        format!(r#"[{{"itemID":"{TITLE}","konto":"{USER}","ticks":20000000,"wann":790000000}}]"#);
    let tracks = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>utJeTitel</key><dict><key>{TITLE}</key><string>Deutsch</string></dict></dict></plist>"#
    );
    std::fs::write(dir.join("nachmeldungen.json"), &stops).unwrap();
    std::fs::write(base.join("de.paulherter.swiftly.plist"), &tracks).unwrap();
    (stops, tracks)
}

/// Both come along, with the rest or at a start after a version that did not know them, and only once.
#[test]
fn stops_and_picked_tracks_come_along_also_after_the_rest_did() {
    use swiftly_vm::TrackMemoryStore as _;
    for later in [false, true] {
        let (base, dir) = with_stops_and_tracks();
        if later {
            drop(start(&dir));
        }
        lay_stops_and_tracks(&base, &dir);
        let core = start(&dir);
        let key = core.account().unwrap().key();
        let picks =
            swiftly_desktop::live_play::SettingsMemory::new(std::sync::Arc::<
                swiftly_settings::JsonFileStore,
            >::clone(&core.settings))
            .load("utJeTitel");
        assert_eq!(picks[&format!("{key}|{TITLE}")], "Deutsch", "{later}");
        assert_eq!(core.settings.get("utJeTitel"), None, "no change made here");
        let kept = |core: &Core| core.settings.get_string("pending.reports");
        let all: serde_json::Value = serde_json::from_str(&kept(&core).unwrap()).unwrap();
        assert_eq!(all.as_array().unwrap().len(), 1);
        assert_eq!(all[0]["itemID"], TITLE);
        assert_eq!(all[0]["konto"], key.as_str());
        assert_eq!(all[0]["wann"], 790_000_000.0);
        // Sent since: the next start does not bring it back.
        core.settings.remove("pending.reports").unwrap();
        drop(core);
        assert_eq!(kept(&start(&dir)), None);
        tidy(&base);
    }
}

/// The files with the stops and the picked tracks are only read, also when the account signs out.
#[test]
fn the_files_with_stops_and_tracks_stay_as_they_are() {
    let (base, dir) = with_stops_and_tracks();
    let (was_stops, was_tracks) = lay_stops_and_tracks(&base, &dir);
    let stops = dir.join("nachmeldungen.json");
    let tracks = base.join("de.paulherter.swiftly.plist");
    let same = |when: &str| {
        assert_eq!(
            std::fs::read_to_string(&stops).unwrap(),
            was_stops,
            "{when}"
        );
        assert_eq!(
            std::fs::read_to_string(&tracks).unwrap(),
            was_tracks,
            "{when}"
        );
    };
    drop(start(&dir));
    same("taken over");
    let core = start(&dir);
    same("the next start");
    let key = core.accounts_list()[0].key.clone();
    assert!(store::open_in_config_dir(&dir, || core.sign_out_account(&key)));
    assert!(
        !std::fs::read_to_string(dir.join("konten.json"))
            .is_ok_and(|t| t.contains("made-up-token")),
        "the old sign-in goes"
    );
    same("signed out");
    drop(core);
    tidy(&base);
}
