//! Which service this build talks to and which keys it believes. A released app knows exactly one service and only its
//! real key; without one, a release build that contains sharing does not compile.

use crate::SERVICE;

/// The public keys licences are signed with in the real service, by id. Id 0 signs the older keys (`SS1`, `SS2`) and
/// never a licence. Id 1 is the key the service went live with.
pub const PRODUCTION_KEYS: &[(u8, [u8; 32])] = &[(
    1,
    [
        0x10, 0x58, 0x99, 0x94, 0xc1, 0x41, 0x50, 0xc5, 0x5d, 0x18, 0x8b, 0xdb, 0x77, 0xd9, 0x8f,
        0x7b, 0x9d, 0x61, 0x27, 0x22, 0xa7, 0x07, 0xab, 0x9a, 0xbb, 0x85, 0xf5, 0xfa, 0x54, 0xc1,
        0x34, 0x8d,
    ],
)];

/// Public key 1 of the local test service (`Gemeinsam/plan-2212/teilen-testschluessel.txt`). Only a debug build that
/// talks to a service on this device believes it.
pub const TEST_KEY: [u8; 32] = [
    0x0c, 0xb8, 0x1b, 0xb6, 0x86, 0x27, 0x27, 0x16, 0x02, 0x79, 0x6a, 0x89, 0x44, 0x6c, 0x38, 0x5b,
    0x59, 0xd0, 0xb0, 0xdd, 0xd1, 0xc7, 0x5a, 0xcb, 0x2f, 0x34, 0x09, 0x5d, 0x93, 0xf3, 0xe6, 0xc8,
];

/// Whether an app with these keys may be released: at least one, none of them the test key, none with the old id 0.
#[cfg(any(
    test,
    all(not(debug_assertions), any(feature = "give", feature = "receive"))
))]
const fn releasable(keys: &[(u8, [u8; 32])]) -> bool {
    let mut at = 0;
    while at < keys.len() {
        let (id, key) = &keys[at];
        let mut same = 0;
        while same < 32 && key[same] == TEST_KEY[same] {
            same += 1;
        }
        if *id == 0 || same == 32 {
            return false;
        }
        at += 1;
    }
    !keys.is_empty()
}

#[cfg(all(not(debug_assertions), any(feature = "give", feature = "receive")))]
const _: () = assert!(
    releasable(PRODUCTION_KEYS),
    "a release build with sharing needs the real public key in PRODUCTION_KEYS (never the test key)"
);

// Apple devices only give (they buy in the App Store); the side that shows a code never gets into an app of the App Store. On the
// Mac itself a debug build may contain it (the tests run there), and the Mac app from the website (`outside-store`), to which
// Apple sells nothing.
#[cfg(all(
    feature = "receive",
    target_vendor = "apple",
    any(not(target_os = "macos"), not(debug_assertions)),
    not(all(
        feature = "outside-store",
        any(target_os = "macos", target_abi = "macabi")
    ))
))]
compile_error!(
    "the feature `receive` is not for Apple devices: build the core for them with `give` only"
);

/// The address of the service. A debug build takes a local one from `SWIFTLY_PASS_SERVICE=http://127.0.0.1:PORT`.
pub fn address() -> String {
    #[cfg(debug_assertions)]
    if let Some(local) = local(std::env::var("SWIFTLY_PASS_SERVICE").ok()) {
        return local;
    }
    SERVICE.to_owned()
}

/// Only this device itself: a debug build never sends anything to another machine by a typing slip.
#[cfg(debug_assertions)]
fn local(value: Option<String>) -> Option<String> {
    let url = swiftly_net::Url::parse(&value?).ok()?;
    matches!(url.host_str(), Some("127.0.0.1" | "localhost")).then(|| url.to_string())
}

/// The keys licences are checked with. A debug build that talks to a local service takes the test key and licences of
/// test purchases instead.
#[cfg(feature = "receive")]
pub fn trust() -> crate::key::Trust {
    #[cfg(debug_assertions)]
    if address() != SERVICE {
        return crate::key::Trust {
            keys: vec![(1, TEST_KEY)],
            test: true,
        };
    }
    crate::key::Trust::production()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(debug_assertions)]
    #[test]
    fn only_this_device_can_stand_in_for_the_service() {
        let local = |v: &str| local(Some(v.to_owned()));
        assert!(local("http://127.0.0.1:8790").is_some());
        assert!(local("http://localhost:8790").is_some());
        assert_eq!(local("https://example.com"), None);
        assert_eq!(local("http://127.0.0.1.example.com"), None);
        assert_eq!(local("nonsense"), None);
    }

    /// The rule behind the compile-time lock. The lock itself shows with
    /// `cargo check --release -p swiftly-licence --features give`, which must fail with an empty list or the test key.
    #[test]
    fn a_release_needs_a_real_key_and_never_takes_the_test_key() {
        let real = [9u8; 32];
        assert!(!releasable(&[]));
        assert!(!releasable(&[(1, TEST_KEY)]));
        assert!(!releasable(&[(1, real), (2, TEST_KEY)]));
        assert!(!releasable(&[(0, real)]));
        assert!(releasable(&[(1, real)]));
        assert!(PRODUCTION_KEYS.is_empty() || releasable(PRODUCTION_KEYS));
    }
}
