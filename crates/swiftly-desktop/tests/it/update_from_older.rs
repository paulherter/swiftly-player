//! The first starts over the profile of an older version (`tests/fixtures/update`): the account, the settings, the look, the
//! recent searches and the download are there, and stay as they are changed here.
#![allow(clippy::unwrap_used)]
#![cfg(not(target_os = "macos"))]

use crate::common;
use std::path::{Path, PathBuf};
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

/// A copy of the profile `name`.
fn profile(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("swiftly-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(
        &common::manifest_dir()
            .join("tests/fixtures/update")
            .join(name),
        &dir,
    );
    dir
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
    std::fs::remove_dir_all(dir).unwrap();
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
    std::fs::remove_dir_all(dir).unwrap();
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
    std::fs::remove_dir_all(dir).unwrap();
}
