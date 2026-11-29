//! When may a sign-in fall back from https to plain http (u7-9)?
//!
//! Only after "nothing listens" ([`ErrorKind::fallback_pays_off`]), and then only on the local
//! network. For any other host the core asks once ([`SchemeFallback::AskInsecure`]) and keeps the
//! answer per server on the device. A certificate or TLS failure never gets here: it is not a
//! "nothing listens" error.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::ErrorKind;

/// Where a host name or address lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKind {
    /// RFC1918, link-local, ULA, CGNAT/Tailscale, loopback, `localhost`, `*.local`.
    LocalNetwork,
    /// Anything else, including names that merely look private.
    Public,
}

/// The user's stored answer for one server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsecureChoice {
    /// "Connect anyway".
    Allow,
    /// "Cancel". Never stored, it only withdraws the entry (`choice_put`). Legacy-ignored in
    /// the fallback: a "decline" left by an older version asks again, like no answer.
    Decline,
}

/// What a failed https attempt of a scheme-less address leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeFallback {
    /// Show the first error; nothing else is tried.
    Stop,
    /// Try http now.
    TryHttp,
    /// The server is not encrypted and not local, and no answer is stored: the core state
    /// `InsecureServer`; the shell shows the prompt.
    AskInsecure,
}

/// Classifies a host (no scheme, no port; brackets around IPv6 are fine).
///
/// 100.64.0.0/10 (CGNAT, i.e. Tailscale) counts as the local network on purpose (FX-u7-9): Tailnet
/// traffic is WireGuard-encrypted, so http over a Tailnet address is not cleartext on the wire. The
/// residual risk is an ISP's carrier-grade NAT, where a media server is practically never reached by
/// a typed 100.64 address.
pub fn host_kind(host: &str) -> HostKind {
    kind(host, false)
}

/// Does an address typed WITHOUT a scheme start on plain http (u7-2b)? `host` is the host the URL
/// parser read from it, so every spelling of an IP (`134744072`, `0x08080808`) arrives as the address
/// it really is.
///
/// Yes for the local network of [`host_kind`] and for the home names a certificate is unlikely on
/// (`.lan`, `.home`, `.internal`, a bare name). Never for a public IP literal: that starts on https,
/// and plain http needs the `InsecureServer` answer ([`scheme_fallback`]). Same function, same test
/// hook as the fallback, so a fixture run cannot take another road than production.
pub fn starts_on_http(host: &str) -> bool {
    kind(host, true) == HostKind::LocalNetwork
}

/// The ONE classification. `home_names`: also count the home names of the typed-address guess.
fn kind(host: &str, home_names: bool) -> HostKind {
    let name = host.trim().trim_start_matches('[').trim_end_matches(']');
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    if name.is_empty() {
        return HostKind::Public;
    }
    #[cfg(any(test, debug_assertions, feature = "test-hooks"))]
    if test_public_override(&name) {
        return HostKind::Public;
    }
    if name == "localhost" || name.ends_with(".local") {
        return HostKind::LocalNetwork;
    }
    match name.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => v4_kind(ip),
        Ok(IpAddr::V6(ip)) => match ip.to_ipv4_mapped() {
            Some(v4) => v4_kind(v4),
            None => v6_kind(ip),
        },
        Err(_) if home_names && is_home_name(&name) => HostKind::LocalNetwork,
        Err(_) => HostKind::Public,
    }
}

/// A name that only a home network resolves: no dot at all, or `.lan`, `.home`, `.internal`. Anything
/// made of digits and dots is a (possibly odd) IP spelling and never a home name.
fn is_home_name(name: &str) -> bool {
    if name.chars().all(|c| c.is_ascii_digit() || c == '.') || name.starts_with("0x") {
        return false;
    }
    !name.contains('.')
        || [".lan", ".home", ".internal"]
            .iter()
            .any(|s| name.ends_with(s))
}

/// TEST BUILDS ONLY. `SWIFTLY_TEST_PUBLIC_HOSTS=a,b` marks those hosts as public, so a fixture on a local
/// address (the emulator's `10.0.2.2`) can exercise the "not local" prompt. The function does not exist
/// in a release build without the `test-hooks` feature.
#[cfg(any(test, debug_assertions, feature = "test-hooks"))]
fn test_public_override(name: &str) -> bool {
    std::env::var("SWIFTLY_TEST_PUBLIC_HOSTS")
        .is_ok_and(|list| list.split(',').any(|h| h.trim().eq_ignore_ascii_case(name)))
}

fn v4_kind(ip: Ipv4Addr) -> HostKind {
    let [a, b, ..] = ip.octets();
    let local = ip.is_private()
        || ip.is_link_local()
        || ip.is_loopback()
        || (a == 100 && (64..=127).contains(&b));
    if local {
        HostKind::LocalNetwork
    } else {
        HostKind::Public
    }
}

fn v6_kind(ip: Ipv6Addr) -> HostKind {
    let first = ip.segments()[0];
    let local = ip.is_loopback()
        || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
        || (first & 0xfe00) == 0xfc00; // ULA fc00::/7
    if local {
        HostKind::LocalNetwork
    } else {
        HostKind::Public
    }
}

/// The ONE decision for the http fallback.
pub fn scheme_fallback(
    error: &ErrorKind,
    host: &str,
    stored: Option<InsecureChoice>,
) -> SchemeFallback {
    if !error.fallback_pays_off() {
        return SchemeFallback::Stop;
    }
    if host_kind(host) == HostKind::LocalNetwork {
        return SchemeFallback::TryHttp;
    }
    match stored {
        Some(InsecureChoice::Allow) => SchemeFallback::TryHttp,
        Some(InsecureChoice::Decline) | None => SchemeFallback::AskInsecure,
    }
}
