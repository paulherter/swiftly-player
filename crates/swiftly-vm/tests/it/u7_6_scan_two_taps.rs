//! u7-6: two quick taps on "Mediathek scannen" on the administrator's server page must send one
//! scan. Today nothing remembers that the scan is on its way, so the server gets two.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use common::account;
use common::script::{Script, host, wait_for};
use swiftly_net::Method;
use swiftly_vm::{ServerAdminIntent, ServerAdminState, ServerAdminVm, Sleeper};

/// 10 ms between two live reads.
struct Ticks;

impl Sleeper for Ticks {
    fn sleep(&self, _seconds: f64) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let (tx, rx) = std::sync::mpsc::channel::<std::task::Waker>();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = done.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            d.store(true, std::sync::atomic::Ordering::SeqCst);
            while let Ok(w) = rx.try_recv() {
                w.wake();
            }
        });
        Box::pin(std::future::poll_fn(move |cx| {
            if done.load(std::sync::atomic::Ordering::SeqCst) {
                return std::task::Poll::Ready(());
            }
            let _ = tx.send(cx.waker().clone());
            // The thread may have finished between the check and the send.
            if done.load(std::sync::atomic::Ordering::SeqCst) {
                return std::task::Poll::Ready(());
            }
            std::task::Poll::Pending
        }))
    }
}

/// A server whose scan call takes 300 ms to answer (a real one takes about as long).
fn server() -> Arc<Script> {
    Script::new(|r| {
        if r.method == Method::Post && r.url.path() == "/Library/Refresh" {
            std::thread::sleep(Duration::from_millis(300));
        }
        match r.url.path() {
            "/System/Info" => Some(r#"{"ServerName":"lysnet","Version":"10.11.2"}"#.into()),
            "/Items/Counts" => Some(r#"{"MovieCount":1,"SeriesCount":1,"EpisodeCount":1}"#.into()),
            "/Items" => Some(r#"{"Items":[],"TotalRecordCount":0}"#.into()),
            "/Sessions" | "/ScheduledTasks" | "/System/Logs" => Some("[]".into()),
            p if p.starts_with("/JellyTwiggy/") => None,
            _ => Some("{}".into()),
        }
    })
}

fn scans(net: &Script) -> usize {
    net.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.path() == "/Library/Refresh")
        .count()
}

#[test]
fn two_taps_on_scan_send_one_scan() {
    let net = server();
    let vm = ServerAdminVm::new(net.clone(), host(), Arc::new(Ticks), &account("TOKEN")).unwrap();
    vm.send(ServerAdminIntent::Start);
    wait_for("the page", || {
        matches!(vm.part().state, ServerAdminState::Ready { .. })
    });

    // A double tap: the second one lands while the first request is still on its way.
    vm.send(ServerAdminIntent::Scan);
    vm.send(ServerAdminIntent::Scan);

    wait_for("the scan", || scans(&net) >= 1);
    std::thread::sleep(Duration::from_millis(1200));
    let sent = scans(&net);
    vm.send(ServerAdminIntent::Stop);
    assert_eq!(
        sent, 1,
        "a double tap sent {sent} library scans to the server"
    );
}
