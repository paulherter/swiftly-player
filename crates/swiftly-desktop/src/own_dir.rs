//! Tests and check runs never reach the profile of the person at this computer.
//!
//! On 22.12. a full test run stored a test account over the sign-in of the installed app: a test opened the core without
//! choosing a folder, and [`crate::store::config_dir`] fell back to `~/.config/swiftly`. Now a program that is not the
//! installed app a person started has to name its own folder (`SWIFTLY_CONFIG_DIR`, or the override of a test), else it
//! stops with [`EXIT_NO_OWN_DIR`] before anything is read or written. The folder is never replaced in silence.
//!
//! What counts as such a program: a unit test, everything lying in a cargo build folder (test executables, `cargo run`,
//! a freshly built app), a copied test executable (cargo's `name-0123456789abcdef`), a run with a check option
//! ([`crate::cli::Options::is_check_run`]) and everything started with `SWIFTLY_OWN_DIR_REQUIRED=1`. An installed app
//! started by a person is none of these.
//!
//! One such program is started by people: the app they built themselves, or the plain window of a demo. It gets one fixed
//! folder beside the profile ([`crate::store::developer_dir`]) instead of being stopped, see [`choose_for_a_person`].

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The exit code of a run that named no folder of its own (`EX_CONFIG`).
pub const EXIT_NO_OWN_DIR: i32 = 78;

/// Set by `main` for a check run.
static REQUIRED: AtomicBool = AtomicBool::new(false);

/// From here on this process needs a folder of its own (the check runs of the app).
pub fn require() {
    REQUIRED.store(true, Ordering::Relaxed);
}

/// Whether this process may only use a folder it was given.
pub fn is_required() -> bool {
    // A phone or a TV has one profile per app, and its host always names the folder.
    if cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_os = "tvos"
    )) {
        return false;
    }
    static BUILD_OUTPUT: OnceLock<bool> = OnceLock::new();
    cfg!(test)
        || REQUIRED.load(Ordering::Relaxed)
        || is_ordered()
        || *BUILD_OUTPUT
            .get_or_init(|| std::env::current_exe().is_ok_and(|exe| is_build_output(&exe)))
}

/// Whether the environment asks for a folder of its own.
fn is_ordered() -> bool {
    std::env::var_os("SWIFTLY_OWN_DIR_REQUIRED").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Set once this process uses the folder for people who build the app.
static DEVELOPER: AtomicBool = AtomicBool::new(false);

/// Whether this process uses [`crate::store::developer_dir`].
pub(crate) fn is_developer() -> bool {
    DEVELOPER.load(Ordering::Relaxed)
}

/// Whether this program was built here and not installed.
pub fn is_built_here() -> bool {
    std::env::current_exe().is_ok_and(|exe| is_build_output(&exe))
}

/// Gives a run that a person started, and that would be stopped for naming no folder, the fixed one for people who build the
/// app, and returns it. Called by `main` alone, after it has ruled out the check runs. From then on the run is like one that
/// named the folder itself: the rules of [`allowed`] stay, and the sign-ins never go to the system vault.
///
/// `None` changes nothing: the installed app, a run that chose its folder, a test executable, and a run with
/// `SWIFTLY_OWN_DIR_REQUIRED`.
pub fn choose_for_a_person() -> Option<PathBuf> {
    let is_test =
        cfg!(test) || std::env::current_exe().map_or(true, |exe| is_test_executable(&exe));
    if !is_required() || is_ordered() || is_test || crate::store::config_dir_is_chosen() {
        return None;
    }
    // Without a home folder the place would depend on where the program was started.
    let dir = Some(crate::store::developer_dir()).filter(|d| d.is_absolute())?;
    crate::store::set_config_dir_override(&dir);
    DEVELOPER.store(true, Ordering::Relaxed);
    Some(dir)
}

/// Whether `exe` carries the name cargo gives a test executable (`name-0123456789abcdef`), wherever it lies.
fn is_test_executable(exe: &Path) -> bool {
    exe.file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.rsplit_once('-'))
        .is_some_and(|(_, tail)| tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether `exe` was built here and not installed: it lies in a cargo profile folder, or it is a test executable copied
/// from one.
fn is_build_output(exe: &Path) -> bool {
    is_test_executable(exe)
        || exe
            .ancestors()
            .skip(1)
            .take(3)
            .any(|dir| dir.join(".cargo-lock").exists() || dir.join(".cargo-build-lock").exists())
}

/// Whether `dir` is, or lies in, the profile of a person: `profile` (what this process would use by itself), or a folder
/// of that shape in a home folder.
fn is_a_profile(dir: &Path, profile: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let shaped = [
        ".config/swiftly",
        "Library/Application Support/Swiftly",
        "AppData/Roaming/Swiftly",
        "AppData/Local/Swiftly",
    ]
    .iter()
    .any(|place| dir.ancestors().any(|a| a.ends_with(place)));
    dir.starts_with(profile)
        || real(dir).starts_with(real(profile))
        || shaped && !dir.starts_with(std::env::temp_dir())
}

/// The folder a run may use: the `chosen` one, or `profile` for the installed app. Ends the process when a test or a check
/// run named none, or named the profile.
pub(crate) fn allowed(chosen: Option<PathBuf>, profile: impl FnOnce() -> PathBuf) -> PathBuf {
    if !is_required() {
        return chosen.unwrap_or_else(profile);
    }
    match chosen {
        None => stop("no folder of its own was chosen"),
        Some(dir) if is_a_profile(&dir, &profile()) => {
            stop("the chosen folder is the profile of a person")
        }
        Some(dir) => dir,
    }
}

/// Past the captured output of a test and past every `catch_unwind`: a panic in a worker thread would be lost.
fn stop(why: &str) -> ! {
    let thread = std::thread::current();
    let (variable, open) = ("SWIFTLY_CONFIG_DIR", "store::open_in_config_dir");
    let _ = writeln!(
        std::io::stderr(),
        "swiftly-desktop: stopped, {why} (thread '{}'). Tests and check runs never use the profile of the person at this \
         computer: set {variable} to a fresh folder, or open the core with {open}.",
        thread.name().unwrap_or("<unnamed>")
    );
    std::process::exit(EXIT_NO_OWN_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_app_is_no_build_output_and_a_test_executable_is() {
        for installed in [
            "/usr/bin/swiftly-player",
            "/opt/swiftly-player/swiftly-player",
            "/app/bin/swiftly-desktop",
            "/Applications/Swiftly.app/Contents/MacOS/Swiftly",
            "/srv/people/somebody/Downloads/swiftly-player-1.2.0-linux-x64/swiftly-player",
            "C:/Program Files/Swiftly/swiftly-desktop.exe",
        ] {
            assert!(!is_build_output(Path::new(installed)), "{installed}");
        }
        assert!(is_build_output(Path::new(
            "/tmp/copied/it-c48633e818a277ec"
        )));
        assert!(is_build_output(Path::new(
            "C:/tests/it-c48633e818a277ec.exe"
        )));
        assert!(is_build_output(
            &std::env::current_exe().expect("this test")
        ));
    }

    #[test]
    fn a_profile_is_known_by_its_place() {
        let mine = Path::new("/srv/decoy/.config/swiftly");
        assert!(is_a_profile(mine, mine));
        assert!(is_a_profile(&mine.join("cache"), mine));
        assert!(is_a_profile(
            Path::new("/srv/people/other/.config/swiftly"),
            mine
        ));
        assert!(is_a_profile(
            Path::new("/Users/other/Library/Application Support/Swiftly/cache"),
            mine
        ));
        assert!(!is_a_profile(Path::new("/srv/runs/cfg-de"), mine));
        assert!(!is_a_profile(
            &std::env::temp_dir().join("swiftly-test-1"),
            mine
        ));
    }
}
