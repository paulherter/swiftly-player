//! The network watcher of the downloads: the Mac app listens to `NWPathMonitor`; the desktop asks a [`NetworkWatcher`]
//! from time to time and tells the download machine (`Intent::NetworkChanged`) when the answer changed. The machine
//! then shows "Wartet auf Netz" and picks the waiting titles up again when the network returns.
//!
//! The answers of the servers come first ([`swiftly_net::Reach`]); whether there still is a way to them, or to the internet
//! where no server answered, the routing table says: a UDP socket "connected" to an address sends nothing and fails at once
//! without a route. That is the same on Windows and Linux. Whether a connection is metered is unknown on every platform here, and
//! unknown counts as allowed: `wlan` is true whenever there is a connection, so "Nur über WLAN" never blocks a
//! desktop that has a network.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime};

use crate::downloads_screen::Dyn;
use swiftly_downloads::Intent;
use swiftly_vm::{DownloadsIntent, DownloadsVm};

/// What the platform knows about the connection (`NWPath`: Wi-Fi or cable, none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetState {
    /// Wi-Fi or cable (not metered as far as known).
    pub wlan: bool,
    /// No connection at all.
    pub none: bool,
}

impl NetState {
    /// Connected, not metered.
    pub const ONLINE: NetState = NetState {
        wlan: true,
        none: false,
    };
    /// No connection.
    pub const OFFLINE: NetState = NetState {
        wlan: false,
        none: true,
    };
}

/// Reports the connection. Cheap enough to call every few seconds.
pub trait NetworkWatcher: Send + Sync {
    /// The state right now.
    fn state(&self) -> NetState;
}

/// The real watcher of the platform.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemWatcher;

impl NetworkWatcher for SystemWatcher {
    fn state(&self) -> NetState {
        if swiftly_net::reach().online(way_out) {
            NetState::ONLINE
        } else {
            NetState::OFFLINE
        }
    }
}

/// Whether the routing table has a way to `to`. Nothing is sent.
fn way_out(to: SocketAddr) -> bool {
    let bind = if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    UdpSocket::bind(bind).is_ok_and(|s| s.connect(to).is_ok())
}

/// The addresses this device goes out with (IPv4, IPv6); `None` without a way out. Nothing is sent for it.
pub type Outward = [Option<IpAddr>; 2];

fn outward() -> Outward {
    let from = |bind: &str, to: &str| {
        let socket = UdpSocket::bind(bind).ok()?;
        socket.connect(to).ok()?;
        socket.local_addr().ok().map(|at| at.ip())
    };
    [
        from("0.0.0.0:0", "1.1.1.1:53"),
        from("[::]:0", "[2606:4700:4700::1111]:53"),
    ]
}

/// How often the device's own address is looked at.
const LOOK: Duration = Duration::from_secs(2);

/// Notices that the device is in another network: its own address is another one, or it slept meanwhile. A network that gives
/// it the same address without a gap is not noticed; there the proof of a Plex server at home ends by itself.
#[derive(Debug, Default)]
pub struct MoveWatch {
    last: Option<(Outward, SystemTime)>,
}

impl MoveWatch {
    /// Whether the network may have changed since the last look. The first look never says so.
    pub fn moved(&mut self, outward: Outward, now: SystemTime) -> bool {
        let Some((before, then)) = self.last.replace((outward, now)) else {
            return false;
        };
        // A clock that was set back counts as well.
        let slept = now.duration_since(then).map_or(true, |gap| gap > LOOK * 5);
        before != outward || slept
    }
}

/// Tells the core about every change of network, for as long as the app runs.
pub async fn report_moves() {
    let mut watch = MoveWatch::default();
    loop {
        if watch.moved(outward(), SystemTime::now()) {
            swiftly_vm::network_changed();
        }
        tokio::time::sleep(LOOK).await;
    }
}

/// Remembers the last answer and forwards changes.
#[derive(Debug, Default)]
pub struct Pump {
    last: Option<NetState>,
}

impl Pump {
    /// A pump that has not reported yet (the first poll always reports).
    pub fn new() -> Pump {
        Pump::default()
    }

    /// Asks `watcher` and, when the answer is new, sends `NetworkChanged` to `vm`. True when something was sent.
    pub fn poll(&mut self, watcher: &dyn NetworkWatcher, vm: &DownloadsVm<Dyn>) -> bool {
        let now = watcher.state();
        if self.last == Some(now) {
            return false;
        }
        self.last = Some(now);
        let _ = vm.send(DownloadsIntent::Engine(Box::new(Intent::NetworkChanged {
            wlan: now.wlan,
            none: now.none,
        })));
        let _ = vm.send(DownloadsIntent::Engine(Box::new(Intent::Tick)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_watcher_answers() {
        let s = SystemWatcher.state();
        assert_eq!(s.none, !s.wlan);
    }

    /// Every machine has a way to itself. A plain socket is refused the broadcast address on Linux and Windows; macOS
    /// connects it. An address of one link without the name of the link leads nowhere on Linux and macOS.
    #[test]
    fn the_system_is_asked_for_a_way() {
        assert!(way_out(SocketAddr::from(([127, 0, 0, 1], 9))));
        if cfg!(not(target_vendor = "apple")) {
            assert!(!way_out(SocketAddr::from(([255, 255, 255, 255], 9))));
        }
        if cfg!(not(windows)) {
            assert!(!way_out(SocketAddr::from((
                [0xfe80, 0, 0, 0, 0, 0, 0, 1],
                9
            ))));
        }
    }

    /// Linux said "online" whatever happened. A process in a network namespace of its own has no network at all:
    /// `unshare -rn <test binary> --ignored --exact net_watch::tests::without_any_network_the_watcher_says_so`.
    #[test]
    #[ignore = "needs a process without any network: run it with --ignored under `unshare -rn`"]
    fn without_any_network_the_watcher_says_so() {
        assert_eq!(SystemWatcher.state(), NetState::OFFLINE);
    }

    /// Green: `cargo test -p swiftly-desktop --lib net_watch`.
    /// Red: `perl -pi -e 's/before != outward \|\| slept/false/' crates/swiftly-desktop/src/net_watch.rs`
    #[test]
    fn another_address_no_way_out_and_a_sleep_count_as_a_move() {
        let at = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + s);
        let home: Outward = [Some(IpAddr::from([192, 168, 1, 5])), None];
        let away: Outward = [Some(IpAddr::from([10, 0, 0, 7])), None];
        let mut watch = MoveWatch::default();
        assert!(!watch.moved(home, at(0)), "the first look");
        assert!(!watch.moved(home, at(2)));
        assert!(watch.moved(away, at(4)));
        assert!(!watch.moved(away, at(6)));
        assert!(watch.moved([None, None], at(8)));
        assert!(watch.moved(away, at(10)));
        assert!(watch.moved(away, at(600)), "it slept");
        assert!(watch.moved(away, at(300)), "the clock was set back");
        assert!(!watch.moved(away, at(302)));
    }
}
