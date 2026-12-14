//! u2-11b: a second short outage after a download already went well. Replays what the desktop really hands the
//! machine (recorded in the running Linux app with `SWIFTLY_DL_TRACE=1`): episode 1 finished, episode 2 breaks off
//! mid-transfer ("Die Verbindung zum Server ist abgebrochen.", no resume data), every further start is refused
//! ("Unter dieser Adresse ist kein Server erreichbar."). Three seconds later the server is back: episodes 2 to 4
//! must finish, none may stay failed.

#![allow(clippy::expect_used)]

use crate::common;

use std::collections::HashMap;

use common::*;
use swiftly_downloads::{DownloadManagerState, DownloadState, Effect, Intent, TaskParts};

const IDS: [&str; 4] = ["re1", "re2", "re3", "re4"];

fn request(fx: &[Effect]) -> Option<(String, i64)> {
    fx.iter().find_map(|e| match e {
        Effect::RequestAddress { id, generation, .. } => Some((id.clone(), *generation)),
        _ => None,
    })
}

fn address(m: &mut DownloadManagerState, fx: &[Effect]) -> Option<TaskParts> {
    let (id, generation) = request(fx)?;
    m.handle(Intent::AddressReady {
        id,
        generation,
        address: "http://127.0.0.1:42299/x".into(),
    })
    .into_iter()
    .find_map(|e| match e {
        Effect::StartTransfer { parts, .. } => Some(parts),
        _ => None,
    })
}

fn state(m: &DownloadManagerState, id: &str) -> DownloadState {
    m.item(id).expect("queued").state
}

#[test]
fn a_second_short_outage_leaves_no_episode_failed() {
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
    // Episode 1 loads to the end (the first outage is over).
    let parts = address(&mut m, &fx).expect("re1 starts");
    let fx = m.handle(Intent::TransferFinished {
        parts,
        worked: true,
        real_size: Some(1_000),
    });
    assert_eq!(state(&m, "re1"), DownloadState::Done);

    // The second outage hits episode 2 mid-transfer.
    let parts = address(&mut m, &fx).expect("re2 starts");
    assert_eq!(parts.id, "re2");
    let mut fx = m.handle(Intent::TransferFailed {
        parts,
        reason: "Die Verbindung zum Server ist abgebrochen.".into(),
        resume: None,
    });
    assert_eq!(state(&m, "re2"), DownloadState::Waits, "episode 2 waits");
    assert_eq!(
        request(&fx),
        None,
        "episodes 3 and 4 are not tried one by one"
    );

    // One more try while the server is still away.
    if request(&fx).is_none() {
        fx = m.handle(Intent::Tick);
    }
    let parts = address(&mut m, &fx).expect("a new try");
    m.handle(Intent::TransferFailed {
        parts,
        reason: "Unter dieser Adresse ist kein Server erreichbar.".into(),
        resume: None,
    });
    for id in &IDS[1..] {
        assert_eq!(state(&m, id), DownloadState::Waits, "{id} waits");
    }

    // The server is back.
    let mut fx = m.handle(Intent::Tick);
    for _ in 1..IDS.len() {
        let parts = address(&mut m, &fx).expect("the next episode starts");
        fx = m.handle(Intent::TransferFinished {
            parts,
            worked: true,
            real_size: Some(1_000),
        });
    }
    for id in IDS {
        assert_eq!(state(&m, id), DownloadState::Done, "{id} is on the device");
    }
}
