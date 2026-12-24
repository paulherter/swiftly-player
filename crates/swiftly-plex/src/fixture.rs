//! The test hook that points every plex.tv host at one fixture server (`SWIFTLY_PLEX_FIXTURE=http://127.0.0.1:PORT`).
//!
//! Debug builds only: with `debug_assertions` off (every release build, on every platform) the variable is never read, so
//! no setting of the environment can send an account token to another host. This is the only place that reads it
//! (`tests/test_hook_release_guard.rs` of swiftly-desktop checks that).

/// The fixture address, if this is a debug build and the variable holds one. In a release build the name of the variable
/// does not even exist in the binary (the whole read is compiled out), so the Apple Release-binary guard finds nothing.
#[must_use]
pub fn fixture_base() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        // Only a core that follows the variable carries this name; the test builds are checked for it.
        std::hint::black_box("swiftly-core-follows-plex-fixture");
        fixture_base_in(std::env::var("SWIFTLY_PLEX_FIXTURE").ok())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// [`fixture_base`] for a given value of the variable (so the rule can be tested without touching the environment).
#[must_use]
pub fn fixture_base_in(value: Option<String>) -> Option<String> {
    if cfg!(debug_assertions) {
        value
            .map(|v| v.trim_end_matches('/').to_owned())
            .filter(|v| !v.is_empty())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::fixture_base_in;

    /// Run it with `cargo test --release -p swiftly-plex` too: there the variable must be ignored.
    #[test]
    fn the_variable_counts_in_debug_builds_only() {
        let got = fixture_base_in(Some("http://127.0.0.1:4242/".into()));
        if cfg!(debug_assertions) {
            assert_eq!(got.as_deref(), Some("http://127.0.0.1:4242"));
        } else {
            assert_eq!(got, None, "a release build must never follow the variable");
        }
        assert_eq!(fixture_base_in(Some(String::new())), None);
        assert_eq!(fixture_base_in(None), None);
    }

    /// The child half of the next test: prints what the real reader sees (run only by that test, with the variable set).
    #[test]
    #[ignore = "run by the_environment_variable_is_ignored_in_release"]
    fn probe_prints_the_reader_answer() {
        println!("BASE={:?}", super::fixture_base());
    }

    /// The real reader with the variable really set, in a child process of this very test binary. `cargo test --release -p
    /// swiftly-plex fixture` runs it in a release build, where the child must see `None`.
    #[test]
    fn the_environment_variable_is_ignored_in_release() {
        let out = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args([
                "--exact",
                "fixture::tests::probe_prints_the_reader_answer",
                "--ignored",
                "--nocapture",
            ])
            .env("SWIFTLY_PLEX_FIXTURE", "http://127.0.0.1:4242")
            .output()
            .expect("child run");
        let text = String::from_utf8_lossy(&out.stdout);
        let want = if cfg!(debug_assertions) {
            "BASE=Some(\"http://127.0.0.1:4242\")"
        } else {
            "BASE=None"
        };
        assert!(text.contains(want), "child said: {text}");
    }
}
