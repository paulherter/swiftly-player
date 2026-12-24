//! No test may reach the profile of the person at this computer. On 22.12. a full run stored a test account over the
//! sign-in of the installed app: `config_dir()` fell back to `~/.config/swiftly` without a word.
//! A child process gets a decoy profile and no folder of its own; it has to stop, and the decoy stays byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use swiftly_accounts::SecretStore;
use swiftly_desktop::store::{PlatformSecrets, cache_dir, config_dir};

/// Set for the child: the start hook of this binary then chooses no folder, and the test does what the value names.
const WITHOUT: &str = "SWIFTLY_TEST_WITHOUT_PROFILE";
/// `store::EXIT_NO_OWN_DIR`.
const STOPPED: i32 = 78;

/// The places the app keeps its profile in, below a home folder: Linux, macOS, Windows.
const PLACES: [&str; 3] = [
    ".config/swiftly",
    "Library/Application Support/Swiftly",
    "AppData/Roaming/Swiftly",
];

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let home =
            std::env::temp_dir().join(format!("swiftly-decoy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for place in PLACES {
            let dir = home.join(place);
            std::fs::create_dir_all(&dir).unwrap();
            for (file, text) in [
                ("secrets.json", "{\"konten\":\"decoy\"}"),
                ("settings.json", "{}"),
                ("library.json", "{}"),
                ("crash.log", "decoy\n"),
            ] {
                std::fs::write(dir.join(file), text).unwrap();
            }
        }
        Home(home)
    }

    /// Every file with its bytes, every folder with none.
    fn content(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    out.insert(e.path(), Vec::new());
                    walk(&e.path(), out);
                } else {
                    out.insert(e.path(), std::fs::read(e.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.0, &mut out);
        out
    }

    /// Runs `test` of this file again as somebody whose home is this folder.
    fn child(&self, test: &str, what: &str, chosen: Option<&Path>) -> Output {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), test),
            "--nocapture",
            "--test-threads=1",
        ])
        .env(WITHOUT, what)
        .env("HOME", &self.0)
        .env("USERPROFILE", &self.0)
        .env("XDG_CONFIG_HOME", self.0.join(".config"))
        .env("APPDATA", self.0.join("AppData/Roaming"))
        .env_remove("SWIFTLY_CONFIG_DIR")
        .env_remove("SWIFTLY_CACHE_DIR");
        if let Some(dir) = chosen {
            c.env("SWIFTLY_CONFIG_DIR", dir);
        }
        c.output().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the child does with the profile.
fn touch(what: &str) {
    match what {
        "core" => {
            let core = swiftly_desktop::live::Core::open_with(None).unwrap();
            core.secrets.set("konten", "a test account");
        }
        "secrets" => PlatformSecrets::new().set("konten", "a test account"),
        "crash.log" => swiftly_desktop::crash::note_error("decoy", "a test wrote this"),
        "cache" => std::fs::create_dir_all(cache_dir()).unwrap(),
        _ => std::fs::write(config_dir().join("settings.json"), "changed").unwrap(),
    }
}

fn assert_stopped(home: &Home, before: &BTreeMap<PathBuf, Vec<u8>>, out: &Output, what: &str) {
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(home.content(), *before, "{what}: the profile changed");
    assert_eq!(out.status.code(), Some(STOPPED), "{what}: {said}");
    assert!(said.contains("SWIFTLY_CONFIG_DIR"), "{what}: {said}");
}

#[test]
fn a_test_without_a_folder_of_its_own_stops_and_the_profile_stays_as_it_was() {
    if let Ok(what) = std::env::var(WITHOUT) {
        return touch(&what);
    }
    let home = Home::new("none");
    let before = home.content();
    for what in ["core", "secrets", "crash.log", "cache", "settings"] {
        let out = home.child(
            "a_test_without_a_folder_of_its_own_stops_and_the_profile_stays_as_it_was",
            what,
            None,
        );
        assert_stopped(&home, &before, &out, what);
    }
}

/// Naming the profile itself as the own folder is no way around it.
#[test]
fn the_profile_cannot_be_chosen_as_the_folder_of_a_test() {
    if let Ok(what) = std::env::var(WITHOUT) {
        return touch(&what);
    }
    let home = Home::new("chosen");
    let before = home.content();
    let own = PLACES[if cfg!(windows) {
        2
    } else if cfg!(target_os = "macos") {
        1
    } else {
        0
    }];
    for dir in [home.0.join(own), home.0.join(own).join("inside")] {
        let out = home.child(
            "the_profile_cannot_be_chosen_as_the_folder_of_a_test",
            "secrets",
            Some(&dir),
        );
        assert_stopped(&home, &before, &out, "secrets");
    }
}

/// The start hook of this binary (`own_test_profile!` in `main.rs`) gives every test a folder below the temp folder.
#[test]
fn every_test_of_this_binary_has_a_folder_of_its_own() {
    for dir in [
        config_dir(),
        cache_dir(),
        swiftly_desktop::crash::log_path(),
    ] {
        assert!(dir.starts_with(std::env::temp_dir()), "{}", dir.display());
    }
    assert!(
        !PlatformSecrets::uses_vault(),
        "no test writes to the system vault"
    );
}
