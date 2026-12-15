//! Live Live TV test against the lab Engine (192.168.1.101:18100 only), as the test account.
//! Ignored by default:
//! `SWIFTLY_LAB_LOGIN=<login file or its folder> cargo test -p swiftly-engine-client --test live_tv_lab -- --ignored --nocapture`.
//! The file has the lines `User:` and `Password:`; nothing of it is printed, and neither is a
//! stream address (it carries a signature).
//!
//! With `SWIFTLY_LIVE_RECORD=<folder>` the answers are also written there as JSON (stream
//! signature replaced), which is how the fixtures of `live_tv.rs` were made.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::path::PathBuf;

use swiftly_engine_client::livetv::{LiveChannelsQuery, LiveGuideQuery, channel, program};
use swiftly_engine_client::{EngineClient, EngineConfig};
use swiftly_livetv::{CloseRef, GuideFailure, TuneRef};
use swiftly_net::{HttpRequest, HttpTransport, Method, ReqwestTransport, Url};

const LAB: &str = "http://192.168.1.101:18100";

async fn connect() -> Option<EngineClient<ReqwestTransport>> {
    let Ok(file) = std::env::var("SWIFTLY_LAB_LOGIN") else {
        println!("SKIP: SWIFTLY_LAB_LOGIN not set");
        return None;
    };
    let mut path = PathBuf::from(file);
    if path.is_dir() {
        path.push("gatea-login.txt");
    }
    let text = std::fs::read_to_string(path).unwrap();
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .map(|v| v.trim().to_owned())
            .unwrap()
    };
    let (user, pass) = (field("User:"), field("Password:"));
    let engine = EngineClient::new(
        ReqwestTransport::new().unwrap(),
        LAB,
        EngineConfig {
            device_id: "swiftly-live-tv-test".into(),
            device_name: "Live TV test".into(),
            client: "Swiftly Player".into(),
            client_version: "0.0.0".into(),
        },
    )
    .unwrap();
    // The v1 sign-in; the app's Jellyfin-compatible token is the same bearer (live_wire.rs checks that).
    if let Err(e) = engine.login(&user, Some(&pass)).await {
        panic!("sign-in failed: {e}");
    }
    Some(engine)
}

fn record(name: &str, value: &impl serde::Serialize) {
    if let Ok(dir) = std::env::var("SWIFTLY_LIVE_RECORD") {
        let mut text = serde_json::to_string_pretty(value).unwrap();
        // The stream signature is a secret of that one stream.
        if let Some(at) = text.find("sig=") {
            let end = text[at..].find('"').map_or(text.len(), |n| at + n);
            text.replace_range(at + 4..end, "SIG");
        }
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join(format!("{name}.json")), text).unwrap();
    }
}

async fn status_and_body(url: &str) -> (u16, Vec<u8>) {
    let transport = ReqwestTransport::new().unwrap();
    let request = HttpRequest::new(Method::Get, Url::parse(url).unwrap());
    let response = transport.send(request).await.unwrap();
    (response.status, response.body)
}

#[tokio::test]
#[ignore = "needs the lab Engine and SWIFTLY_LAB_LOGIN"]
async fn the_engine_live_tv_works_end_to_end() {
    let Some(c) = connect().await else { return };
    let now = 1_000
        * i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
        .unwrap();

    // The tab shows, with the channels the lab was set up with.
    let info = c.live_info().await.unwrap();
    record("info", &info);
    if !info.enabled {
        let me = c.me().await.unwrap();
        let v = serde_json::to_value(&me).unwrap();
        println!(
            "INFO me: {}",
            serde_json::to_string(&v)
                .unwrap()
                .chars()
                .take(900)
                .collect::<String>()
        );
    }
    assert!(info.enabled, "Live TV is off for the test account");
    let availability = c.live_availability(now).await.unwrap();
    assert!(availability.enabled);
    println!(
        "OK   info: {} channels, {} groups",
        info.channels, info.groups
    );

    // 19 channels, the core's shape, ids stable and unique.
    let channels = c.live_all_channels().await.unwrap();
    assert_eq!(channels.len(), 19, "the lab has 19 channels");
    let mut ids: Vec<_> = channels.iter().map(|ch| ch.id.0.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 19, "channel ids repeat");
    assert!(
        channels
            .iter()
            .all(|ch| matches!(ch.tune, TuneRef::Engine { .. }))
    );
    println!("OK   channels: {}", channels.len());

    // Das Erste, ZDF and ZDFneo carry what is on and what comes next.
    let page = c
        .live_channels(&LiveChannelsQuery {
            limit: Some(500),
            ..LiveChannelsQuery::default()
        })
        .await
        .unwrap();
    record(
        "channels",
        &swiftly_proto::livetv::LiveChannelPage {
            items: page.items.iter().take(3).cloned().collect(),
            next_cursor: None,
            total: page.total,
        },
    );
    assert_eq!(page.total, 19);
    for name in ["Das Erste", "ZDF", "ZDFneo"] {
        let wire = page
            .items
            .iter()
            .find(|ch| ch.name == name)
            .unwrap_or_else(|| panic!("{name} is not in the line-up"));
        let now_p = wire
            .now
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: no now"));
        let next_p = wire
            .next
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: no next"));
        let (a, b) = (program(now_p).unwrap(), program(next_p).unwrap());
        assert!(a.start <= now && now < a.end, "{name}: now is not on air");
        assert!(
            b.start >= a.end - 1_000,
            "{name}: next starts before now ends"
        );
        assert!(!a.title.is_empty() && !b.title.is_empty());
        assert!(channel(wire).logo.is_some(), "{name}: no logo");
        println!("OK   {name}: now and next");
    }

    // The feature gate: the Engine lists `livetv`, so the app takes this path.
    let system = c.system().await.unwrap();
    assert!(
        swiftly_engine_client::livetv::lists_live_tv(&system),
        "/system does not list livetv"
    );

    // Every logo answers 200 for the request the core builds (the ApiKey address of
    // `ImageAddress::server_image`); the Bearer request is compared and reported, not relied on.
    let token = c.token().unwrap();
    let transport = ReqwestTransport::new().unwrap();
    let (mut key_bad, mut bearer_ok_where_key_bad) = (0, 0);
    for wire in &page.items {
        let logo = channel(wire)
            .logo
            .unwrap_or_else(|| panic!("{}: no logo", wire.name));
        let key_url = format!(
            "{LAB}/{}?tag={}&maxHeight=96&quality=90&ApiKey={token}",
            logo.path.trim_start_matches('/'),
            logo.tag.clone().unwrap_or_default()
        );
        let (key_status, _) = status_and_body(&key_url).await;
        if key_status != 200 {
            key_bad += 1;
            let mut r = HttpRequest::new(
                Method::Get,
                Url::parse(&format!("{LAB}{}", wire.logo_url.clone().unwrap())).unwrap(),
            );
            r.set_header("Authorization", &format!("Bearer {token}"));
            let bearer = transport.send(r).await.unwrap().status;
            println!(
                "INFO logo {}: ApiKey {key_status}, Bearer {bearer}",
                wire.name
            );
            if bearer == 200 {
                bearer_ok_where_key_bad += 1;
            }
        }
    }
    println!(
        "INFO logos: {} channels, ApiKey not 200: {key_bad}, of those Bearer 200: {bearer_ok_where_key_bad}",
        page.items.len()
    );
    assert_eq!(
        key_bad, 0,
        "logos not answering 200 over the ApiKey address"
    );

    // Groups and the guide.
    let groups = c.live_groups().await.unwrap();
    record("groups", &groups);
    assert_eq!(groups.total, 19);
    let guide = c
        .live_guide(&LiveGuideQuery {
            from_ms: Some(now),
            to_ms: Some(now + 3 * 3_600_000),
            limit: Some(2),
            ..LiveGuideQuery::default()
        })
        .await
        .unwrap();
    record("guide", &guide);
    let grid = c.live_grid(now, now + 3 * 3_600_000).await.unwrap();
    assert!(!grid.is_empty(), "the guide window is empty");
    for ch in channels
        .iter()
        .filter(|ch| ["Das Erste", "ZDF", "ZDFneo"].contains(&ch.name.as_str()))
    {
        let n = grid.iter().filter(|p| p.channel == ch.id).count();
        assert!(n >= 2, "{}: {n} programmes in 3 h", ch.name);
    }
    println!("OK   guide: {} programmes in 3 h", grid.len());
    let any = &grid[0];
    let detail = c.live_program_detail(&any.id).await.unwrap();
    assert_eq!(detail.id, any.id);
    let on_now = c.live_on_now(10).await.unwrap();
    assert!(!on_now.is_empty() && on_now.len() <= 10);
    println!("OK   program detail and on now: {}", on_now.len());

    // A favourite goes on and off again; the account ends as it was.
    let target = channels.iter().find(|ch| !ch.favourite).unwrap().id.clone();
    assert!(
        c.live_favourite(&target, true).await.is_ok(),
        "favourite on failed"
    );
    let marked = c.live_channel(&target.0).await.unwrap();
    assert!(marked.favorite);
    let list = c
        .live_channels(&LiveChannelsQuery {
            favorite: true,
            ..LiveChannelsQuery::default()
        })
        .await
        .unwrap();
    assert!(list.items.iter().any(|ch| ch.id.to_string() == target.0));
    c.live_favourite(&target, false).await.unwrap();
    assert!(!c.live_channel(&target.0).await.unwrap().favorite);
    println!("OK   favourite on and off");

    // Tune: a plan with a playable address; stop answers ok.
    let mut played = 0;
    for name in ["Das Erste", "ZDF", "ZDFneo"] {
        let ch = channels.iter().find(|ch| ch.name == name).unwrap();
        let plan = c
            .live_plan(&swiftly_proto::livetv::LivePlanRequest {
                channel_id: ch.id.0.parse().unwrap(),
                source_id: None,
            })
            .await
            .unwrap_or_else(|e| panic!("{name}: plan failed: {e}"));
        if name == "Das Erste" {
            record("plan", &plan);
        }
        assert!(plan.is_live, "{name}: not live");
        let handle = c.live_open(&ch.tune, 1).await.unwrap();
        let CloseRef::Engine { stream_id } = &handle.close else {
            panic!("{name}: wrong close reference");
        };
        let (status, body) = status_and_body(handle.url.expose()).await;
        let is_playlist = body.starts_with(b"#EXTM3U");
        println!(
            "INFO {name}: container {}, status {status}, playlist {is_playlist}",
            plan.container
        );
        if plan.container == "hls" {
            assert_eq!(status, 200, "{name}: the hls address does not answer");
            assert!(is_playlist, "{name}: the hls address is no playlist");
            played += 1;
        }
        // Both opens are released; the first answers ok, a second stop of one stream is ignored.
        c.live_close_stream(&plan.stream_id)
            .await
            .unwrap_or_else(|e| panic!("{name}: stop failed: {e}"));
        c.live_close_stream(stream_id)
            .await
            .unwrap_or_else(|e| panic!("{name}: stop failed: {e}"));
        c.live_close(&handle.close).await;
    }
    assert!(
        played >= 1,
        "no channel answered with a playable hls address"
    );
    println!("OK   plan and stop ({played} hls)");

    // A person signed out gets the session-expired failure, not a missing right.
    c.set_token(Some("not-a-token".into()));
    assert_eq!(
        c.live_availability(now).await.unwrap_err(),
        GuideFailure::SessionExpired
    );
    println!("OK   a bad token is session expired");
}
