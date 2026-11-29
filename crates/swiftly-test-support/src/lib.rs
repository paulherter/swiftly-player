//! Test-only helpers so that no test passes without checking (class F, "silent skips").
//!
//! * `skip!(reason)` ends a test early because the machine lacks something (env var, fixture, binary, GPU, font).
//!   It prints `SKIPPED (not checked): <reason>` and PANICS when `SWIFTLY_REQUIRE=1` (the full gate sets it), so a
//!   gate that must check cannot go green by skipping.
//! * `golden_write(path)` is the one place that decides whether a golden file may be written: only on an explicit
//!   bless (`SWIFTLY_BLESS=1`, or the older `UPDATE_GOLDENS`). A missing golden without a bless FAILS.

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
