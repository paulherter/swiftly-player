//! Guard: `SWIFTLY_TEST_PUBLIC_HOSTS` must not reach a release build (u7-9).
//!
//! An integration test links the library WITHOUT `cfg(test)`, so this sees what a shipped build sees.
//! `unsafe` is forbidden in the workspace, so the env var is set on a child process (this test binary
//! run again for the one marked test). Run: `cargo test --release -p swiftly-net --test test_hook_release_guard`.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use std::process::Command;
use swiftly_net::{HostKind, host_kind};

const CHILD: &str = "SWIFTLY_GUARD_CHILD";
const HOOKED: bool = cfg!(any(debug_assertions, feature = "test-hooks"));

fn run_child(test: &str) {
    let out = Command::new(std::env::current_exe().expect("test exe"))
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), test),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_TEST_PUBLIC_HOSTS", "10.0.2.2, example.local")
        .env(CHILD, "1")
        .output()
        .expect("spawn child");
    swiftly_test_support::assert_one_test_ran(&out);
    assert!(
        out.status.success(),
        "child failed:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn override_is_ignored_in_a_build_without_test_hooks() {
    if HOOKED {
        return; // debug / test-hooks build: covered by the test below
    }
    if std::env::var(CHILD).is_ok() {
        assert_eq!(
            host_kind("10.0.2.2"),
            HostKind::LocalNetwork,
            "override reachable in a release build"
        );
        assert_eq!(
            host_kind("example.local"),
            HostKind::LocalNetwork,
            "override reachable in a release build"
        );
    } else {
        run_child("override_is_ignored_in_a_build_without_test_hooks");
    }
}

#[test]
fn override_works_in_a_build_with_test_hooks() {
    if !HOOKED {
        return;
    }
    if std::env::var(CHILD).is_ok() {
        assert_eq!(host_kind("10.0.2.2"), HostKind::Public);
        assert_eq!(host_kind("EXAMPLE.local"), HostKind::Public);
        assert_eq!(
            host_kind("192.168.1.5"),
            HostKind::LocalNetwork,
            "unlisted hosts stay local"
        );
    } else {
        run_child("override_works_in_a_build_with_test_hooks");
    }
}
