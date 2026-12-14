//! u2-2b: the server dies while four episodes are queued. Replays what the desktop really hands the machine
//! (recorded in the running Linux app with `SWIFTLY_DL_TRACE=1`, kill of the server 3 s into the first file):
//! the address always comes (Jellyfin builds it without a request), then the TRANSFER fails without resume data,
//! first "Die Verbindung zum Server ist abgebrochen.", then "Unter dieser Adresse ist kein Server erreichbar."
//! for every further start. No title may end as an error: the first one waits, the queue stops, and when the
//! server answers again all four finish.

#![allow(clippy::expect_used)]

use crate::common;

use std::collections::HashMap;

use common::*;
use swiftly_downloads::{DownloadManagerState, DownloadState, Effect, Intent, TaskParts};

const BROKE: &str = "Die Verbindung zum Server ist abgebrochen.";
const NO_SERVER: &str = "Unter dieser Adresse ist kein Server erreichbar.";
const IDS: [&str; 4] = ["re1", "re2", "re3", "re4"];

fn request(fx: &[Effect]) -> Option<(String, i64)> {
    fx.iter().find_map(|e| match e {
        Effect::RequestAddress { id, generation, .. } => Some((id.clone(), *generation)),
        _ => None,
    })
}

/// The address answer the desktop gives at once, then the transfer the machine starts for it.
fn address(m: &mut DownloadManagerState, fx: &[Effect]) -> Option<TaskParts> {
    let (id, generation) = request(fx)?;
    m.handle(Intent::AddressReady {
        id,
        generation,
        address: "http://127.0.0.1:42893/x".into(),
    })
    .into_iter()
    .find_map(|e| match e {
        Effect::StartTransfer { parts, .. } => Some(parts),
        _ => None,
    })
}

fn errors(m: &DownloadManagerState) -> Vec<String> {
    IDS.iter()
        .filter(|id| m.item(id).expect("queued").state == DownloadState::Error)
        .map(|id| (*id).to_owned())
        .collect()
}

#[test]
fn a_server_that_dies_mid_transfer_fails_no_title_and_all_finish_when_it_is_back() {
    let mut m = DownloadManagerState::new(1_000, false, false, Box::new(Fake));
    m.handle(Intent::SignIn {
        account: Some("u1".into()),
        stored: vec![],
        client: true,
    });
    m.handle(Intent::RunningTransfers(vec![]));
    let fx = m.handle(Intent::Add {
        items: IDS.iter().map(|id| entry(id)).collect(),
        images: HashMap::new(),
        check_space: false,
    });
    let parts = address(&mut m, &fx).expect("re1 starts");
    assert_eq!(parts.id, "re1");

    // The server dies: the running transfer breaks off.
    let mut fx = m.handle(Intent::TransferFailed {
        parts,
        reason: BROKE.into(),
        resume: None,
    });
    assert_eq!(errors(&m), Vec::<String>::new(), "the first title waits");
    assert_eq!(
        request(&fx),
        None,
        "the queue stops: no other title is tried"
    );

    // The server stays away: every new try (here the app's own next look) is refused.
    for _ in 0..6 {
        if request(&fx).is_none() {
            fx = m.handle(Intent::Tick);
        }
        let Some(parts) = address(&mut m, &fx) else {
            break;
        };
        fx = m.handle(Intent::TransferFailed {
            parts,
            reason: NO_SERVER.into(),
            resume: None,
        });
        assert_eq!(
            errors(&m),
            Vec::<String>::new(),
            "nothing fails while the server is away"
        );
    }

    // The server is back: one after the other loads to the end.
    let mut fx = m.handle(Intent::Tick);
    for _ in 0..IDS.len() {
        let parts = address(&mut m, &fx).expect("the next title starts");
        fx = m.handle(Intent::TransferFinished {
            parts,
            worked: true,
            real_size: Some(1_000),
        });
    }
    let done: Vec<_> = IDS
        .iter()
        .filter(|id| m.item(id).expect("queued").state == DownloadState::Done)
        .collect();
    assert_eq!(done.len(), 4, "all four finish: {:?}", errors(&m));
}
