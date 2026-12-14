//! u2-11: a successful address request must clear the "first failure" memory, so one later failure waits again.

#![allow(clippy::expect_used)]

use crate::common;

use std::collections::HashMap;

use common::*;
use swiftly_downloads::{DownloadManagerState, DownloadState, Effect, Intent};

fn request(fx: &[Effect]) -> (String, i64) {
    fx.iter()
        .find_map(|e| match e {
            Effect::RequestAddress { id, generation, .. } => Some((id.clone(), *generation)),
            _ => None,
        })
        .expect("a RequestAddress")
}

fn fail(m: &mut DownloadManagerState, fx: &[Effect]) {
    let (id, generation) = request(fx);
    m.handle(Intent::AddressFailed {
        id,
        generation,
        reason: swiftly_downloads::REASON_NO_ADDRESS.into(),
    });
}

#[test]
fn one_failure_after_a_good_address_waits_again() {
    let mut m = DownloadManagerState::new(1_000, false, false, Box::new(Fake));
    m.handle(Intent::SignIn {
        account: Some("u1".into()),
        stored: vec![],
        client: true,
    });
    m.handle(Intent::RunningTransfers(vec![]));
    let fx = m.handle(Intent::Add {
        items: vec![entry("a")],
        images: HashMap::new(),
        check_space: false,
    });
    // First failure: waits.
    fail(&mut m, &fx);
    assert_eq!(m.item("a").expect("a").state, DownloadState::Waits);
    // The retry gets its address and loads.
    let fx = m.handle(Intent::Tick);
    let (id, generation) = request(&fx);
    m.handle(Intent::AddressReady {
        id,
        generation,
        address: "https://srv/x".into(),
    });
    // The user halts and resumes: a new request goes out.
    m.handle(Intent::Halt("a".into()));
    let fx = m.handle(Intent::Resume("a".into()));
    // One new failure: the server is down again, the title must wait, not end as an error.
    fail(&mut m, &fx);
    assert_eq!(m.item("a").expect("a").state, DownloadState::Waits);
}
