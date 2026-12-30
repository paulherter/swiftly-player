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

/// The built app itself, started by a person or by a script. Only on Linux: without a display its window fails right after the
/// app has touched its folder, elsewhere it would open one.
#[cfg(target_os = "linux")]
mod the_built_app {
    use super::{Home, Path, PathBuf, STOPPED};
    use std::process::{Command, Output, Stdio};
    use std::time::{Duration, Instant};

    /// The folder for people who build the app, below a home folder.
    const DEVELOPER: &str = ".config/swiftly-dev";

    fn built() -> &'static Path {
        Path::new(env!("CARGO_BIN_EXE_swiftly-desktop"))
    }

    /// The same program under another name, in a folder where nothing was built.
    fn copied(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("own-profile-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(name);
        std::fs::hard_link(built(), &exe).unwrap();
        exe
    }

    fn start(exe: &Path, home: &Home, args: &str, env: &[(&str, &Path)]) -> Output {
        let run = home.0.join("run");
        std::fs::create_dir_all(&run).unwrap();
        let mut c = Command::new(exe);
        c.args(args.split_whitespace())
            .current_dir(&run)
            .env("HOME", &home.0)
            .env("XDG_CONFIG_HOME", home.0.join(".config"))
            .env("XDG_RUNTIME_DIR", &run)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in [
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "DBUS_SESSION_BUS_ADDRESS",
            "LOCALAPPDATA",
            "SWIFTLY_CONFIG_DIR",
            "SWIFTLY_CACHE_DIR",
            "SWIFTLY_OWN_DIR_REQUIRED",
        ] {
            c.env_remove(name);
        }
        c.envs(env.iter().copied());
        let mut child = c.spawn().unwrap();
        let begin = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if begin.elapsed() > Duration::from_secs(60) {
                child.kill().unwrap();
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        child.wait_with_output().unwrap()
    }

    /// What lies in the decoy home besides the folder of the developer and the one the child ran in.
    fn profile(home: &Home) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        let mut all = home.content();
        all.retain(|p, _| {
            !p.starts_with(home.0.join(DEVELOPER)) && !p.starts_with(home.0.join("run"))
        });
        all
    }

    fn assert_own_folder(exe: &Path, args: &str) -> String {
        let home = Home::new("person");
        // The tracks of the old app lie beside both folders and belong to the person too.
        std::fs::write(
            home.0.join(".config/de.paulherter.swiftly.plist"),
            "decoy tracks",
        )
        .unwrap();
        let before = profile(&home);
        let out = start(exe, &home, args, &[]);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(profile(&home), before, "{args}: the profile changed");
        assert_eq!(out.status.code(), Some(1), "no display, {args}: {said}");
        let own = home.0.join(DEVELOPER);
        assert!(own.join("crash.log").exists(), "{args}: {said}");
        let named = said
            .lines()
            .filter(|l| l.contains(&*own.to_string_lossy()))
            .count();
        assert_eq!(named, 1, "one line names the folder, {args}: {said}");
        said
    }

    #[test]
    fn started_by_a_person_it_uses_the_folder_for_developers() {
        let real = "cargo run -p swiftly-desktop --features mpv -- --app";
        for demo in ["--demo app", "--demo home --state empty"] {
            let said = assert_own_folder(built(), demo);
            let lines = said.lines().filter(|l| l.contains("this is the demo"));
            assert_eq!(lines.filter(|l| l.contains(real)).count(), 1, "{said}");
        }
        assert_own_folder(built(), "");
        let said = assert_own_folder(built(), "--app");
        assert!(!said.contains("this is the demo"), "{said}");
        // An installed app opens a demo there as well, never over the profile, and says nothing about building.
        let said = assert_own_folder(&copied("swiftly-player"), "--demo app");
        assert!(!said.contains("cargo run"), "{said}");
    }

    fn assert_stops(exe: &Path, args: &str, env: &[(&str, &Path)]) {
        let home = Home::new("alone");
        let before = home.content();
        let out = start(exe, &home, args, env);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(STOPPED), "{args}: {said}");
        assert!(said.contains("SWIFTLY_CONFIG_DIR"), "{args}: {said}");
        let mut after = home.content();
        after.remove(&home.0.join("run"));
        assert_eq!(after, before, "{args}: something was written");
    }

    #[test]
    fn a_check_run_and_a_copied_test_executable_still_stop() {
        for args in [
            "--app --quit-after 1",
            "--app --offscreen",
            "--app --script none.txt",
            "--app --dump-frame a.png",
            "--demo app --quit-after 1",
            "--demo app --offscreen",
            "--demo app --script none.txt",
            "--demo app --dump-frame a.png",
            "--demo app --latency",
        ] {
            assert_stops(built(), args, &[]);
        }
        for args in ["", "--app", "--demo app"] {
            assert_stops(
                built(),
                args,
                &[("SWIFTLY_OWN_DIR_REQUIRED", Path::new("1"))],
            );
            assert_stops(&copied("it-c48633e818a277ec"), args, &[]);
        }
    }

    /// Neither named nor through a link in the place of the folder for developers.
    #[test]
    fn the_profile_is_no_folder_for_developers() {
        let home = Home::new("link");
        std::os::unix::fs::symlink(home.0.join(".config/swiftly"), home.0.join(DEVELOPER)).unwrap();
        let before = profile(&home);
        for args in ["--app", "--demo app"] {
            let out = start(built(), &home, args, &[]);
            assert_eq!(out.status.code(), Some(STOPPED), "{args}");
            let own = home.0.join(".config/swiftly");
            let out = start(built(), &home, args, &[("SWIFTLY_CONFIG_DIR", &own)]);
            assert_eq!(out.status.code(), Some(STOPPED), "{args}");
        }
        assert_eq!(profile(&home), before, "the profile changed");
    }
}
