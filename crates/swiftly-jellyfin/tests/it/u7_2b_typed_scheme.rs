//! u7-2b: the scheme guessed for an address typed WITHOUT one.
//!
//! `http` first only for what the scheme policy (`swiftly_net::host_kind`) calls the local network,
//! plus the home names of the old rule (`.lan`, `.home`, `.internal`, a bare name). A public IP
//! literal, in any spelling the URL parser accepts, starts on `https`: before, every dotted quad and
//! every IPv6 literal counted as "home" and the password went out over plain http without a question.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;
use swiftly_jellyfin::{is_home_network, normalize_server_url_string};

/// Typed without a scheme, public: must start on https.
const PUBLIC: &[&str] = &[
    // public IPv4, with port and path
    "8.8.8.8",
    "203.0.113.5:8096",
    "1.2.3.4/jellyfin",
    "93.184.216.34:8920/",
    // just outside each private range
    "9.255.255.255",
    "11.0.0.1",
    "172.15.255.255:8096",
    "172.32.0.1",
    "192.167.1.1",
    "192.169.0.1:8096",
    "169.253.0.1",
    "169.255.0.1",
    "100.63.255.255",
    "100.128.0.1:8096",
    "126.255.255.255",
    "128.0.0.1",
    // spellings the URL parser turns into a public IPv4
    "134744072",
    "0x08080808:8096",
    "010.0.0.1",
    "8.8.8.8.",
    // public IPv6, bare and bracketed, and a v4-mapped public address
    "2001:db8::1",
    "[2001:db8::1]:8096",
    "2606:4700:4700::1111",
    "[::ffff:8.8.8.8]:8096",
    "fec0::1",
    "fb00::1",
    // public names
    "example.com",
    "media.example.org:8096",
    "nas.local.example.com",
    "localhost.example.com",
    "media.home.arpa",
];

/// Typed without a scheme, local network or home name: starts on http, as before.
const LOCAL: &[&str] = &[
    "10.0.0.2",
    "10.255.255.255:8096",
    "172.16.0.1",
    "172.31.255.254:8096",
    "192.168.1.20:8096/jellyfin",
    "127.0.0.1:8096",
    "127.1.2.3",
    "169.254.10.1",
    "100.64.0.1:8096",
    "100.127.255.254",
    "::1",
    "[::1]:8096",
    "fe80::1",
    "fe80::1%en0",
    "[fe80::abcd]:8096",
    "fc00::1",
    "fd12:3456::9",
    "[fd00::5]:8096",
    "[::ffff:192.168.1.9]:8096",
    "localhost",
    "localhost:8096",
    "nas.local",
    "My-NAS.LOCAL:8096",
    "box.lan",
    "x.home:8096",
    "y.internal",
    "nas",
    "jellyfin:8096",
];

#[test]
fn a_public_address_typed_without_a_scheme_starts_on_https() {
    let mut wrong = Vec::new();
    for typed in PUBLIC {
        let url = normalize_server_url_string(typed);
        if !url.as_deref().is_some_and(|u| u.starts_with("https://")) || is_home_network(typed) {
            wrong.push(format!("{typed} -> {url:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "public addresses that start on plain http:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_local_address_typed_without_a_scheme_starts_on_http() {
    let mut wrong = Vec::new();
    for typed in LOCAL {
        let url = normalize_server_url_string(typed);
        if !url.as_deref().is_some_and(|u| u.starts_with("http://")) || !is_home_network(typed) {
            wrong.push(format!("{typed} -> {url:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "local addresses that no longer start on http:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_typed_scheme_is_never_changed() {
    for typed in [
        "http://8.8.8.8:8096",
        "https://192.168.1.20",
        "http://example.com",
        "https://nas",
    ] {
        let url = normalize_server_url_string(typed).expect("an address");
        assert_eq!(
            url.split("://").next(),
            typed.split("://").next(),
            "{typed}"
        );
    }
}

// ---- the test hook reaches the SAME decision (class F: a test environment must not lie) ----

const CHILD: &str = "SWIFTLY_U72B_CHILD";

/// `SWIFTLY_TEST_PUBLIC_HOSTS` marks a fixture address as public for the fallback question. The
/// guessed scheme has to follow it, otherwise a fixture run goes http first where production goes https.
#[test]
fn the_public_hosts_hook_also_decides_the_guessed_scheme() {
    if !cfg!(debug_assertions) {
        return; // the hook does not exist in a release build (swiftly-net test_hook_release_guard)
    }
    if std::env::var(CHILD).is_ok() {
        assert_eq!(
            normalize_server_url_string("127.0.0.2:18443").as_deref(),
            Some("https://127.0.0.2:18443")
        );
        assert_eq!(
            normalize_server_url_string("fx.local").as_deref(),
            Some("https://fx.local")
        );
        assert!(!is_home_network("127.0.0.2:18443"));
        // not listed: unchanged
        assert_eq!(
            normalize_server_url_string("127.0.0.3:18443").as_deref(),
            Some("http://127.0.0.3:18443")
        );
        return;
    }
    let out = Command::new(std::env::current_exe().expect("test exe"))
        .args([
            "--exact",
            &swiftly_test_support::test_name(
                module_path!(),
                "the_public_hosts_hook_also_decides_the_guessed_scheme",
            ),
            "--nocapture",
        ])
        .env("SWIFTLY_TEST_PUBLIC_HOSTS", "127.0.0.2, fx.local")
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
