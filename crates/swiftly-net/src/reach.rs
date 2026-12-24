//! Whether this device has a network at all, told from what the servers answered.
//!
//! Every request of [`crate::ReqwestTransport`] leaves its result here: which address answered for a host, or that the host
//! did not answer. A host whose last request was answered and that still has a way out is proof of a network, also of one
//! without the internet. Only where no server proves it, the way to the internet decides ([`Reach::online`]). A server that
//! is switched off is therefore not "no network", as with `NWPathMonitor` on Apple.

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::ErrorKind;

/// Public addresses that stand for "the internet"; nothing is sent to them.
const INTERNET: [SocketAddr; 2] = [
    SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 53),
    SocketAddr::new(
        std::net::IpAddr::V6(Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111)),
        53,
    ),
];

/// The last result of every host that was asked.
#[derive(Debug, Default)]
pub struct Reach {
    /// The address that answered for a host; a host that did not answer the last time is not in it.
    answered: Mutex<HashMap<String, SocketAddr>>,
}

impl Reach {
    /// `host` answered from `peer`, whatever the status was.
    pub fn answered(&self, host: &str, peer: SocketAddr) {
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(host.to_owned(), peer);
    }

    /// A request to `host` ended in `error`. Only one that did not get through takes the proof away.
    pub fn failed(&self, host: &str, error: &ErrorKind) {
        if matches!(error, ErrorKind::Network { .. } | ErrorKind::Transport(_)) {
            self.answered
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(host);
        }
    }

    /// Whether there is a network. `way_out` says whether the device has a way to an address now; it must not send anything.
    pub fn online(&self, way_out: impl Fn(SocketAddr) -> bool) -> bool {
        let peers: Vec<SocketAddr> = self
            .answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .copied()
            .collect();
        peers.into_iter().chain(INTERNET).any(way_out)
    }
}

/// The results of this app's requests.
pub fn reach() -> &'static Reach {
    static REACH: OnceLock<Reach> = OnceLock::new();
    REACH.get_or_init(Reach::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: SocketAddr =
        SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)), 8096);

    #[test]
    fn a_server_that_answered_proves_the_network_until_it_does_not() {
        let gone = ErrorKind::Network { code: -1004 };
        let nowhere = |_: SocketAddr| false;
        let only_home = |to: SocketAddr| to == SERVER;
        let only_internet = |to: SocketAddr| to != SERVER;

        let r = Reach::default();
        assert!(!r.online(nowhere), "no way out at all");
        assert!(r.online(only_internet), "the internet is enough");
        assert!(!r.online(only_home), "no server answered yet");

        r.answered("server", SERVER);
        assert!(r.online(only_home), "a network without the internet");
        assert!(!r.online(nowhere), "the cable was pulled after the answer");

        r.failed("another", &gone);
        assert!(r.online(only_home), "another server says nothing about it");
        r.failed("server", &ErrorKind::Cancelled);
        assert!(r.online(only_home), "a request given up says nothing");
        r.failed("server", &gone);
        assert!(!r.online(only_home), "it does not answer any more");
        assert!(
            r.online(only_internet),
            "a server that is off is not \"no network\""
        );
    }
}
