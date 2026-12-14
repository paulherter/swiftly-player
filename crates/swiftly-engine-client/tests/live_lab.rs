//! Live smoke test of the whole client against a real lab Engine. Ignored by default; run with
//! `cargo test -p swiftly-engine-client --test live_lab -- --ignored --nocapture`.
//! Needs `SWIFTLY_LAB_URL`, `SWIFTLY_LAB_USER`, `SWIFTLY_LAB_PASSWORD`; skips when one is unset.
//! Touches only that one account: progress is written on one item and its user data is restored.
//! Quick Connect approve and deny run only on codes this test started itself. Secrets are never
//! printed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::fmt::Debug;

use swiftly_engine_client::v1::play::{
    Capabilities, PlanRequest, PrepareRequest, ProgressRequest, StopRequest,
};
use swiftly_engine_client::v1::{Item, UserDataPatch};
use swiftly_engine_client::{EngineClient, EngineConfig, ItemsQuery};
use swiftly_net::ReqwestTransport;

fn config() -> EngineConfig {
    EngineConfig {
        device_id: "swiftly-live-smoke".into(),
        device_name: "Live smoke test".into(),
        client: "Swiftly Player".into(),
        client_version: "0.0.0-smoke".into(),
    }
}

fn caps() -> Capabilities {
    Capabilities {
        containers: vec!["mp4".into(), "mkv".into()],
        video_codecs: vec!["h264".into(), "hevc".into()],
        audio_codecs: vec!["aac".into(), "ac3".into()],
        subtitles: vec!["srt".into()],
        max_height: Some(2160),
        ..Capabilities::default()
    }
}

#[derive(Default)]
struct Report {
    failed: Vec<String>,
}

impl Report {
    fn step<T, E: Debug>(&mut self, name: &str, r: Result<T, E>) -> Option<T> {
        match r {
            Ok(v) => {
                println!("OK   {name}");
                Some(v)
            }
            Err(e) => {
                println!("FAIL {name}: {e:?}");
                self.failed.push(name.to_string());
                None
            }
        }
    }
}

#[tokio::test]
#[ignore = "needs a real lab Engine: SWIFTLY_LAB_URL, SWIFTLY_LAB_USER, SWIFTLY_LAB_PASSWORD"]
async fn every_call_against_the_lab_engine() {
    let (Ok(url), Ok(user), Ok(pass)) = (
        std::env::var("SWIFTLY_LAB_URL"),
        std::env::var("SWIFTLY_LAB_USER"),
        std::env::var("SWIFTLY_LAB_PASSWORD"),
    ) else {
        println!("SKIP: SWIFTLY_LAB_URL / SWIFTLY_LAB_USER / SWIFTLY_LAB_PASSWORD not set");
        return;
    };
    // A new device has its own id: the Engine keeps one session per device id.
    let new_client = |device_id: &str| {
        let mut cfg = config();
        cfg.device_id = device_id.into();
        EngineClient::new(ReqwestTransport::new().unwrap(), &url, cfg).unwrap()
    };
    let c = new_client("swiftly-live-smoke");
    let mut rep = Report::default();

    rep.step("system", c.system().await);
    let login = rep.step("login", c.login(&user, Some(&pass)).await);
    assert!(login.is_some(), "login failed, nothing else can run");
    rep.step("me", c.me().await);
    rep.step("libraries", c.libraries().await);
    rep.step("home", c.home(Some(5)).await);

    let page = rep.step(
        "items",
        c.items(&ItemsQuery {
            recursive: Some(true),
            limit: Some(60),
            ..ItemsQuery::default()
        })
        .await,
    );
    // One item with a file to play: movies and episodes first.
    let candidates: Vec<Item> = page.map(|p| p.items).unwrap_or_default();
    let pick: Option<Item> = candidates
        .iter()
        .find(|i| !i.files.is_empty() && i.user_data.is_some())
        .cloned();
    let Some(pick) = pick else {
        println!("FAIL no playable item found in the first 60 items");
        panic!("no playable item");
    };
    let id = pick.id;
    let item = rep.step("item", c.item(&id).await);
    let original = rep.step("user_data", c.user_data(&id).await);

    // Set, read back, restore.
    if let Some(orig) = &original {
        let set = UserDataPatch {
            played: Some(!orig.played),
            is_favorite: Some(!orig.is_favorite),
            position_ms: Some(12_345),
        };
        let after = rep.step("patch_user_data(set)", c.patch_user_data(&id, &set).await);
        if let Some(after) = after.filter(|a| {
            a.played == orig.played || a.is_favorite == orig.is_favorite || a.position_ms != 12_345
        }) {
            println!("FAIL patch_user_data(set) did not change the state: {after:?}");
            rep.failed.push("patch_user_data(set) effect".into());
        }
    }

    // People, person, extras on the same item.
    let people = rep.step("people", c.people(&id).await);
    let mut who = people.and_then(|p| p.people.into_iter().next());
    // The picked item may have no cast: look at a few others (read-only).
    for other in candidates.iter().take(30) {
        if who.is_some() {
            break;
        }
        who = c
            .people(&other.id)
            .await
            .ok()
            .and_then(|p| p.people.into_iter().next());
    }
    if let Some(p) = who {
        rep.step("person", c.person(&p.id).await);
    } else {
        println!("SKIP person: no item of the first 30 has people");
    }
    rep.step("extras", c.extras(&id).await);
    let word: String = pick.title.chars().take(4).collect();
    rep.step("search", c.search(&word, &[], Some(10)).await);
    rep.step("sync", c.sync(None, Some(20)).await);

    // Playback on the one item.
    let cap_id = rep.step(
        "playback_capabilities",
        c.playback_capabilities(&caps()).await,
    );
    let prep = rep.step(
        "playback_prepare",
        c.playback_prepare(&PrepareRequest {
            item_id: id,
            file_id: None,
        })
        .await,
    );
    let plan = rep.step(
        "playback_plan",
        c.playback_plan(&PlanRequest {
            item_id: id,
            file_id: prep.as_ref().map(|p| p.file_id),
            play_session_id: prep.as_ref().map(|p| p.play_session_id.clone()),
            capabilities_id: cap_id.map(|c| c.capabilities_id),
            capabilities: None,
            start_ms: Some(0),
            audio_index: None,
            subtitle_index: None,
            max_bitrate_kbps: None,
        })
        .await,
    );
    if let Some(plan) = &plan {
        let sid = &plan.play_session_id;
        rep.step(
            "playback_progress",
            c.playback_progress(
                sid,
                &ProgressRequest {
                    position_ms: 5_000,
                    paused: false,
                    audio_index: None,
                    subtitle_index: None,
                },
            )
            .await,
        );
        rep.step(
            "playback_stop",
            c.playback_stop(sid, &StopRequest { position_ms: 6_000 })
                .await,
        );
    }
    rep.step("bandwidth_download", c.bandwidth_download().await);
    rep.step("bandwidth_last", c.bandwidth_last().await);

    // Quick Connect: a second, signed-out client is the new device; `c` approves and denies.
    let tv = new_client("swiftly-live-smoke-tv");
    if let Some(start) = rep.step("quick_connect_start", tv.quick_connect_start().await) {
        rep.step(
            "quick_connect_info",
            c.quick_connect_info(&start.code).await,
        );
        rep.step(
            "quick_connect_approve",
            c.quick_connect_approve(&start.code).await,
        );
        let polled = rep.step(
            "quick_connect_poll",
            tv.quick_connect_poll(start.secret.expose()).await,
        );
        if matches!(polled, Some(None)) {
            println!("FAIL quick_connect_poll answered nothing after approve");
            rep.failed.push("quick_connect_poll result".into());
        }
    }
    // A code nobody answers: how long does the long poll hold, and what does it answer?
    let tv3 = new_client("swiftly-live-smoke-tv3");
    if let Some(start) = rep.step("quick_connect_start(3)", tv3.quick_connect_start().await) {
        let t0 = std::time::Instant::now();
        let r = tv3.quick_connect_poll(start.secret.expose()).await;
        println!(
            "NOTE pending poll after {:?}: {:?}",
            t0.elapsed(),
            r.map(|v| v.map(|_| "login"))
        );
        rep.step(
            "quick_connect_deny(3)",
            c.quick_connect_deny(&start.code).await,
        );
    }
    let tv2 = new_client("swiftly-live-smoke-tv2");
    if let Some(start) = rep.step("quick_connect_start(2)", tv2.quick_connect_start().await) {
        rep.step(
            "quick_connect_deny",
            c.quick_connect_deny(&start.code).await,
        );
        let t0 = std::time::Instant::now();
        match tv2.quick_connect_poll(start.secret.expose()).await {
            Err(e) => println!("NOTE poll after deny: {e:?} after {:?}", t0.elapsed()),
            Ok(v) => println!(
                "NOTE poll after deny answered {:?} after {:?}",
                v.map(|_| "login"),
                t0.elapsed()
            ),
        }
    }

    // Restore the user data of the one item.
    if let Some(orig) = original {
        let back = UserDataPatch {
            played: Some(orig.played),
            is_favorite: Some(orig.is_favorite),
            position_ms: Some(orig.position_ms),
        };
        if let Some(after) = rep.step(
            "patch_user_data(restore)",
            c.patch_user_data(&id, &back).await,
        ) {
            println!(
                "restored: played={} favorite={} position={} (was {}/{}/{}); play_count {} -> {}",
                after.played,
                after.is_favorite,
                after.position_ms,
                orig.played,
                orig.is_favorite,
                orig.position_ms,
                orig.play_count,
                after.play_count
            );
        }
    }
    let _ = item;
    assert!(rep.failed.is_empty(), "failed calls: {:?}", rep.failed);
}
