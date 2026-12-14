#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Live TV client calls over `MockTransport`: exact requests and the parsed `swiftly-livetv`
//! types, from captures of a local Plex Media Server with an HDHomeRun emulator.
use crate::common;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use common::identity;
use futures_executor::block_on;
use swiftly_livetv::{
    ChannelId, CloseRef, GuideFailure, GuideScope, ProgramId, ProgramKind, SeekInfo, TuneFailure,
    TuneRef,
};
use swiftly_net::{ErrorKind, HttpResponse, Method, MockTransport};
use swiftly_plex::livetv::{
    GUIDE_SCOPE, PlexCloseOutcome, PlexLiveTv, apply_grid_names, retry_after_stop_applies,
};
use swiftly_plex::*;
use url::Url;

const DVRS: &str = "tests/fixtures/livetv/dvrs.json";
const EPG_CHANNELS: &str = "tests/fixtures/livetv/epg_channels.json";
const CHANNELMAP: &str = "tests/fixtures/livetv/channelmap.json";
const GRID: &str = "tests/fixtures/livetv/grid.json";
const GRID_PAGE: &str = "tests/fixtures/livetv/grid_page.json";
const ONNOW: &str = "tests/fixtures/livetv/onnow.json";
const TUNE_OK: &str = "tests/fixtures/livetv/tune_ok.json";
const TUNE_CONFLICT: &str = "tests/fixtures/livetv/tune_conflict.json";
const PROVIDER: &str = "tv.plex.providers.epg.xmltv:2";

fn client(t: &Arc<MockTransport>) -> PlexClient<MockTransport> {
    PlexClient::new(
        Url::parse("http://192.168.1.5:32400").expect("url"),
        "TOK",
        identity(),
        Arc::clone(t),
    )
}

fn tv() -> PlexLiveTv {
    let t = Arc::new(MockTransport::new().route_fixture("/livetv/dvrs", DVRS));
    block_on(client(&t).live_tv()).expect("dvr")
}

fn tune_ref() -> TuneRef {
    TuneRef::Plex {
        dvr_key: "2".into(),
        channel_key: "101.emu".into(),
    }
}

#[test]
fn livetv_availability_reads_dvr_and_string_tuners() {
    let t = Arc::new(MockTransport::new().route_fixture("/livetv/dvrs", DVRS));
    let info = block_on(client(&t).live_tv()).expect("dvr");
    let r = t.last_request().unwrap();
    assert_eq!((r.method, r.url.path()), (Method::Get, "/livetv/dvrs"));
    assert_eq!(r.header("X-Plex-Token"), Some("TOK"));
    assert_eq!(info.dvr_key, "2");
    assert_eq!(info.provider, PROVIDER);
    assert_eq!(
        info.device_uuid,
        "device://tv.plex.grabbers.hdhomerun/DEVICE0001"
    );
    assert!(
        info.lineup
            .starts_with("lineup://tv.plex.providers.epg.xmltv/")
    );
    // `"tuners":"1"` is a string in the capture.
    assert_eq!(info.tuner.count, Some(1));
    let a = info.availability(1_000);
    assert!(a.enabled);
    assert_eq!(a.guide_days, (1_000, 1_000 + 3 * 86_400_000));
}

#[test]
fn livetv_tuners_string_number_or_garbage() {
    let body = |a: &str, b: &str| {
        format!(
            r#"{{"MediaContainer":{{"Dvr":[{{"key":"7","epgIdentifier":"p:7","lineup":"l","Device":[{{"uuid":"d1","tuners":{a}}},{{"uuid":"d2","tuners":{b}}}]}}]}}}}"#
        )
    };
    for (a, b, want) in [("\"2\"", "3", 5), ("4", "\"x\"", 4), ("null", "\"\"", 0)] {
        let t = Arc::new(MockTransport::new().route("/livetv/dvrs", 200, &body(a, b)));
        let info = block_on(client(&t).live_tv()).expect("dvr");
        assert_eq!(info.tuner.count, Some(want), "{a} {b}");
    }
}

#[test]
fn livetv_no_dvr_means_no_live_tv() {
    for (status, body) in [(200, r#"{"MediaContainer":{"size":0}}"#), (404, "")] {
        let t = Arc::new(MockTransport::new().route("/livetv/dvrs", status, body));
        assert_eq!(block_on(client(&t).live_tv()), Err(GuideFailure::NoLiveTv));
    }
    let t = Arc::new(MockTransport::new().route("/livetv/dvrs", 200, "<html>"));
    assert_eq!(
        block_on(client(&t).live_tv()),
        Err(GuideFailure::Unreadable)
    );
    let t = Arc::new(
        MockTransport::new().route_error("/livetv/dvrs", ErrorKind::Network { code: -1009 }),
    );
    assert_eq!(block_on(client(&t).live_tv()), Err(GuideFailure::Offline));
}

#[test]
fn livetv_channels_names_numbers_and_requests() {
    let t = Arc::new(
        MockTransport::new()
            .route_fixture("/livetv/epg/channels", EPG_CHANNELS)
            .route_fixture("/livetv/epg/channelmap", CHANNELMAP),
    );
    let channels = block_on(client(&t).live_channels(&tv())).expect("channels");
    let reqs = t.requests();
    assert_eq!(reqs.len(), 2, "one call each, Plex does not page here");
    let q = |r: &swiftly_net::HttpRequest| {
        r.url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect::<Vec<_>>()
    };
    let lineup = "lineup://tv.plex.providers.epg.xmltv/http://192.0.2.10:8772/epg.xml#Swiftly";
    assert_eq!(reqs[0].url.path(), "/livetv/epg/channels");
    assert_eq!(
        q(&reqs[0]),
        vec![("lineup".to_string(), lineup.to_string())]
    );
    assert_eq!(reqs[1].url.path(), "/livetv/epg/channelmap");
    assert_eq!(
        q(&reqs[1]),
        vec![
            (
                "device".to_string(),
                "device://tv.plex.grabbers.hdhomerun/DEVICE0001".to_string()
            ),
            ("lineup".to_string(), lineup.to_string())
        ]
    );
    let got: Vec<(&str, &str, &str)> = channels
        .iter()
        .map(|c| (c.id.0.as_str(), c.number.text.as_str(), c.name.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("101.emu", "101", "Swiftly One"),
            ("102.emu", "102", "Swiftly Two"),
            ("103.emu", "103", "Swiftly NoEPG"),
        ]
    );
    assert_eq!(channels[0].tune, tune_ref());
    assert!(!channels[0].favourite && !channels[0].hidden);
}

#[test]
fn livetv_plex_names_fall_back_to_grid_title_then_device_number() {
    // No name data at all: the epg list is empty, the map still names the device number.
    let t = Arc::new(
        MockTransport::new()
            .route(
                "/livetv/epg/channels",
                200,
                r#"{"MediaContainer":{"size":0}}"#,
            )
            .route_fixture("/livetv/epg/channelmap", CHANNELMAP),
    );
    let mut channels = block_on(client(&t).live_channels(&tv())).expect("channels");
    assert_eq!(channels[0].name, "101");
    assert_eq!(channels[2].name, "103");

    // The grid names two of them ("101 Swiftly One": the leading number is stripped).
    let g = Arc::new(MockTransport::new().route_fixture(&format!("/{PROVIDER}/grid"), GRID));
    let window =
        block_on(client(&g).live_grid(&tv(), 1_795_991_000_000, 1_796_100_000_000)).expect("grid");
    apply_grid_names(&mut channels, &window.channel_titles);
    assert_eq!(channels[0].name, "Swiftly One");
    assert_eq!(channels[1].name, "Swiftly Two");
    assert_eq!(
        channels[2].name, "103",
        "no airings, no title: stays the number"
    );
    // A real name is never replaced by the grid.
    let mut named = vec![swiftly_livetv::Channel::new(
        "101.emu",
        "101",
        "Mine",
        tune_ref(),
    )];
    named[0].name = "Mine".into();
    apply_grid_names(&mut named, &window.channel_titles);
    assert_eq!(named[0].name, "Mine");
}

#[test]
fn livetv_disabled_channels_are_left_out() {
    let dvrs = r#"{"MediaContainer":{"Dvr":[{"key":"2","epgIdentifier":"p:2","lineup":"l","Device":[{"uuid":"d","tuners":"1","ChannelMapping":[
        {"channelKey":"101.emu","enabled":"1"},{"channelKey":"102.emu","enabled":"0"}]}]}]}}"#;
    let t = Arc::new(
        MockTransport::new()
            .route("/livetv/dvrs", 200, dvrs)
            .route_fixture("/livetv/epg/channels", EPG_CHANNELS)
            .route_fixture("/livetv/epg/channelmap", CHANNELMAP),
    );
    let c = client(&t);
    let info = block_on(c.live_tv()).unwrap();
    let ids: Vec<String> = block_on(c.live_channels(&info))
        .unwrap()
        .into_iter()
        .map(|c| c.id.0)
        .collect();
    assert_eq!(ids, ["101.emu"]);
}

#[test]
fn livetv_channelmap_favourite_flag() {
    let map = r#"{"MediaContainer":{"ChannelMapping":[
        {"channelKey":"5.x","deviceIdentifier":"5.1","favorite":"1"},
        {"channelKey":"6.x","deviceIdentifier":"6","favorite":0}]}}"#;
    let t = Arc::new(
        MockTransport::new()
            .route("/livetv/epg/channels", 200, r#"{"MediaContainer":{"Channel":[{"key":"5.x","channelVcn":"5.1","callSign":"KABC"}]}}"#)
            .route("/livetv/epg/channelmap", 200, map),
    );
    let bare = r#"{"MediaContainer":{"Dvr":[{"key":"2","epgIdentifier":"p:2","lineup":"l","Device":[{"uuid":"d","tuners":1}]}]}}"#;
    let info = block_on(
        client(&Arc::new(MockTransport::new().route(
            "/livetv/dvrs",
            200,
            bare,
        )))
        .live_tv(),
    )
    .unwrap();
    let channels = block_on(client(&t).live_channels(&info)).expect("channels");
    assert!(channels[0].favourite && !channels[1].favourite);
    assert_eq!(channels[0].number.text, "5.1");
    assert_eq!(channels[0].name, "KABC", "callSign when there is no title");
}

#[test]
fn livetv_grid_is_one_global_request_per_window() {
    assert_eq!(GUIDE_SCOPE, GuideScope::Global);
    let t = Arc::new(MockTransport::new().route_fixture(&format!("/{PROVIDER}/grid"), GRID));
    let (from, to) = (1_795_990_000_000, 1_796_000_000_000);
    let window = block_on(client(&t).live_grid(&tv(), from, to)).expect("grid");
    let reqs = t.requests();
    assert_eq!(reqs.len(), 1, "all channels, whole window, one call");
    let r = &reqs[0];
    assert_eq!(r.method, Method::Get);
    assert_eq!(r.url.path(), format!("/{PROVIDER}/grid"));
    assert_eq!(
        r.url.query(),
        Some("type=1%2C4&sort=beginsAt&beginsAt%3C=1796000000&endsAt%3E=1795990000")
    );
    assert_eq!(r.header("X-Plex-Container-Start"), Some("0"));
    assert_eq!(r.header("X-Plex-Container-Size"), Some("500"));
    assert_eq!(r.timeout, Some(Duration::from_secs(20)));

    assert_eq!(window.programs.len(), 6);
    let p = &window.programs[0];
    assert_eq!(p.channel, ChannelId("101.emu".into()));
    assert_eq!((p.start, p.end), (1_795_989_600_000, 1_796_000_400_000));
    assert_eq!(p.title, "One Show 23");
    assert_eq!(p.episode_title.as_deref(), Some("Episode 4"));
    assert_eq!((p.season, p.episode), (Some(1), Some(4)));
    assert_eq!(p.kind, ProgramKind::Series);
    assert!(p.is_premiere);
    assert_eq!(p.overview.as_deref(), Some("Program 23 on channel one"));
    assert!(p.id.0.ends_with("@1795989600"));
    assert!(window.programs.iter().all(|p| p.is_valid()));
    let news = window
        .programs
        .iter()
        .find(|p| p.title == "Two News 46")
        .unwrap();
    assert_eq!(news.kind, ProgramKind::News);
    assert_eq!(news.genres, vec!["News".to_string()]);
    assert_eq!(
        window
            .channel_titles
            .get(&ChannelId("101.emu".into()))
            .map(String::as_str),
        Some("Swiftly One")
    );
    // Channel 103 has no data: it never shows up.
    assert!(
        !window
            .channel_titles
            .contains_key(&ChannelId("103.emu".into()))
    );
}

#[test]
fn livetv_grid_pages_when_the_server_pages() {
    // The capture has size 2 of totalSize 7; serve three more pages of the same shape.
    let page = |offset: i64, size: usize| {
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(GRID_PAGE).unwrap()).unwrap();
        let items = v["MediaContainer"]["Metadata"].as_array().unwrap().clone();
        v["MediaContainer"]["offset"] = offset.into();
        v["MediaContainer"]["size"] = size.into();
        v["MediaContainer"]["Metadata"] = items[..size].to_vec().into();
        v.to_string()
    };
    let path = format!("/{PROVIDER}/grid");
    let t = Arc::new(
        MockTransport::new()
            .route(&path, 200, &page(0, 2))
            .route(&path, 200, &page(2, 2))
            .route(&path, 200, &page(4, 2))
            .route(&path, 200, &page(6, 1)),
    );
    let window = block_on(client(&t).live_grid(&tv(), 0, 1_800_000_000_000)).expect("grid");
    let starts: Vec<String> = t
        .requests()
        .iter()
        .map(|r| r.header("X-Plex-Container-Start").unwrap().to_string())
        .collect();
    assert_eq!(starts, ["0", "2", "4", "6"]);
    assert_eq!(window.programs.len(), 7);
}

#[test]
fn livetv_grid_failures() {
    let path = format!("/{PROVIDER}/grid");
    let t = Arc::new(MockTransport::new().route(&path, 500, "boom"));
    assert_eq!(
        block_on(client(&t).live_grid(&tv(), 0, 1)),
        Err(GuideFailure::Server)
    );
    let t = Arc::new(MockTransport::new().route(&path, 200, "nope"));
    assert_eq!(
        block_on(client(&t).live_grid(&tv(), 0, 1)),
        Err(GuideFailure::Unreadable)
    );
}

#[test]
fn livetv_on_now_and_detail() {
    let t = Arc::new(
        MockTransport::new()
            .route_fixture(&format!("/{PROVIDER}/hubs/onnow/all"), ONNOW)
            .route_fixture(&format!("/{PROVIDER}/grid"), GRID),
    );
    let c = client(&t);
    let now = block_on(c.live_on_now(&tv(), 1)).expect("on now");
    assert_eq!(
        t.last_request().unwrap().url.path(),
        format!("/{PROVIDER}/hubs/onnow/all")
    );
    assert_eq!(now.len(), 1, "limit applies");
    assert_eq!(now[0].channel, ChannelId("101.emu".into()));

    // Detail: the program id carries the rating key; the request path is the key as the server wrote it.
    let id = ProgramId(
        "tv%2Eplex%2Exmltv%3A%2F%2Fepisode%2FOne%2520Show%252023%2F1%2F4@1795991753".into(),
    );
    let d = Arc::new(MockTransport::new().route(
        "/metadata/tv%2Eplex%2Exmltv%3A%2F%2Fepisode%2FOne%2520Show%252023%2F1%2F4",
        200,
        &std::fs::read_to_string(ONNOW).unwrap(),
    ));
    let program = block_on(client(&d).live_program_detail(&tv(), &id)).expect("detail");
    assert_eq!(
        d.last_request().unwrap().url.path(),
        format!(
            "/{PROVIDER}/metadata/tv%2Eplex%2Exmltv%3A%2F%2Fepisode%2FOne%2520Show%252023%2F1%2F4"
        )
    );
    assert_eq!(program.title, "One Show 23");
}

#[test]
fn livetv_open_sends_session_header_and_returns_secret_handle() {
    let t = Arc::new(
        MockTransport::new().route_fixture("/livetv/dvrs/2/channels/101.emu/tune", TUNE_OK),
    );
    let c = client(&t);
    let handle = block_on(c.live_open(&tune_ref(), 7, "sessA")).expect("open");
    let r = t.last_request().unwrap();
    assert_eq!(r.method, Method::Post);
    assert_eq!(r.url.path(), "/livetv/dvrs/2/channels/101.emu/tune");
    assert_eq!(
        r.header("X-Plex-Session-Identifier"),
        Some("sessA"),
        "not the client's own id"
    );
    assert_eq!(r.timeout, Some(Duration::from_secs(15)));
    assert_eq!(t.requests().len(), 1, "no retry");

    assert_eq!(handle.channel, ChannelId("101.emu".into()));
    assert_eq!(handle.generation, 7);
    assert_eq!(
        handle.close,
        CloseRef::Plex {
            transcode_uuid: "d98da0f4-d490-4940-b7e2-0223c11ed93c".into(),
            session_id: "sessA".into()
        }
    );
    assert_eq!(handle.seekable, SeekInfo::SinceTuneIn);
    assert_eq!(handle.container.as_deref(), Some("mpegts"));
    assert_eq!(handle.tracks.len(), 2);
    assert_eq!(
        handle.url.expose(),
        "http://192.168.1.5:32400/livetv/sessions/d98da0f4-d490-4940-b7e2-0223c11ed93c/sessA/index.m3u8?offset=-1.000000&X-Plex-Token=TOK"
    );
    // The token never leaks through Debug.
    assert!(!format!("{handle:?}").contains("TOK"));
}

#[test]
fn livetv_open_failures_map_to_tune_failures() {
    let path = "/livetv/dvrs/2/channels/101.emu/tune";
    let open = |t: &Arc<MockTransport>| block_on(client(t).live_open(&tune_ref(), 1, "s"));

    // Tuner in use: HTTP 200 with an error operation and the holder under Conflicts.
    let t = Arc::new(MockTransport::new().route_fixture(path, TUNE_CONFLICT));
    assert_eq!(
        open(&t),
        Err(TuneFailure::TunerBusy {
            holder: Some("One Show 23".into()),
            can_end: false
        })
    );
    assert_eq!(t.requests().len(), 1);

    // Could not tune (also what a tuner that is not free yet answers): retry-after-stop applies.
    let t = Arc::new(MockTransport::new().route(
        path,
        200,
        r#"{"MediaContainer":{"size":0,"message":"Could not tune channel.","status":-1}}"#,
    ));
    let failure = open(&t).unwrap_err();
    assert_eq!(failure, TuneFailure::SourceDown);
    assert!(retry_after_stop_applies(&failure));
    assert!(!retry_after_stop_applies(&TuneFailure::TunerBusy {
        holder: None,
        can_end: false
    }));
    assert!(!retry_after_stop_applies(&TuneFailure::Timeout));

    // No operation at all.
    let t = Arc::new(MockTransport::new().route(
        path,
        200,
        r#"{"MediaContainer":{"size":1,"MediaSubscription":[{}]}}"#,
    ));
    assert_eq!(open(&t), Err(TuneFailure::NotFound));
    // An in-progress operation without a playlist key.
    let t = Arc::new(MockTransport::new().route(path, 200, r#"{"MediaContainer":{"MediaSubscription":[{"MediaGrabOperation":[{"status":"inprogress"}]}]}}"#));
    assert_eq!(open(&t), Err(TuneFailure::Server(200)));
    // HTTP and transport failures.
    for (status, want) in [
        (401, TuneFailure::SessionExpired),
        (403, TuneFailure::Denied),
        (404, TuneFailure::NotFound),
        (500, TuneFailure::Server(500)),
    ] {
        let t = Arc::new(MockTransport::new().route(path, status, "x"));
        assert_eq!(open(&t), Err(want), "{status}");
    }
    let t = Arc::new(MockTransport::new().route_error(path, ErrorKind::Network { code: -1001 }));
    assert_eq!(open(&t), Err(TuneFailure::Timeout));
    let t = Arc::new(MockTransport::new().route_error(path, ErrorKind::Network { code: -1004 }));
    assert_eq!(open(&t), Err(TuneFailure::Offline));
    assert_eq!(
        t.requests().len(),
        1,
        "a failed tune is never re-sent by the client"
    );
}

#[test]
fn livetv_one_open_is_one_close() {
    let t = Arc::new(
        MockTransport::new()
            .route_fixture("/livetv/dvrs/2/channels/101.emu/tune", TUNE_OK)
            .route("/video/:/transcode/universal/stop", 200, ""),
    );
    let c = client(&t);
    let handle = block_on(c.live_open(&tune_ref(), 1, "sessA")).expect("open");
    assert_eq!(
        block_on(c.live_close(&handle.close)),
        PlexCloseOutcome::Stopped
    );
    let reqs = t.requests();
    assert_eq!(reqs.len(), 2, "exactly one tune and one stop");
    assert_eq!(
        (reqs[0].method, reqs[0].url.path()),
        (Method::Post, "/livetv/dvrs/2/channels/101.emu/tune")
    );
    let stop = &reqs[1];
    assert_eq!(
        (stop.method, stop.url.path()),
        (Method::Get, "/video/:/transcode/universal/stop")
    );
    assert_eq!(
        stop.url.query(),
        Some("session=d98da0f4-d490-4940-b7e2-0223c11ed93c")
    );
    assert_eq!(stop.timeout, Some(Duration::from_secs(10)));
}

#[test]
fn livetv_close_reports_outcome_and_never_resends() {
    let uuid = CloseRef::Plex {
        transcode_uuid: "u1".into(),
        session_id: "s".into(),
    };
    for (status, want) in [
        (200, PlexCloseOutcome::Stopped),
        (404, PlexCloseOutcome::Gone),
        (500, PlexCloseOutcome::Failed),
    ] {
        let t =
            Arc::new(MockTransport::new().route("/video/:/transcode/universal/stop", status, ""));
        assert_eq!(block_on(client(&t).live_close(&uuid)), want, "{status}");
        assert_eq!(t.requests().len(), 1);
    }
    let t = Arc::new(MockTransport::new().route_error(
        "/video/:/transcode/universal/stop",
        ErrorKind::Network { code: -1005 },
    ));
    assert_eq!(
        block_on(client(&t).live_close(&uuid)),
        PlexCloseOutcome::Failed
    );
    assert_eq!(
        t.requests().len(),
        1,
        "no own retry: a second stop is unproven"
    );
    // A Jellyfin handle is not ours: nothing is sent.
    let t = Arc::new(MockTransport::new());
    let other = CloseRef::Jellyfin {
        item_id: "a".into(),
        live_stream_id: "b".into(),
        play_session_id: "c".into(),
        media_source_id: "d".into(),
    };
    assert_eq!(
        block_on(client(&t).live_close(&other)),
        PlexCloseOutcome::Failed
    );
    assert!(t.requests().is_empty());
}

#[test]
fn livetv_no_token_in_any_debug_text() {
    let t = Arc::new(
        MockTransport::new().route_fixture("/livetv/dvrs/2/channels/101.emu/tune", TUNE_OK),
    );
    let handle = block_on(client(&t).live_open(&tune_ref(), 1, "s")).unwrap();
    let text = format!("{handle:?} {:?}", tv());
    assert!(!text.contains("TOK") && !text.contains("X-Plex-Token"));
    let _ = (HttpResponse::new(200, ""), HashMap::<u8, u8>::new());
}

// ---- A6: direct play or transcode ---------------------------------------------------------

#[test]
fn livetv_open_reads_the_decision_of_the_transcode_session() {
    use swiftly_livetv::PlayMethod;
    let path = "/livetv/dvrs/2/channels/101.emu/tune";
    // The capture's session copies both streams: direct play.
    let t = Arc::new(MockTransport::new().route_fixture(path, TUNE_OK));
    let handle = block_on(client(&t).live_open(&tune_ref(), 1, "s")).expect("open");
    assert_eq!(handle.method, PlayMethod::DirectPlay);
    // The same answer with a video transcode.
    let body = std::fs::read_to_string(TUNE_OK).unwrap().replace(
        "\"videoDecision\":\"copy\"",
        "\"videoDecision\":\"transcode\"",
    );
    assert_ne!(
        body,
        std::fs::read_to_string(TUNE_OK).unwrap(),
        "fixture has the field"
    );
    let t = Arc::new(MockTransport::new().route(path, 200, &body));
    let handle = block_on(client(&t).live_open(&tune_ref(), 1, "s")).expect("open");
    assert_eq!(
        handle.method,
        PlayMethod::Transcode {
            reason_key: "Video wird umgewandelt".into()
        }
    );
}

// ---- A7: program flags --------------------------------------------------------------------

#[test]
fn livetv_programs_carry_episode_title_numbers_rating_and_hd() {
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(GRID).unwrap()).unwrap();
    let item = &mut raw["MediaContainer"]["Metadata"][0];
    item["contentRating"] = serde_json::json!("TV-PG");
    item["Media"][0]["height"] = serde_json::json!(1080);
    let t =
        Arc::new(MockTransport::new().route(&format!("/{PROVIDER}/grid"), 200, &raw.to_string()));
    let window =
        block_on(client(&t).live_grid(&tv(), 1_795_990_000_000, 1_796_000_000_000)).expect("grid");
    let p = window
        .programs
        .iter()
        .find(|p| p.title == "One Show 23")
        .expect("the episode");
    assert_eq!(p.episode_title.as_deref(), Some("Episode 4"));
    assert_eq!((p.season, p.episode), (Some(1), Some(4)));
    assert_eq!(p.rating.as_deref(), Some("TV-PG"));
    assert!(p.is_hd && !p.is_repeat);
    // The other airings have no height or rating in the capture: no flag.
    assert!(
        window
            .programs
            .iter()
            .any(|p| !p.is_hd && p.rating.is_none())
    );
}

// ---- A14: who holds the tuner, and ending exactly that session ------------------------------

const STATUS_SESSIONS: &str = r#"{"MediaContainer":{"size":5,"Metadata":[
 {"live":"1","title":"Own","User":{"id":"7","title":"me"},"Session":{"id":"s-own"},"Player":{"machineIdentifier":"cid","title":"Mac"}},
 {"title":"A movie","type":"movie","User":{"id":"8","title":"bob"},"Session":{"id":"s-movie"},"Player":{"machineIdentifier":"tv9","title":"TV"}},
 {"live":"1","title":"No player","User":{"id":"8","title":"bob"},"Session":{"id":"s-noplayer"},"Player":{}},
 {"live":"1","title":"Same account","User":{"id":"7","title":"me"},"Session":{"id":"s-same"},"Player":{"machineIdentifier":"tv7","title":"TV"}},
 {"live":"1","title":"Episode 4","grandparentTitle":"One Show 23","User":{"id":"8","title":"bob"},"Session":{"id":"s-theirs"},"Player":{"machineIdentifier":"tv1","title":"Living room"}}]}}"#;

#[test]
fn livetv_candidates_are_other_accounts_live_sessions_with_a_player() {
    use swiftly_livetv::HolderCandidate;
    let t = Arc::new(MockTransport::new().route("/status/sessions", 200, STATUS_SESSIONS));
    let found = block_on(client(&t).live_holder_candidates(Some("7"))).expect("candidates");
    assert_eq!(
        found,
        vec![HolderCandidate {
            session_id: "s-theirs".into(),
            user: Some("bob".into()),
            device: Some("Living room".into()),
            channel: Some("One Show 23".into()),
        }]
    );
    assert_eq!(t.requests().len(), 1, "listing never terminates anything");
}

#[test]
fn livetv_end_session_terminates_exactly_that_id() {
    let t = Arc::new(MockTransport::new().route("/status/sessions/terminate", 200, ""));
    block_on(client(&t).live_end_session("s-theirs")).expect("end");
    let reqs = t.requests();
    assert_eq!(reqs.len(), 1);
    let q = reqs[0].url.query().unwrap_or_default().to_owned();
    assert!(
        q.contains("sessionId=s-theirs") && q.contains("reason="),
        "{q}"
    );
}

#[test]
fn livetv_end_session_fails_when_the_server_refuses() {
    let t = Arc::new(MockTransport::new().route("/status/sessions/terminate", 403, ""));
    assert!(block_on(client(&t).live_end_session("s-theirs")).is_err());
}
