//! Test-only helpers so that no test passes without checking (class F, "silent skips").
//!
//! * `skip!(reason)` ends a test early because the machine lacks something (env var, fixture, binary, GPU, font).
//!   It prints `SKIPPED (not checked): <reason>` and PANICS when `SWIFTLY_REQUIRE=1` (the full gate sets it), so a
//!   gate that must check cannot go green by skipping.
//! * `golden_write(path)` is the one place that decides whether a golden file may be written: only on an explicit
//!   bless (`SWIFTLY_BLESS=1`, or the older `UPDATE_GOLDENS`). A missing golden without a bless FAILS.
//! * `own_test_profile!(set)` gives a test executable a fresh folder for the app's settings before its first test runs.

use std::path::Path;

/// True when the environment variable is set to a non-empty value other than `0`.
fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

/// True while the gate demands that nothing is skipped (`SWIFTLY_REQUIRE=1`).
#[must_use]
pub fn require() -> bool {
    flag("SWIFTLY_REQUIRE")
}

/// Reports a skip: prints it, and panics when `SWIFTLY_REQUIRE=1`. Use through `skip!`.
///
/// # Panics
/// When `SWIFTLY_REQUIRE=1`.
pub fn skipped(reason: &str) {
    assert!(
        !require(),
        "SKIPPED (not checked) but SWIFTLY_REQUIRE=1 forbids skipping: {reason}"
    );
    println!("SKIPPED (not checked): {reason}");
    eprintln!("SKIPPED (not checked): {reason}");
}

/// Ends the current test (a function returning `()`) as "not checked". `skip!(None; "reason")` returns that value
/// instead, for helpers that return an `Option`.
#[macro_export]
macro_rules! skip {
    ($reason:expr $(,)?) => {{
        $crate::skipped(&::std::format!("{}", $reason));
        return;
    }};
    ($value:expr; $reason:expr $(,)?) => {{
        $crate::skipped(&::std::format!("{}", $reason));
        return $value;
    }};
}

/// The fresh folder of this test process below the temp folder, or `None` when the process already has one
/// (`SWIFTLY_CONFIG_DIR`: a test that runs itself again as a child) or is the child that proves the lock
/// (`SWIFTLY_TEST_WITHOUT_PROFILE`). Folders of earlier runs are removed after a day. Use through `own_test_profile!`.
#[must_use]
pub fn fresh_profile() -> Option<std::path::PathBuf> {
    const PREFIX: &str = "swiftly-test-profile-";
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some()
        || std::env::var_os("SWIFTLY_TEST_WITHOUT_PROFILE").is_some()
    {
        return None;
    }
    let temp = std::env::temp_dir();
    for old in std::fs::read_dir(&temp).into_iter().flatten().flatten() {
        let stale = old
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() > 86_400));
        if stale && old.file_name().to_string_lossy().starts_with(PREFIX) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    let dir = temp.join(format!("{PREFIX}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// Placed once in the root of a test executable: hands `$set` (a `fn(&Path)`) a fresh folder before `main`, so no test can
/// forget it. The test harness has no start hook of its own, hence the initialiser table of the executable.
///
/// `unsafe` here is the attribute that places one pointer in that table; no block runs unchecked code, and only test
/// executables contain it (`#[cfg(test)]` or a file below `tests/`).
#[macro_export]
macro_rules! own_test_profile {
    ($set:path) => {
        #[allow(unsafe_code)]
        mod own_test_profile {
            extern "C" fn choose() {
                if let Some(dir) = $crate::fresh_profile() {
                    $set(&dir);
                }
            }
            // SAFETY: the section is a list of C function pointers the system's start code calls once each, on one thread,
            // before `main`. The entry is exactly one such pointer to a function that lives as long as the program.
            // `choose` reads none of the arguments some systems pass, which the C calling convention allows, and a panic
            // in it ends the process instead of unwinding into the start code (`extern "C"`).
            #[used]
            #[cfg_attr(
                target_vendor = "apple",
                unsafe(link_section = "__DATA,__mod_init_func")
            )]
            #[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
            #[cfg_attr(
                not(any(target_vendor = "apple", windows)),
                unsafe(link_section = ".init_array")
            )]
            static AT_START: extern "C" fn() = choose;
        }
    };
}

/// True when a bless is requested explicitly (`SWIFTLY_BLESS=1` or `UPDATE_GOLDENS`).
#[must_use]
pub fn bless() -> bool {
    flag("SWIFTLY_BLESS") || std::env::var_os("UPDATE_GOLDENS").is_some()
}

/// Decides whether a golden may be (re)written: true only on an explicit bless. A golden that does not exist
/// without a bless fails the test: a first run must never turn green by writing its own reference.
///
/// # Panics
/// When the golden is missing and no bless was requested.
#[must_use]
pub fn golden_write(path: &Path) -> bool {
    if bless() {
        return true;
    }
    assert!(
        path.exists(),
        "golden {} is missing: a missing golden fails; record it on purpose with SWIFTLY_BLESS=1",
        path.display()
    );
    false
}

/// The full name libtest knows a test by, for a child run with `--exact`: the module path without the crate name, then the
/// test. A crate's integration tests are modules of one binary, so the bare function name matches nothing there, and a
/// child that ran 0 tests exits with success. Call it as `test_name(module_path!(), "the_test")`.
#[must_use]
pub fn test_name(module: &str, test: &str) -> String {
    match module.split_once("::") {
        Some((_, inner)) => format!("{inner}::{test}"),
        None => test.to_owned(),
    }
}

/// Fails unless the child test process ran exactly one test: libtest also exits with success when the filter matched none.
///
/// # Panics
/// When the child's output does not say that one test ran.
#[track_caller]
pub fn assert_one_test_ran(child: &std::process::Output) {
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(
        out.lines().any(|l| l.trim() == "running 1 test"),
        "the child process did not run exactly one test:\n{out}{}",
        String::from_utf8_lossy(&child.stderr)
    );
}

/// Runs the calling test again in a process of its own, for a test that changes process-wide state other tests of the same
/// binary read or write. `true` in the parent, which is done then; `false` where the body has to run:
/// `if alone(module_path!(), "the_test") { return; }`.
///
/// # Panics
/// When the child cannot start, failed, or did not run exactly one test.
#[must_use]
#[track_caller]
#[allow(clippy::expect_used)]
pub fn alone(module: &str, test: &str) -> bool {
    const CHILD: &str = "SWIFTLY_TEST_ALONE";
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let out = std::process::Command::new(std::env::current_exe().expect("the running test binary"))
        .args(["--exact", &test_name(module, test), "--nocapture"])
        .env(CHILD, "1")
        .output()
        .expect("the child test process");
    assert_one_test_ran(&out);
    assert!(
        out.status.success(),
        "{test} failed in its own process:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod child_run_tests {
    use super::{alone, assert_one_test_ran, test_name};
    use std::process::{Command, Output};

    fn child(name: &str) -> Output {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture", "--test-threads=1"])
            .output()
            .unwrap()
    }

    #[test]
    fn the_target_of_the_child_run() {}

    #[test]
    fn a_test_alone_runs_its_body_in_the_child_only() {
        if alone(
            module_path!(),
            "a_test_alone_runs_its_body_in_the_child_only",
        ) {
            return;
        }
        assert!(std::env::var_os("SWIFTLY_TEST_ALONE").is_some());
    }

    #[test]
    #[should_panic(expected = "did not run exactly one test")]
    fn a_wrong_name_alone_is_noticed() {
        let _ = alone(module_path!(), "no_such_test");
    }

    #[test]
    fn the_full_name_runs_the_one_test() {
        assert_one_test_ran(&child(&test_name(
            module_path!(),
            "the_target_of_the_child_run",
        )));
    }

    #[test]
    #[should_panic(expected = "did not run exactly one test")]
    fn a_name_without_its_module_is_noticed() {
        let out = child("the_target_of_the_child_run");
        assert!(out.status.success(), "libtest calls 0 tests a success");
        assert_one_test_ran(&out);
    }
}
