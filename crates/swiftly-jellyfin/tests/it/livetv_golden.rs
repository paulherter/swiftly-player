//! Golden proof of the Live TV client calls (CORE-PLAN 6.1): the exact request of every call
//! against the captured answers of a Jellyfin 12.4 test server (`tests/fixtures/livetv`,
//! tokens, user and server names replaced by placeholders). Emby has no Premiere run: its tests
//! carry `emby_unverified` in the name and only prove the path rewrite and the gates.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use std::time::Duration;

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_jellyfin::{ClientConfig, JellyfinClient, OpenError, ServerKind, Session};
use swiftly_livetv::{
    Availability, ChannelId, CloseRef, FavOrigin, GuideFailure, ImageRef, ProgramKind, SeekInfo,
    TuneFailure, TuneRef, TunerInfo,
};
use swiftly_net::{ErrorKind, HttpRequest, Method, MockTransport};

const BASE: &str = "https://tv.example.de";
const CH1: &str = "3a33085b4974d822ae39eadb3da70de3";
const LIVE_ID: &str = "e2329f4997b378e64ccf8fa396deb76e_af999c25a00715699361240d4c6c7a53_f99bd79d0cd2b7c2d297e46a67d77a68";

fn fx(name: &str) -> String {
    format!(
        "{}/tests/fixtures/livetv/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn client(mock: MockTransport, kind: ServerKind) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        mock,
        BASE,
        ClientConfig::new("dev", "Test", "1.0").kind(kind),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: BASE.into(),
        kind,
    }));
    c
}

fn jf(mock: MockTransport) -> JellyfinClient<MockTransport> {
    client(mock, ServerKind::Jellyfin)
}

fn last(c: &JellyfinClient<MockTransport>) -> HttpRequest {
    c.transport().last_request().expect("a request")
}

fn assert_get(r: &HttpRequest, url: &str, timeout_s: u64) {
    assert_eq!(r.method, Method::Get);
    assert_eq!(r.url.as_str(), url);
    assert_eq!(r.body, None);
    assert_eq!(r.timeout, Some(Duration::from_secs(timeout_s)));
}

fn body(r: &HttpRequest) -> Value {
    serde_json::from_slice(r.body.as_deref().expect("body")).expect("json")
}

// ---- availability ------------------------------------------------------------------------

#[test]
fn availability_reads_info_and_guide_range() {
    let c = jf(MockTransport::new()
        .route_fixture("LiveTv/Info", fx("jf-01-livetv-info.json"))
        .route_fixture("LiveTv/GuideInfo", fx("jf-02-guideinfo.json")));
    let a = block_on(c.livetv_availability()).expect("availability");
    assert_eq!(
        a,
        Availability {
            enabled: true,
            tuner: TunerInfo {
                count: None,
                busy_known: false
            },
            guide_days: (1_795_991_722_824, 1_796_596_522_824),
        }
    );
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 2);
    assert_get(&seen[0], "https://tv.example.de/LiveTv/Info", 15);
    assert_get(&seen[1], "https://tv.example.de/LiveTv/GuideInfo", 15);
}

#[test]
fn availability_needs_this_user_enabled() {
    let c = jf(MockTransport::new()
        .route(
            "LiveTv/Info",
            200,
            r#"{"IsEnabled":true,"EnabledUsers":["other"]}"#,
        )
        .route_fixture("LiveTv/GuideInfo", fx("jf-02-guideinfo.json")));
    assert!(!block_on(c.livetv_availability()).expect("a").enabled);
    let c = jf(MockTransport::new()
        .route(
            "LiveTv/Info",
            200,
            r#"{"IsEnabled":false,"EnabledUsers":["u1"]}"#,
        )
        .route_fixture("LiveTv/GuideInfo", fx("jf-02-guideinfo.json")));
    assert!(!block_on(c.livetv_availability()).expect("a").enabled);
}

#[test]
fn availability_counts_tuners_when_the_server_lists_them() {
    let c = jf(MockTransport::new()
        .route(
            "LiveTv/Info",
            200,
            r#"{"Services":[{"Tuners":[{},{}]},{"Tuners":[{}]}],"IsEnabled":true,"EnabledUsers":["u1"]}"#,
        )
        .route_fixture("LiveTv/GuideInfo", fx("jf-02-guideinfo.json")));
    assert_eq!(
        block_on(c.livetv_availability()).expect("a").tuner.count,
        Some(3)
    );
}

/// A 401 is a token the server dropped (a new sign-in of the same account), never a missing right;
/// only a 403 says "no Live TV" / "no right for this channel", a 5xx stays a server error.
#[test]
fn a_401_is_a_lost_session_a_403_is_no_right_and_a_5xx_is_a_server_error() {
    for (status, guide, tune) in [
        (
            401,
            GuideFailure::SessionExpired,
            TuneFailure::SessionExpired,
        ),
        (403, GuideFailure::NoLiveTv, TuneFailure::Denied),
        (500, GuideFailure::Server, TuneFailure::Server(500)),
        (503, GuideFailure::Server, TuneFailure::Server(503)),
    ] {
        let c = jf(MockTransport::new().route("LiveTv/Info", status, "x"));
        assert_eq!(
            block_on(c.livetv_availability()),
            Err(guide),
            "guide {status}"
        );
        let c = jf(MockTransport::new().route("PlaybackInfo", status, "x"));
        assert_eq!(open(&c).expect_err("tune").failure, tune, "tune {status}");
    }
}

#[test]
fn guide_failures_map_from_errors() {
    let c = jf(MockTransport::new().route("LiveTv/Info", 403, "Forbidden"));
    assert_eq!(
        block_on(c.livetv_availability()),
        Err(GuideFailure::NoLiveTv)
    );
    let c = jf(MockTransport::new().route("LiveTv/Info", 500, "x"));
    assert_eq!(block_on(c.livetv_availability()), Err(GuideFailure::Server));
    let c = jf(MockTransport::new().route("LiveTv/Info", 200, "<nope"));
    assert_eq!(
        block_on(c.livetv_availability()),
        Err(GuideFailure::Unreadable)
    );
    let c = jf(MockTransport::new().route_error("LiveTv/Info", ErrorKind::Network { code: -1009 }));
    assert_eq!(
        block_on(c.livetv_availability()),
        Err(GuideFailure::Offline)
    );
}

// ---- channels ----------------------------------------------------------------------------

const CHANNELS_URL: &str = "https://tv.example.de/LiveTv/Channels?userId=u1&startIndex=0&limit=75&addCurrentProgram=false&enableImages=true&enableUserData=true&enableFavoriteSorting=false&fields=Tags";

#[test]
fn channels_request_and_parse() {
    let c =
        jf(MockTransport::new().route_fixture("LiveTv/Channels", fx("jf-03-channels-basic.json")));
    let page = block_on(c.livetv_channels(0, 75)).expect("page");
    assert_get(&last(&c), CHANNELS_URL, 15);
    assert_eq!((page.start, page.total), (0, Some(6)));
    assert_eq!(page.channels.len(), 6);
    let one = &page.channels[0];
    assert_eq!(one.id, ChannelId(CH1.into()));
    assert_eq!(
        (one.number.text.as_str(), one.name.as_str()),
        ("101", "Swiftly One")
    );
    assert_eq!(
        one.logo,
        Some(ImageRef {
            path: format!("Items/{CH1}/Images/Primary"),
            tag: Some("00559daf40c600df3204578722e11b8e".into())
        })
    );
    assert!(!one.favourite && !one.hidden);
    assert_eq!(
        one.tune,
        TuneRef::Jellyfin {
            item_id: CH1.into()
        }
    );
    assert_eq!(page.channels[5].name, "Swiftly Limited");
}

#[test]
fn channels_without_images_and_user_data() {
    let c =
        jf(MockTransport::new()
            .route_fixture("LiveTv/Channels", fx("jf-05-channels-nocurrent.json")));
    let page = block_on(c.livetv_channels(2, 75)).expect("page");
    assert!(last(&c).url.as_str().contains("startIndex=2&limit=75"));
    assert_eq!(page.channels.len(), 6);
    assert!(
        page.channels
            .iter()
            .all(|ch| ch.logo.is_none() && !ch.favourite)
    );
}

#[test]
fn channel_number_falls_back_and_favourite_is_read() {
    let c = jf(MockTransport::new().route(
        "LiveTv/Channels",
        200,
        r#"{"Items":[{"Id":"a","Name":"A","Number":"7","UserData":{"IsFavorite":true}},{"Id":"b","Name":"B","ChannelNumber":"12.1","Number":"9"},{"Id":"c","Name":"C"}],"TotalRecordCount":3}"#,
    ));
    let p = block_on(c.livetv_channels(0, 75)).expect("page");
    assert_eq!(p.channels[0].number.text, "7");
    assert!(p.channels[0].favourite);
    assert_eq!(p.channels[1].number.text, "12.1");
    assert_eq!(p.channels[2].number.text, "");
}

// ---- programs ----------------------------------------------------------------------------

const FROM: i64 = 1_795_991_764_000; // 2026-11-29T22:36:04Z
const TO: i64 = 1_796_002_566_000; // 2026-11-30T01:36:06Z

#[test]
fn programs_get_request_and_parse() {
    let c =
        jf(MockTransport::new().route_fixture("LiveTv/Programs", fx("jf-10-programs-get.json")));
    let ids = vec![ChannelId(CH1.into())];
    let list = block_on(c.livetv_programs(&ids, FROM, TO)).expect("programs");
    assert_get(
        &last(&c),
        &format!(
            "https://tv.example.de/LiveTv/Programs?userId=u1&channelIds={CH1}&minEndDate=2026-11-29T22:36:05Z&maxStartDate=2026-11-30T01:36:05Z&enableImages=false&enableUserData=false&sortBy=StartDate&limit=5000"
        ),
        20,
    );
    assert_eq!(list.len(), 4);
    let p = &list[0];
    assert_eq!(p.id.0, "9ecfa099c8c4f0aae6e9fb0fd4b26b19");
    assert_eq!(p.channel.0, CH1);
    assert_eq!((p.start, p.end), (1_795_990_500_000, 1_795_992_300_000));
    assert_eq!(p.title, "Cartoon 8");
    assert_eq!(p.episode_title.as_deref(), Some("Sub 8"));
    assert_eq!(p.kind, ProgramKind::Kids);
    assert_eq!(list[1].kind, ProgramKind::Movie);
}

#[test]
fn programs_over_75_channels_go_by_post() {
    let c =
        jf(MockTransport::new().route_fixture("LiveTv/Programs", fx("jf-11-programs-post.json")));
    let ids: Vec<ChannelId> = (0..76).map(|i| ChannelId(format!("{i:032x}"))).collect();
    let list = block_on(c.livetv_programs(&ids, FROM, TO)).expect("programs");
    assert_eq!(list.len(), 8);
    let r = last(&c);
    assert_eq!(r.method, Method::Post);
    assert_eq!(r.url.as_str(), "https://tv.example.de/LiveTv/Programs");
    assert_eq!(r.header("Content-Type"), Some("application/json"));
    assert_eq!(r.timeout, Some(Duration::from_secs(20)));
    let want_ids: Vec<String> = ids.iter().map(|i| i.0.clone()).collect();
    assert_eq!(
        body(&r),
        json!({"UserId":"u1","ChannelIds":want_ids,"MinEndDate":"2026-11-29T22:36:05Z","MaxStartDate":"2026-11-30T01:36:05Z","EnableImages":false,"EnableUserData":false,"SortBy":["StartDate"],"Limit":5000})
    );
}

#[test]
fn exactly_75_channels_still_use_get() {
    let c = jf(MockTransport::new());
    let ids: Vec<ChannelId> = (0..75).map(|i| ChannelId(format!("{i:032x}"))).collect();
    block_on(c.livetv_programs(&ids, FROM, TO)).expect("programs");
    assert_eq!(last(&c).method, Method::Get);
}

#[test]
fn programs_without_usable_times_are_dropped() {
    let c = jf(MockTransport::new().route(
        "LiveTv/Programs",
        200,
        r#"{"Items":[
          {"Id":"a","ChannelId":"c","Name":"ok","StartDate":"2026-11-29T22:00:00.0000000Z","EndDate":"2026-11-29T23:00:00.0000000Z"},
          {"Id":"b","ChannelId":"c","Name":"zero","StartDate":"2026-11-29T22:00:00.0000000Z","EndDate":"2026-11-29T22:00:00.0000000Z"},
          {"Id":"d","ChannelId":"c","Name":"back","StartDate":"2026-11-29T23:00:00.0000000Z","EndDate":"2026-11-29T22:00:00.0000000Z"},
          {"Id":"e","ChannelId":"c","Name":"nodate"},
          {"Id":"f","Name":"nochannel","StartDate":"2026-11-29T22:00:00Z","EndDate":"2026-11-29T23:00:00Z"}
        ]}"#,
    ));
    let list = block_on(c.livetv_programs(&[ChannelId("c".into())], FROM, TO)).expect("programs");
    assert_eq!(
        list.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
        ["ok"]
    );
}

#[test]
fn program_times_in_every_spelling_read_to_the_same_utc() {
    let c = jf(MockTransport::new().route(
        "LiveTv/Programs",
        200,
        r#"{"Items":[
          {"Id":"z","ChannelId":"c","Name":"z","StartDate":"2026-11-29T22:00:00.1234567Z","EndDate":"2026-11-29T23:00:00Z"},
          {"Id":"o","ChannelId":"c","Name":"o","StartDate":"2026-11-30T00:00:00.1234567+02:00","EndDate":"2026-11-30T01:00:00+02:00"},
          {"Id":"n","ChannelId":"c","Name":"n","StartDate":"2026-11-29T22:00:00.1234567","EndDate":"2026-11-29T23:00:00"}
        ]}"#,
    ));
    let list = block_on(c.livetv_programs(&[ChannelId("c".into())], FROM, TO)).expect("programs");
    assert_eq!(list.len(), 3);
    assert!(
        list.iter()
            .all(|p| p.start == list[0].start && p.end == list[0].end)
    );
}

#[test]
fn program_detail_has_overview_and_genres() {
    let id = "9ecfa099c8c4f0aae6e9fb0fd4b26b19";
    let c = jf(MockTransport::new().route_fixture(id, fx("jf-14-program-by-id.json")));
    let p = block_on(c.livetv_program(id)).expect("program");
    assert_get(
        &last(&c),
        &format!("https://tv.example.de/LiveTv/Programs/{id}?userId=u1"),
        15,
    );
    assert_eq!(
        p.overview.as_deref(),
        Some("Description of program 8 on sw1.")
    );
    assert_eq!(p.genres, ["Kids"]);
    assert_eq!(p.kind, ProgramKind::Kids);
    assert_eq!(p.channel.0, CH1);
}

#[test]
fn on_now_asks_for_airing_programs() {
    let c = jf(MockTransport::new()
        .route_fixture("Recommended", fx("jf-13-programs-recommended-airing.json")));
    let list = block_on(c.livetv_on_now(20)).expect("programs");
    assert_get(
        &last(&c),
        "https://tv.example.de/LiveTv/Programs/Recommended?userId=u1&isAiring=true&limit=20&enableImages=false",
        15,
    );
    assert_eq!(list.len(), 4);
}

#[test]
fn favourite_set_and_clear() {
    let c = jf(MockTransport::new().route_fixture("FavoriteItems/x", fx("jf-15-fav-set.json")));
    let ch = ChannelId("x".into());
    assert_eq!(
        block_on(c.livetv_set_favourite(&ch, true)),
        Ok(FavOrigin::Server)
    );
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (
            Method::Post,
            "https://tv.example.de/UserFavoriteItems/x?userId=u1"
        )
    );
    assert_eq!(r.timeout, Some(Duration::from_secs(15)));
    block_on(c.livetv_set_favourite(&ch, false)).expect("ok");
    assert_eq!(last(&c).method, Method::Delete);
    // no automatic retry: a failure is one request
    let c =
        jf(MockTransport::new().route_error("FavoriteItems/x", ErrorKind::Network { code: -1005 }));
    assert_eq!(
        block_on(c.livetv_set_favourite(&ch, true)),
        Err(GuideFailure::Offline)
    );
    assert_eq!(c.transport().requests().len(), 1);
}

// ---- open --------------------------------------------------------------------------------

fn open(c: &JellyfinClient<MockTransport>) -> Result<swiftly_livetv::LiveStreamHandle, OpenError> {
    block_on(c.open_live_stream(&ChannelId(CH1.into()), &json!({"Name": "p"}), 20_000_000, 7))
}

#[test]
fn open_request_and_handle() {
    let c = jf(MockTransport::new().route_fixture(
        "PlaybackInfo",
        fx("jf-31-playbackinfo-autoopen-direct.json"),
    ));
    let h = open(&c).expect("handle");
    let r = last(&c);
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url.as_str(),
        format!("https://tv.example.de/Items/{CH1}/PlaybackInfo?userId=u1")
    );
    assert_eq!(r.timeout, Some(Duration::from_secs(20)));
    assert_eq!(
        body(&r),
        json!({"DeviceProfile":{"Name":"p"},"MaxStreamingBitrate":20_000_000,"AutoOpenLiveStream":true,"IsPlayback":true,"EnableDirectPlay":true,"EnableDirectStream":true,"EnableTranscoding":true})
    );
    assert_eq!((h.channel.0.as_str(), h.generation), (CH1, 7));
    assert_eq!(
        h.close,
        CloseRef::Jellyfin {
            item_id: CH1.into(),
            live_stream_id: LIVE_ID.into(),
            play_session_id: "bba1f25b84704157adafcb091e53c996".into(),
            media_source_id: "f99bd79d0cd2b7c2d297e46a67d77a68".into(),
        }
    );
    let url = h.url.expose();
    assert!(
        url.starts_with(
            "https://tv.example.de/videos/3a33085b-4974-d822-ae39-eadb3da70de3/master.m3u8?"
        ),
        "{url}"
    );
    assert!(url.contains("ApiKey=TOKEN") && url.contains(&format!("LiveStreamId={LIVE_ID}")));
    assert_eq!(h.container.as_deref(), Some("hls"));
    assert_eq!(h.seekable, SeekInfo::SinceTuneIn);
    assert_eq!(h.tracks.len(), 2);
    // the token never shows in a Debug line
    assert!(!format!("{h:?}").contains("TOKEN"));
}

#[test]
fn open_without_live_stream_id_is_a_server_failure() {
    let c =
        jf(MockTransport::new()
            .route_fixture("PlaybackInfo", fx("jf-30-playbackinfo-noopen.json")));
    let e = open(&c).expect_err("no id");
    assert_eq!(e.failure, TuneFailure::Server(200));
    let c = jf(MockTransport::new().route("PlaybackInfo", 200, r#"{"MediaSources":[]}"#));
    assert_eq!(
        open(&c).expect_err("none").failure,
        TuneFailure::Server(200)
    );
}

#[test]
fn open_500_tuner_text_is_tuner_busy_and_can_retry_after_a_close() {
    let c = jf(MockTransport::new().route(
        "PlaybackInfo",
        500,
        &std::fs::read_to_string(fx("jf-51-tuner-busy.txt")).unwrap(),
    ));
    let e = open(&c).expect_err("busy");
    assert_eq!(
        e.failure,
        TuneFailure::TunerBusy {
            holder: None,
            can_end: false
        }
    );
    assert_eq!(e.status, Some(500));
    // one retry if the 500 comes within 3 s of a close (the caller keeps the clock)
    assert!(e.retry_after_close(Duration::from_millis(2_999)));
    assert!(e.retry_after_close(Duration::from_secs(3)));
    assert!(!e.retry_after_close(Duration::from_millis(3_001)));
    assert_eq!(
        c.transport().requests().len(),
        1,
        "the client never retries an open"
    );
}

#[test]
fn open_error_mapping() {
    let case = |status: u16, text: &str| {
        let c = jf(MockTransport::new().route("PlaybackInfo", status, text));
        open(&c).expect_err("failure")
    };
    let other_500 = case(500, "Object reference not set");
    assert_eq!(
        (other_500.failure.clone(), other_500.status),
        (TuneFailure::Server(500), Some(500))
    );
    assert!(other_500.retry_after_close(Duration::ZERO));
    assert_eq!(case(404, "").failure, TuneFailure::NotFound);
    assert_eq!(case(401, "").failure, TuneFailure::SessionExpired);
    assert_eq!(case(403, "").failure, TuneFailure::Denied);
    assert_eq!(case(502, "").failure, TuneFailure::Server(502));
    assert!(!case(404, "").retry_after_close(Duration::ZERO));
    let c =
        jf(MockTransport::new().route_error("PlaybackInfo", ErrorKind::Network { code: -1001 }));
    let e = open(&c).expect_err("timeout");
    assert_eq!((e.failure, e.status), (TuneFailure::Timeout, None));
    let c =
        jf(MockTransport::new().route_error("PlaybackInfo", ErrorKind::Network { code: -1009 }));
    assert_eq!(open(&c).expect_err("offline").failure, TuneFailure::Offline);
}

// ---- reports and close -------------------------------------------------------------------

fn close_ref() -> CloseRef {
    CloseRef::Jellyfin {
        item_id: CH1.into(),
        live_stream_id: LIVE_ID.into(),
        play_session_id: "e1f537360f8f473fa99119746da3d572".into(),
        media_source_id: "f99bd79d0cd2b7c2d297e46a67d77a68".into(),
    }
}

#[test]
fn reports_carry_the_live_stream_id() {
    let c = jf(MockTransport::new());
    let want = |ticks: i64, paused: bool| json!({"ItemId":CH1,"MediaSourceId":"f99bd79d0cd2b7c2d297e46a67d77a68","PlaySessionId":"e1f537360f8f473fa99119746da3d572","LiveStreamId":LIVE_ID,"PlayMethod":"Transcode","CanSeek":true,"IsPaused":paused,"PositionTicks":ticks});
    block_on(c.report_live_start(&close_ref(), 0)).expect("ok");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (Method::Post, "https://tv.example.de/Sessions/Playing")
    );
    assert_eq!(body(&r), want(0, false));
    block_on(c.report_live_progress(&close_ref(), 50, true)).expect("ok");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Sessions/Playing/Progress"
    );
    assert_eq!(body(&last(&c)), want(50, true));
    block_on(c.report_live_stopped(&close_ref(), 90)).expect("ok");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Sessions/Playing/Stopped"
    );
    assert_eq!(body(&last(&c)), want(90, false));
    assert_eq!(last(&c).timeout, Some(Duration::from_secs(10)));
}

#[test]
fn vod_reports_stay_free_of_live_stream_id() {
    let c = jf(MockTransport::new());
    let plan = swiftly_jellyfin::ReportPlan::from_file();
    block_on(c.report_start("it", &plan, 0, swiftly_jellyfin::TrackIndices::default()))
        .expect("ok");
    assert!(!String::from_utf8_lossy(last(&c).body.as_deref().unwrap()).contains("LiveStreamId"));
}

#[test]
fn one_open_one_close_call() {
    let c = jf(MockTransport::new().route_fixture(
        "PlaybackInfo",
        fx("jf-31-playbackinfo-autoopen-direct.json"),
    ));
    let h = open(&c).expect("handle");
    block_on(c.close_live_stream(&h.close)).expect("closed");
    let seen = c.transport().requests();
    let closes: Vec<_> = seen
        .iter()
        .filter(|r| r.url.path().ends_with("LiveStreams/Close"))
        .collect();
    assert_eq!(seen.len(), 2, "open + close and nothing else");
    assert_eq!(closes.len(), 1, "one open, one close");
    let r = closes[0];
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url.as_str(),
        format!("https://tv.example.de/LiveStreams/Close?liveStreamId={LIVE_ID}")
    );
    assert_eq!(r.body, None);
    assert_eq!(r.timeout, Some(Duration::from_secs(10)));
    assert!(
        !seen
            .iter()
            .any(|r| r.url.path().contains("Sessions/Playing")),
        "close does not report"
    );
}

#[test]
fn stopped_path_sends_no_close() {
    let c = jf(MockTransport::new().route_fixture(
        "PlaybackInfo",
        fx("jf-31-playbackinfo-autoopen-direct.json"),
    ));
    let h = open(&c).expect("handle");
    block_on(c.report_live_start(&h.close, 0)).expect("ok");
    block_on(c.report_live_stopped(&h.close, 10)).expect("ok");
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 3);
    assert!(
        !seen.iter().any(|r| r.url.path().contains("LiveStreams")),
        "Stopped is the only release"
    );
}

#[test]
fn a_failed_close_is_not_repeated() {
    // the server may have counted it: a second call could end another viewer's stream
    let c =
        jf(MockTransport::new()
            .route_error("LiveStreams/Close", ErrorKind::Network { code: -1005 }));
    assert!(block_on(c.close_live_stream(&close_ref())).is_err());
    assert_eq!(c.transport().requests().len(), 1);
    let c = jf(MockTransport::new().route("LiveStreams/Close", 500, "x"));
    assert!(block_on(c.close_live_stream(&close_ref())).is_err());
    assert_eq!(c.transport().requests().len(), 1);
}

#[test]
fn a_plex_close_ref_sends_nothing() {
    let c = jf(MockTransport::new());
    let plex = CloseRef::Plex {
        transcode_uuid: "t".into(),
        session_id: "s".into(),
    };
    assert!(block_on(c.close_live_stream(&plex)).is_err());
    assert!(c.transport().requests().is_empty());
}

// ---- Emby (never run against a Premiere server) ---------------------------------------------

#[test]
fn emby_unverified_channels_use_the_same_path() {
    let c = client(
        MockTransport::new().route_fixture("LiveTv/Channels", fx("jf-03-channels-basic.json")),
        ServerKind::Emby,
    );
    let page = block_on(c.livetv_channels(0, 75)).expect("page");
    assert_eq!(page.channels.len(), 6);
    let r = last(&c);
    assert_eq!(r.url.as_str(), CHANNELS_URL);
    assert!(r.header("X-Emby-Authorization").is_some() || r.header("Authorization").is_some());
}

#[test]
fn emby_unverified_favourite_goes_through_the_user_path() {
    let c = client(MockTransport::new(), ServerKind::Emby);
    block_on(c.livetv_set_favourite(&ChannelId("x".into()), true)).expect("ok");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Users/u1/FavoriteItems/x?userId=u1"
    );
}

#[test]
fn emby_unverified_open_and_close_keep_their_paths() {
    let c = client(
        MockTransport::new().route_fixture(
            "PlaybackInfo",
            fx("jf-31-playbackinfo-autoopen-direct.json"),
        ),
        ServerKind::Emby,
    );
    let h = open(&c).expect("handle");
    assert_eq!(
        last(&c).url.as_str(),
        format!("https://tv.example.de/Items/{CH1}/PlaybackInfo?userId=u1")
    );
    block_on(c.close_live_stream(&h.close)).expect("ok");
    assert!(
        last(&c)
            .url
            .as_str()
            .starts_with("https://tv.example.de/LiveStreams/Close?liveStreamId=")
    );
}

#[test]
fn emby_unverified_info_without_services_and_empty_channels_needs_premiere() {
    let c = client(
        MockTransport::new()
            .route_fixture("LiveTv/Info", fx("emby-01-livetv-info.json"))
            .route_fixture("LiveTv/GuideInfo", fx("emby-02-guideinfo.json"))
            .route_fixture("LiveTv/Channels", fx("emby-03-channels-basic.json")),
        ServerKind::Emby,
    );
    assert_eq!(
        block_on(c.livetv_availability()),
        Err(GuideFailure::NeedsPremiere)
    );
    let seen = c.transport().requests();
    let probe = seen.last().expect("probe");
    assert!(
        probe
            .url
            .as_str()
            .contains("LiveTv/Channels?userId=u1&startIndex=0&limit=1"),
        "{}",
        probe.url
    );
}

#[test]
fn emby_unverified_info_with_channels_is_available() {
    let c = client(
        MockTransport::new()
            .route_fixture("LiveTv/Info", fx("emby-01-livetv-info.json"))
            .route_fixture("LiveTv/GuideInfo", fx("emby-02-guideinfo.json"))
            .route_fixture("LiveTv/Channels", fx("jf-03-channels-basic.json")),
        ServerKind::Emby,
    );
    let a = block_on(c.livetv_availability()).expect("available");
    assert!(a.enabled);
    // Jellyfin does not probe: only Info and GuideInfo
    let j = jf(MockTransport::new()
        .route_fixture("LiveTv/Info", fx("jf-01-livetv-info.json"))
        .route_fixture("LiveTv/GuideInfo", fx("jf-02-guideinfo.json")));
    block_on(j.livetv_availability()).expect("a");
    assert_eq!(j.transport().requests().len(), 2);
}

// ---- A6: direct play or transcode ---------------------------------------------------------

#[test]
fn open_names_the_transcode_and_its_reason_from_the_playback_info() {
    use swiftly_livetv::PlayMethod;
    // jf-31's TranscodingUrl carries `TranscodeReasons=AudioCodecNotSupported`.
    let c = jf(MockTransport::new().route_fixture(
        "PlaybackInfo",
        fx("jf-31-playbackinfo-autoopen-direct.json"),
    ));
    assert_eq!(
        open(&c).expect("handle").method,
        PlayMethod::Transcode {
            reason_key: "Ton wird umgewandelt".into()
        }
    );
    // The same answer without a reason in the url: the generic text.
    let body = std::fs::read_to_string(fx("jf-31-playbackinfo-autoopen-direct.json"))
        .unwrap()
        .replace("TranscodeReasons=AudioCodecNotSupported", "X=1");
    let c = jf(MockTransport::new().route("PlaybackInfo", 200, &body));
    assert_eq!(
        open(&c).expect("handle").method,
        PlayMethod::Transcode {
            reason_key: "Wird umgewandelt".into()
        }
    );
}

// ---- A7: program flags --------------------------------------------------------------------

#[test]
fn programs_carry_repeat_hd_rating_and_episode_numbers() {
    let mut raw: Value =
        serde_json::from_str(&std::fs::read_to_string(fx("jf-10-programs-get.json")).unwrap())
            .unwrap();
    let first = &mut raw["Items"][0];
    first["IsRepeat"] = json!(true);
    first["IsHD"] = json!(true);
    first["OfficialRating"] = json!("TV-14");
    first["ParentIndexNumber"] = json!(2);
    first["IndexNumber"] = json!(5);
    let c = jf(MockTransport::new().route("LiveTv/Programs", 200, &raw.to_string()));
    let ids = vec![ChannelId(CH1.into())];
    let list = block_on(c.livetv_programs(&ids, FROM, TO)).expect("programs");
    let p = &list[0];
    assert_eq!(p.episode_title.as_deref(), Some("Sub 8"));
    assert_eq!((p.season, p.episode), (Some(2), Some(5)));
    assert!(p.is_repeat && p.is_hd);
    assert_eq!(p.rating.as_deref(), Some("TV-14"));
    assert_eq!(p.flag_keys(), ["Wiederholung", "HD"]);
    // What the server leaves out is false / none, never a guess.
    assert!(!list[1].is_repeat && !list[1].is_hd);
    assert_eq!(list[1].rating, None);
}

// ---- A14: who holds the tuner, and ending exactly that session ------------------------------

fn session(id: &str, user: &str, device: Option<&str>, item_type: &str, live: bool) -> Value {
    let mut s = json!({
        "Id": id, "UserId": user, "UserName": format!("name-{user}"), "DeviceName": format!("dev-{id}"),
        "NowPlayingItem": {"Name": "Swiftly One", "Type": item_type},
        "PlayState": if live { json!({"LiveStreamId": "ls"}) } else { json!({}) },
    });
    if let Some(d) = device {
        s["DeviceId"] = json!(d);
    }
    s
}

fn sessions(list: &[Value]) -> String {
    Value::Array(list.to_vec()).to_string()
}

#[test]
fn candidates_are_only_other_users_live_tv_sessions_with_a_device() {
    use swiftly_livetv::HolderCandidate;
    let body = sessions(&[
        // the signed-in user's own session on another device
        session("own-other-device", "u1", Some("tv0"), "TvChannel", true),
        // a movie, however busy
        session("movie", "u2", Some("tv2"), "Movie", false),
        // no device id
        session("nodevice", "u2", None, "TvChannel", true),
        // this device
        session("this-device", "u2", Some("dev"), "TvChannel", true),
        session("theirs", "u2", Some("tv1"), "TvChannel", true),
    ]);
    let c = jf(MockTransport::new().route("Sessions", 200, &body));
    let found = block_on(c.livetv_holder_candidates()).expect("candidates");
    assert_eq!(
        found,
        vec![HolderCandidate {
            session_id: "theirs".into(),
            user: Some("name-u2".into()),
            device: Some("dev-theirs".into()),
            channel: Some("Swiftly One".into()),
        }]
    );
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 1, "listing never stops anything");
    assert_eq!(seen[0].method, Method::Get);
}

#[test]
fn two_candidates_are_both_listed_and_nothing_is_stopped() {
    let body = sessions(&[
        session("a", "u2", Some("tv1"), "TvChannel", true),
        session("b", "u3", Some("tv2"), "TvChannel", true),
    ]);
    let c = jf(MockTransport::new().route("Sessions", 200, &body));
    let found = block_on(c.livetv_holder_candidates()).expect("candidates");
    assert_eq!(found.len(), 2);
    assert_eq!(c.transport().requests().len(), 1);
}

#[test]
fn ending_a_session_stops_exactly_that_id() {
    let c = jf(MockTransport::new().route("Sessions/theirs/Playing/Stop", 204, ""));
    block_on(c.livetv_end_session("theirs")).expect("stop");
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, Method::Post);
    assert_eq!(
        seen[0].url.as_str(),
        "https://tv.example.de/Sessions/theirs/Playing/Stop"
    );
}
