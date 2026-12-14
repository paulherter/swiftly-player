//! u2-14: a download starts the moment it is added, with no tick and no clock between the tap and the transfer.
//! The first read of the desktop trace (`SWIFTLY_DL_TRACE=1`, engine built to first address) showed 4.5 s, but that was
//! the time between the engine being built (the sheet opens) and the tap; the tap to `RequestAddress` is the same
//! millisecond. The machine has no timer and no clock input, so this test keeps it that way: every step below is one
//! `handle` call, and the only thing the machine may wait for is a missing network answer under "Wi-Fi only".

#![allow(clippy::expect_used)]

use crate::common;

use std::collections::HashMap;

use common::*;
use swiftly_downloads::{DownloadManagerState, Effect, Intent};

fn signed_in(only_over_wlan: bool) -> DownloadManagerState {
    let mut m = DownloadManagerState::new(1_000, only_over_wlan, false, Box::new(Fake));
    m.handle(Intent::SignIn {
        account: Some("u1".into()),
        stored: vec![],
        client: true,
    });
    m.handle(Intent::RunningTransfers(vec![]));
    m
}

fn add(m: &mut DownloadManagerState, id: &str) -> Vec<Effect> {
    m.handle(Intent::Add {
        items: vec![entry(id)],
        images: HashMap::new(),
        check_space: false,
    })
}

fn request(fx: &[Effect]) -> Option<(String, i64)> {
    fx.iter().find_map(|e| match e {
        Effect::RequestAddress { id, generation, .. } => Some((id.clone(), *generation)),
        _ => None,
    })
}

fn starts(m: &mut DownloadManagerState, fx: &[Effect]) -> bool {
    let (id, generation) = request(fx).expect("the add asks for the address at once");
    m.handle(Intent::AddressReady {
        id,
        generation,
        address: "http://127.0.0.1:1/x".into(),
    })
    .iter()
    .any(|e| matches!(e, Effect::StartTransfer { .. }))
}

#[test]
fn an_added_title_asks_for_its_address_in_the_same_call_and_starts_on_the_answer() {
    for only_over_wlan in [false, true] {
        let mut m = signed_in(only_over_wlan);
        m.handle(Intent::NetworkChanged {
            wlan: true,
            none: false,
        });
        let fx = add(&mut m, "re1");
        assert!(
            starts(&mut m, &fx),
            "wlan-only {only_over_wlan}: no tick between the add and the transfer"
        );
    }
}

#[test]
fn a_title_added_before_the_first_network_answer_starts_on_that_answer_not_on_a_tick() {
    let mut m = signed_in(true);
    let fx = add(&mut m, "re1");
    assert_eq!(
        request(&fx),
        None,
        "wlan-only waits for the first network answer"
    );
    let fx = m.handle(Intent::NetworkChanged {
        wlan: true,
        none: false,
    });
    assert!(
        starts(&mut m, &fx),
        "the first network answer starts it, no tick needed"
    );
}
