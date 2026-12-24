//! `LiveSource` over scripted servers: a Jellyfin capture and a Plex capture are mapped into the
//! `swiftly-livetv` types, and the guide cache path (read-through, refresh, stale, order of writes).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use common::Manual;
use common::script::{Script, list, param};
use futures_executor::block_on;
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_jellyfin::{ClientConfig, JellyfinClient, ServerKind, Session};
use swiftly_livetv::{
    ChannelId, CloseRef, CloseVia, EndFailure, GuideFailure, GuideScope, LiveTvProvider, Page,
    ServerFamily, SessionIds, TuneFailure, TuneRef,
};
use swiftly_net::HttpRequest;
use swiftly_plex::{PlexClient, PlexIdentity};
use swiftly_vm::Shared;
use swiftly_vm::livetv_source::{LiveCommon, LiveSource};

/// "Now" of the cache and the host: just before the captured airings.
const T0: f64 = 1_795_990_000.0;
const FROM: i64 = 1_795_990_000_000;
const TO: i64 = 1_796_000_000_000;
const MINUTE: f64 = 60.0;

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/livetv/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).expect("fixture")
}

fn setup() -> (Arc<Manual>, EpgCache, Scope) {
    let clock = Manual::at(T0);
    let c = clock.clone();
    let config = CacheConfig {
        now: Arc::new(move || swiftly_vm::Clock::now(&*c)),
        ..CacheConfig::default()
    };
    let epg = EpgCache::new(EntityCache::in_memory(config).expect("cache"));
    (clock, epg, Scope::new("https://tv.example.test", "u1"))
}

fn path(r: &HttpRequest) -> String {
    r.url.path().to_owned()
}

fn jellyfin_server() -> Arc<Script> {
    Script::new(|r| {
        let p = path(r);
        let name = if p.ends_with("/LiveTv/Info") {
            "jf-01-livetv-info.json"
        } else if p.ends_with("/LiveTv/GuideInfo") {
            "jf-02-guideinfo.json"
        } else if p.ends_with("/LiveTv/Channels") {
            "jf-03-channels-basic.json"
        } else if p.ends_with("/LiveTv/Programs/Recommended") {
            "jf-13-programs-recommended-airing.json"
        } else if p.ends_with("/LiveTv/Programs") {
            "jf-10-programs-get.json"
        } else {
            return None;
        };
        Some(fixture(name))
    })
}

fn jellyfin(
    net: &Arc<Script>,
    clock: &Arc<Manual>,
    epg: Option<EpgCache>,
    scope: &Scope,
) -> LiveSource<Script> {
    let client = JellyfinClient::new(
        Shared(net.clone()),
        "https://tv.example.test",
        ClientConfig::new("dev", "Test", "1.0"),
    )
    .unwrap();
    client.set_session(Some(Session {
        access_token: "TOKEN".into(),
        user_id: "u1".into(),
        user_name: "tester".into(),
        server_url: "https://tv.example.test".into(),
        kind: ServerKind::Jellyfin,
    }));
    LiveSource::jellyfin(
        Arc::new(client),
        serde_json::json!({}),
        0,
        LiveCommon::new(clock.clone(), epg, scope.clone()),
    )
}

fn plex_server() -> Arc<Script> {
    Script::new(|r| {
        let p = path(r);
        let name = if p.ends_with("/livetv/dvrs") {
            "plex-dvrs.json"
        } else if p.ends_with("/livetv/epg/channelmap") {
            "plex-channelmap.json"
        } else if p.ends_with("/livetv/epg/channels") {
            "plex-epg_channels.json"
        } else if p.ends_with("/grid") {
            "plex-grid.json"
        } else if p.ends_with("/hubs/onnow/all") {
            "plex-onnow.json"
        } else {
            return None;
        };
        Some(fixture(name))
    })
}

fn plex(
    net: &Arc<Script>,
    clock: &Arc<Manual>,
    epg: Option<EpgCache>,
    scope: &Scope,
) -> LiveSource<Script> {
    let identity = PlexIdentity::new("client-1", "1.0", "macOS", "Mac", "Test");
    let client = PlexClient::new(
        "http://192.0.2.10:32400".parse().unwrap(),
        "TOK",
        identity,
        Arc::new(Shared(net.clone())),
    );
    LiveSource::plex(
        Arc::new(client),
        LiveCommon::new(clock.clone(), epg, scope.clone()),
    )
}

fn ids(channels: &[swiftly_livetv::Channel]) -> Vec<ChannelId> {
    channels.iter().map(|c| c.id.clone()).collect()
}

// ---- mapping ----------------------------------------------------------------------------

#[test]
fn jellyfin_capture_maps_into_the_livetv_types() {
    let (clock, _, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    assert_eq!(src.family(), ServerFamily::Jellyfin);
    assert_eq!(src.guide_scope(), GuideScope::PerChannel);

    let a = block_on(src.availability()).unwrap();
    assert!(a.enabled);
    assert_eq!(a.guide_days.0, 1_795_991_722_824);

    let page = block_on(src.channels(Page::from(0))).unwrap();
    assert_eq!(
        (page.channels.len(), page.start, page.total),
        (6, 0, Some(6))
    );
    let first = &page.channels[0];
    assert_eq!(
        (first.number.text.as_str(), first.name.as_str()),
        ("101", "Swiftly One")
    );

    let chan = ids(&page.channels);
    let programs = block_on(src.programs(&chan, FROM, TO, 1)).unwrap();
    assert_eq!(programs.len(), 4);
    assert!(
        programs
            .iter()
            .all(|p| p.is_valid() && chan.contains(&p.channel))
    );
    assert_eq!(programs[0].channel, chan[0]);
    assert_eq!(net.count("channelIds="), 1, "one GET for six channels");

    let now = block_on(src.on_now(10)).unwrap();
    assert!(now.iter().all(|p| p.is_valid()));
}

#[test]
fn plex_capture_maps_into_the_livetv_types() {
    let (clock, _, scope) = setup();
    let net = plex_server();
    let src = plex(&net, &clock, None, &scope);
    assert_eq!(src.family(), ServerFamily::Plex);
    assert_eq!(src.guide_scope(), GuideScope::Global);

    let a = block_on(src.availability()).unwrap();
    assert!(a.enabled);
    assert_eq!(a.tuner.count, Some(1), "tuners is a string on the wire");
    assert_eq!(a.guide_days.0, (T0 * 1000.0) as i64);

    let page = block_on(src.channels(Page::from(0))).unwrap();
    assert!(!page.channels.is_empty());
    assert_eq!(page.total, u32::try_from(page.channels.len()).ok());
    assert_eq!(page.channels[0].id, ChannelId("101.emu".into()));
    // The list is paged locally: the second page asks no server.
    let calls = net.urls().len();
    let second = block_on(src.channels(Page { start: 1, limit: 1 })).unwrap();
    assert_eq!(second.channels.len(), 1.min(page.channels.len() - 1));
    assert_eq!(net.urls().len(), calls);

    let chan = ids(&page.channels);
    let programs = block_on(src.programs(&chan, FROM, TO, 1)).unwrap();
    assert!(!programs.is_empty());
    assert!(
        programs
            .iter()
            .all(|p| p.is_valid() && chan.contains(&p.channel))
    );
    assert!(programs[0].id.0.contains('@'), "ratingKey@beginsAt");
    assert_eq!(net.count("/grid"), 1);

    // A channel list of one asks the same single grid and keeps only that channel.
    let one = block_on(src.programs(&chan[..1], FROM, TO, 2)).unwrap();
    assert!(one.iter().all(|p| p.channel == chan[0]));

    assert!(matches!(
        block_on(src.open(
            &TuneRef::Jellyfin {
                item_id: "x".into()
            },
            1,
            &swiftly_livetv::SessionIds {
                session_id: "s".into()
            }
        )),
        Err(swiftly_livetv::TuneFailure::NotFound)
    ));
    assert_eq!(
        block_on(src.set_favourite(&chan[0], true)).unwrap(),
        swiftly_livetv::FavOrigin::Local
    );
    assert_eq!(net.count("favorite"), 0);
}

#[test]
fn an_empty_channel_list_sends_no_request() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    assert_eq!(block_on(src.programs(&[], FROM, TO, 1)).unwrap(), vec![]);
    assert_eq!(block_on(src.refresh_guide(&[], FROM, TO)).unwrap(), vec![]);
    let read = block_on(src.guide(&[], FROM, TO));
    assert!(read.programs.is_empty() && read.failure.is_none());
    assert!(net.urls().is_empty(), "nothing asked: {:?}", net.urls());

    let net = plex_server();
    let src = plex(&net, &clock, Some(epg), &scope);
    assert_eq!(block_on(src.programs(&[], FROM, TO, 1)).unwrap(), vec![]);
    assert!(net.urls().is_empty());
}

// ---- cache ------------------------------------------------------------------------------

#[test]
fn guide_is_read_through_the_cache_until_the_slots_go_stale() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);

    let channels = block_on(src.refresh_channels()).unwrap();
    assert_eq!(epg.channels(&scope).len(), 6);
    let chan = ids(&channels);

    let first = block_on(src.guide(&chan, FROM, TO));
    assert!(!first.from_cache && first.failure.is_none());
    assert_eq!(first.programs.len(), 4);
    assert_eq!(net.count("LiveTv/Programs"), 1);

    // Fresh slots: served from the cache, nothing fetched.
    let again = block_on(src.guide(&chan, FROM, TO));
    assert!(again.from_cache && again.failure.is_none());
    assert_eq!(again.programs, first.programs);
    assert_eq!(net.count("LiveTv/Programs"), 1);

    // Past the 15 minute TTL the guide refreshes in the background of the read.
    clock.set(T0 + 16.0 * MINUTE);
    let stale = block_on(src.guide(&chan, FROM, TO));
    assert!(!stale.from_cache);
    assert_eq!(net.count("LiveTv/Programs"), 2);

    // A failed refresh still answers from the cache and says why.
    clock.set(T0 + 40.0 * MINUTE);
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let down = block_on(src.guide(&chan, FROM, TO));
    assert!(down.from_cache);
    assert_eq!(down.failure, Some(GuideFailure::Offline));
    assert_eq!(down.programs, first.programs);
}

#[test]
fn channels_are_stored_before_programs() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    // No channel list yet: the guide refresh fetches it first, then the programs.
    let chan: Vec<ChannelId> = ["3a33085b4974d822ae39eadb3da70de3"]
        .iter()
        .map(|s| ChannelId((*s).into()))
        .collect();
    let programs = block_on(src.refresh_guide(&chan, FROM, TO)).unwrap();
    assert!(!programs.is_empty());
    let urls = net.urls();
    let at = |needle: &str| urls.iter().position(|u| u.contains(needle)).unwrap();
    assert!(at("LiveTv/Channels") < at("LiveTv/Programs"));
    assert_eq!(epg.channels(&scope).len(), 6);
    assert!(!epg.programs(&scope, &chan, FROM, TO).is_empty());
}

#[test]
fn plex_guide_is_one_grid_for_the_whole_lineup_and_marks_every_channel() {
    let (clock, epg, scope) = setup();
    let net = plex_server();
    let src = plex(&net, &clock, Some(epg.clone()), &scope);
    let channels = block_on(src.refresh_channels()).unwrap();
    let chan = ids(&channels);

    // Ask for ONE channel: the grid is global, so every channel of the lineup counts as loaded.
    let one = block_on(src.guide(&chan[..1], FROM, TO));
    assert!(!one.from_cache && one.failure.is_none());
    assert_eq!(net.count("/grid"), 1);
    let rest = block_on(src.guide(&chan, FROM, TO));
    assert!(
        rest.from_cache,
        "the other channels were marked by the same grid"
    );
    assert_eq!(net.count("/grid"), 1);
    assert!(!rest.programs.is_empty());
}

// ---- overlapping refreshes --------------------------------------------------------------

/// Polls `f` once with a waker that does nothing (the tests drive the futures by hand).
fn poll_once<F: Future + ?Sized>(f: &mut Pin<Box<F>>) -> Poll<F::Output> {
    f.as_mut().poll(&mut Context::from_waker(Waker::noop()))
}

/// Polls `f` until it is ready; the gate of the script must be open.
fn drive<F: Future + ?Sized>(f: &mut Pin<Box<F>>) -> F::Output {
    for _ in 0..1000 {
        if let Poll::Ready(v) = poll_once(f) {
            return v;
        }
    }
    panic!("the future never finished");
}

#[test]
fn a_channel_refresh_started_after_a_guide_does_not_cost_the_guide_its_programs() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    let chan = ids(&block_on(src.refresh_channels()).unwrap());

    net.gate.close();
    let mut guide = Box::pin(src.guide(&chan, FROM, TO));
    assert!(poll_once(&mut guide).is_pending());
    let mut channels = Box::pin(src.refresh_channels());
    assert!(poll_once(&mut channels).is_pending());
    net.gate.open();
    drive(&mut channels).unwrap();
    let read = drive(&mut guide);

    assert_eq!(read.failure, None);
    assert!(!read.from_cache, "the guide was fetched, not lost");
    assert_eq!(read.programs.len(), 4);
}

#[test]
fn a_channel_refresh_that_started_first_does_not_drop_the_programs_of_a_later_guide() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    let chan = ids(&block_on(src.refresh_channels()).unwrap());

    net.gate.close();
    let mut channels = Box::pin(src.refresh_channels());
    assert!(poll_once(&mut channels).is_pending());
    let mut guide = Box::pin(src.guide(&chan, FROM, TO));
    assert!(poll_once(&mut guide).is_pending());
    net.gate.open();
    drive(&mut channels).unwrap();
    let read = drive(&mut guide);

    assert_eq!(read.programs.len(), 4);
    assert_eq!(
        epg.programs(&scope, &chan, FROM, TO).len(),
        4,
        "the newer guide refresh is the one that is stored"
    );
}

/// F-42: the channel list and the guide open together, and each of them asked a slow server for every page.
#[test]
fn a_channel_list_two_models_ask_for_together_is_fetched_once() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);

    net.gate.close();
    let mut rows = Box::pin(src.refresh_channels());
    assert!(poll_once(&mut rows).is_pending());
    let mut guide = Box::pin(src.all_channels());
    assert!(poll_once(&mut guide).is_pending());
    net.gate.open();
    let rows = drive(&mut rows).unwrap();
    let guide = drive(&mut guide).unwrap();

    assert_eq!(ids(&rows), ids(&guide));
    assert_eq!(rows.len(), 6);
    assert_eq!(net.count("LiveTv/Channels"), 1);
    // The answer is not kept: a later refresh asks the server again.
    block_on(src.all_channels()).unwrap();
    assert_eq!(net.count("LiveTv/Channels"), 2);
}

/// 375 channels, five pages; asking for a later page closes the gate, so its answer waits for the test.
fn big_lineup() -> Arc<Script> {
    let gate: Arc<std::sync::OnceLock<Arc<common::Gate>>> = Arc::default();
    let held = Arc::clone(&gate);
    let net = Script::new(move |r| {
        if !path(r).ends_with("/LiveTv/Channels") {
            return None;
        }
        let start: usize = param(r, "startIndex")?.parse().ok()?;
        if start > 0 {
            held.get()?.close();
        }
        let page: Vec<_> = (start..(start + 75).min(375))
            .map(|i| {
                serde_json::json!({"Id": format!("c{i:03}"), "Name": format!("Sender {i}"),
                    "Type": "TvChannel", "ChannelNumber": (i + 1).to_string()})
            })
            .collect();
        Some(list(&page, 375))
    });
    assert!(gate.set(Arc::clone(&net.gate)).is_ok());
    net
}

/// F-42: five pages of two seconds each were asked for one after the other, ten seconds without a channel.
#[test]
fn the_pages_after_the_first_are_asked_for_together() {
    let (clock, epg, scope) = setup();
    let net = big_lineup();
    let src = jellyfin(&net, &clock, Some(epg), &scope);

    let mut fetch = Box::pin(src.refresh_channels());
    assert!(poll_once(&mut fetch).is_pending());
    assert_eq!(net.count("LiveTv/Channels"), 5);
    net.gate.open();
    let all = drive(&mut fetch).unwrap();

    // In the server's order, whatever answered first.
    let expected: Vec<String> = (0..375).map(|i| format!("c{i:03}")).collect();
    let got: Vec<String> = ids(&all).into_iter().map(|id| id.0).collect();
    assert_eq!(got, expected);
    assert_eq!(net.count("LiveTv/Channels"), 5);
}

/// A server that gives fewer channels than asked for loses none of them.
#[test]
fn short_pages_are_walked_one_after_the_other() {
    let (clock, _, scope) = setup();
    let net = Script::new(|r| {
        let start: usize = param(r, "startIndex")?.parse().ok()?;
        let page: Vec<_> = (start..(start + 50).min(120))
            .map(
                |i| serde_json::json!({"Id": format!("c{i:03}"), "Name": "S", "Type": "TvChannel"}),
            )
            .collect();
        Some(list(&page, 120))
    });
    let src = jellyfin(&net, &clock, None, &scope);
    let got = ids(&block_on(src.refresh_channels()).unwrap());
    let expected: Vec<ChannelId> = (0..120).map(|i| ChannelId(format!("c{i:03}"))).collect();
    assert_eq!(got, expected);
    assert_eq!(net.count("LiveTv/Channels"), 3);
}

#[test]
fn a_failed_page_fails_the_list_and_the_next_try_brings_all_of_it() {
    let (clock, epg, scope) = setup();
    let net = big_lineup();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);

    *net.refuse.lock().unwrap() =
        Some(|r| (param(r, "startIndex").as_deref() == Some("150")).then_some(500));
    let mut fetch = Box::pin(src.refresh_channels());
    let failed = loop {
        net.gate.open();
        if let Poll::Ready(v) = poll_once(&mut fetch) {
            break v;
        }
    };
    assert_eq!(failed, Err(GuideFailure::Server));
    assert!(
        epg.channels(&scope).is_empty(),
        "half a list is never stored"
    );

    *net.refuse.lock().unwrap() = None;
    let mut fetch = Box::pin(src.refresh_channels());
    let all = loop {
        net.gate.open();
        if let Poll::Ready(v) = poll_once(&mut fetch) {
            break v;
        }
    };
    assert_eq!(all.unwrap().len(), 375);
    assert_eq!(epg.channels(&scope).len(), 375);
}

#[test]
fn a_dropped_channel_fetch_leaves_the_other_asker_its_answer() {
    let (clock, _, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);

    net.gate.close();
    let mut first = Box::pin(src.all_channels());
    assert!(poll_once(&mut first).is_pending());
    let mut second = Box::pin(src.refresh_channels());
    assert!(poll_once(&mut second).is_pending());
    drop(first);
    net.gate.open();
    assert_eq!(drive(&mut second).unwrap().len(), 6);

    // A failure reaches both and is not kept either.
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(block_on(src.all_channels()), Err(GuideFailure::Offline));
    net.offline
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(block_on(src.all_channels()).unwrap().len(), 6);
}

#[test]
fn two_overlapping_guides_both_answer_with_what_they_fetched() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    let chan = ids(&block_on(src.refresh_channels()).unwrap());

    net.gate.close();
    let mut first = Box::pin(src.guide(&chan, FROM, TO));
    assert!(poll_once(&mut first).is_pending());
    let mut second = Box::pin(src.guide(&chan, FROM, TO));
    assert!(poll_once(&mut second).is_pending());
    net.gate.open();
    // The first one finishes while the second one's refresh is the newer: its write is dropped.
    let a = drive(&mut first);
    assert_eq!((a.failure, a.programs.len()), (None, 4));
    let b = drive(&mut second);
    assert_eq!((b.failure, b.programs.len()), (None, 4));
}

#[test]
fn a_cache_that_cannot_store_does_not_hide_the_fetched_guide() {
    let (clock, epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, Some(epg.clone()), &scope);
    let chan = ids(&block_on(src.refresh_channels()).unwrap());

    epg.set_offline(true);
    let read = block_on(src.guide(&chan, FROM, TO));
    assert_eq!(read.failure, None);
    assert_eq!(read.programs.len(), 4);
}

// ---- close: exactly one release per open -------------------------------------------------

fn jellyfin_close_ref(live_stream_id: &str) -> CloseRef {
    CloseRef::Jellyfin {
        item_id: "chan1".into(),
        live_stream_id: live_stream_id.into(),
        play_session_id: "play1".into(),
        media_source_id: "ms1".into(),
    }
}

fn plex_close_ref(uuid: &str) -> CloseRef {
    CloseRef::Plex {
        transcode_uuid: uuid.into(),
        session_id: "sess1".into(),
    }
}

#[test]
fn jellyfin_close_after_an_acknowledged_start_is_one_stopped_and_no_stream_close() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    let handle = jellyfin_close_ref("ls1");
    block_on(src.close(&handle, CloseVia::Stopped));
    block_on(src.close(&handle, CloseVia::Stopped));
    assert_eq!(net.count("Sessions/Playing/Stopped"), 1);
    assert_eq!(net.count("LiveStreams/Close"), 0);
}

#[test]
fn jellyfin_close_without_an_acknowledged_start_is_one_stream_close_and_no_stopped() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    let handle = jellyfin_close_ref("ls1");
    block_on(src.close(&handle, CloseVia::LiveStreams));
    block_on(src.close(&handle, CloseVia::LiveStreams));
    assert_eq!(net.count("LiveStreams/Close"), 1);
    assert_eq!(net.count("Sessions/Playing/Stopped"), 0);
}

#[test]
fn jellyfin_close_never_sends_both_paths_for_one_open() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    let handle = jellyfin_close_ref("ls1");
    block_on(src.close(&handle, CloseVia::LiveStreams));
    block_on(src.close(&handle, CloseVia::Stopped));
    assert_eq!(
        net.count("LiveStreams/Close") + net.count("Sessions/Playing/Stopped"),
        1
    );
}

#[test]
fn every_open_gets_its_own_close() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    block_on(src.close(&jellyfin_close_ref("ls1"), CloseVia::LiveStreams));
    block_on(src.close(&jellyfin_close_ref("ls2"), CloseVia::LiveStreams));
    assert_eq!(net.count("LiveStreams/Close"), 2);
}

/// The server hands the same live stream id to every open of one channel (it counts consumers), only the play
/// session differs. A second open of the same channel must get its own close, or its consumer is never released
/// and the tuner stays busy (found on Android TV: tune 105, zap, leave, tune 105 again, leave).
#[test]
fn a_second_open_of_the_same_channel_gets_its_own_close() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    let open = |play: &str| CloseRef::Jellyfin {
        item_id: "chan1".into(),
        live_stream_id: "ls-shared".into(),
        play_session_id: play.into(),
        media_source_id: "ms1".into(),
    };
    block_on(src.close(&open("play-a"), CloseVia::LiveStreams));
    block_on(src.close(&open("play-b"), CloseVia::LiveStreams));
    // Still one close per open: the same open twice sends nothing more.
    block_on(src.close(&open("play-b"), CloseVia::LiveStreams));
    assert_eq!(net.count("LiveStreams/Close"), 2);
}

#[test]
fn a_failed_close_is_not_repeated() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let src = jellyfin(&net, &clock, None, &scope);
    let handle = jellyfin_close_ref("ls1");
    block_on(src.close(&handle, CloseVia::LiveStreams));
    net.offline
        .store(false, std::sync::atomic::Ordering::SeqCst);
    block_on(src.close(&handle, CloseVia::LiveStreams));
    // The server counts consumers and does not check who lets go: a repeat could end another viewer's stream.
    assert_eq!(net.count("LiveStreams/Close"), 1);
}

#[test]
fn plex_close_is_one_stop_whatever_the_via_and_never_repeated() {
    let (clock, _epg, scope) = setup();
    let net = plex_server();
    let src = plex(&net, &clock, None, &scope);
    let handle = plex_close_ref("uuid1");
    block_on(src.close(&handle, CloseVia::Stopped));
    block_on(src.close(&handle, CloseVia::LiveStreams));
    block_on(src.close(&handle, CloseVia::Stopped));
    assert_eq!(net.count("/video/:/transcode/universal/stop"), 1);
    block_on(src.close(&plex_close_ref("uuid2"), CloseVia::LiveStreams));
    assert_eq!(net.count("/video/:/transcode/universal/stop"), 2);
}

/// Plex gives every tune its own transcode uuid (`Media.uuid`, the stop key), while the player's session id
/// stays the same for the whole player (zaps keep it). So the second open of one channel in the same player has
/// a different uuid and must get its own stop; the key is the uuid, never the session id alone.
#[test]
fn plex_a_second_open_of_the_same_channel_in_one_player_gets_its_own_stop() {
    let (clock, _epg, scope) = setup();
    let net = plex_server();
    let src = plex(&net, &clock, None, &scope);
    // Same player session id ("sess1"), two tunes of the same channel, two uuids.
    block_on(src.close(&plex_close_ref("uuid-a"), CloseVia::LiveStreams));
    block_on(src.close(&plex_close_ref("uuid-b"), CloseVia::LiveStreams));
    // The same open twice sends nothing more.
    block_on(src.close(&plex_close_ref("uuid-b"), CloseVia::Stopped));
    assert_eq!(net.count("/video/:/transcode/universal/stop"), 2);
}

#[test]
fn the_memory_of_closed_streams_is_bounded() {
    let (clock, _epg, scope) = setup();
    let net = jellyfin_server();
    let src = jellyfin(&net, &clock, None, &scope);
    for n in 0..1000 {
        block_on(src.close(
            &jellyfin_close_ref(&format!("ls{n}")),
            CloseVia::LiveStreams,
        ));
    }
    assert_eq!(net.count("LiveStreams/Close"), 1000);
    // The newest ones are still remembered, the oldest were let go.
    block_on(src.close(&jellyfin_close_ref("ls999"), CloseVia::LiveStreams));
    assert_eq!(net.count("LiveStreams/Close"), 1000);
}

// ---- track change on a live channel: the same stream, no close, no open ------------------------

fn live_handle(live_stream_id: &str) -> swiftly_livetv::LiveStreamHandle {
    swiftly_livetv::LiveStreamHandle {
        channel: ChannelId("chan1".into()),
        generation: 7,
        close: jellyfin_close_ref(live_stream_id),
        url: swiftly_livetv::SecretUrl::new("https://tv.example.test/old.m3u8?ApiKey=k"),
        container: Some("ts".into()),
        seekable: swiftly_livetv::SeekInfo::SinceTuneIn,
        tracks: vec![],
        method: swiftly_livetv::PlayMethod::DirectPlay,
    }
}

// ---- A14: tuner busy, candidates and ending exactly one session ------------------------------

const BUSY_TEXT: &str = "Error processing request. Tuner limit reached.";

fn live_session(id: &str, user: &str, device: &str) -> serde_json::Value {
    serde_json::json!({"Id": id, "UserId": user, "UserName": user, "DeviceId": device,
        "DeviceName": device, "NowPlayingItem": {"Name": "One", "Type": "TvChannel"},
        "PlayState": {"LiveStreamId": "ls"}})
}

/// A Jellyfin source whose server lists `sessions`; `admin` is what the host told it.
fn busy_jellyfin(
    admin: bool,
    sessions: Vec<serde_json::Value>,
) -> (Arc<Script>, LiveSource<Script>) {
    let (clock, _epg, scope) = setup();
    let body = serde_json::Value::Array(sessions).to_string();
    let net = Script::new(move |r| {
        let p = path(r);
        if p.ends_with("/Sessions") {
            Some(body.clone())
        } else if p.ends_with("/Playing/Stop") {
            Some(String::new())
        } else if p.ends_with("/Users/u1") {
            Some(r#"{"Policy":{"IsAdministrator":true}}"#.to_owned())
        } else {
            None
        }
    });
    let src = jellyfin(&net, &clock, None, &scope).with_admin(admin);
    (net, src)
}

fn open_busy(net: &Arc<Script>, src: &LiveSource<Script>) -> TuneFailure {
    *net.force_path.lock().unwrap() = Some(("/PlaybackInfo".to_owned(), 500, BUSY_TEXT.to_owned()));
    let failure = block_on(src.open(
        &TuneRef::Jellyfin {
            item_id: "chan1".into(),
        },
        1,
        &SessionIds {
            session_id: "s".into(),
        },
    ))
    .expect_err("busy");
    *net.force_path.lock().unwrap() = None;
    failure
}

fn busy(can_end: bool) -> TuneFailure {
    TuneFailure::TunerBusy {
        holder: None,
        can_end,
    }
}

#[test]
fn jellyfin_track_change_asks_playback_info_with_the_same_stream_and_opens_and_closes_nothing() {
    let (clock, _epg, scope) = setup();
    let net = Script::new(|r| {
        path(r).ends_with("/PlaybackInfo").then(|| {
            r#"{"PlaySessionId":"play1","MediaSources":[{"Id":"ms1","LiveStreamId":"ls1","TranscodingUrl":"/videos/x/new.m3u8?AudioStreamIndex=2"}]}"#
                .to_owned()
        })
    });
    let src = jellyfin(&net, &clock, None, &scope);
    let new = block_on(src.change_tracks(&live_handle("ls1"), Some(2), None)).unwrap();
    assert_eq!(
        new.close,
        jellyfin_close_ref("ls1"),
        "the same LiveStreamId"
    );
    assert_eq!(new.generation, 7);
    assert!(new.url.expose().contains("new.m3u8"));
    assert_eq!(net.count("PlaybackInfo"), 1);
    assert!(net.urls().iter().any(|u| u.contains("liveStreamId=ls1")));
    assert_eq!(net.count("LiveStreams/Close"), 0);
    assert_eq!(net.count("LiveStreams/Open"), 0);
    assert_eq!(net.count("Sessions/Playing/Stopped"), 0);
}

#[test]
fn plex_track_change_needs_a_retune_and_sends_nothing() {
    let (clock, _epg, scope) = setup();
    let net = plex_server();
    let src = plex(&net, &clock, None, &scope);
    let h = swiftly_livetv::LiveStreamHandle {
        close: plex_close_ref("u1"),
        ..live_handle("x")
    };
    let r = block_on(src.change_tracks(&h, Some(2), None));
    assert_eq!(r.unwrap_err(), swiftly_livetv::TuneFailure::Stale);
    assert!(net.urls().is_empty());
}

#[test]
fn a_non_admin_sends_no_candidates_call_and_cannot_end() {
    let (net, src) = busy_jellyfin(false, vec![live_session("theirs", "u2", "tv1")]);
    assert_eq!(open_busy(&net, &src), busy(false));
    assert!(block_on(src.busy_candidates()).is_empty());
    assert_eq!(net.count("/Sessions"), 0, "not even the list is asked for");
    assert_eq!(
        block_on(src.end_session("theirs")),
        Err(EndFailure::NotOnThisServer)
    );
    assert_eq!(net.count("Playing/Stop"), 0);
}

#[test]
fn an_admin_with_one_candidate_can_end_it_with_one_call() {
    let (net, src) = busy_jellyfin(true, vec![live_session("theirs", "u2", "tv1")]);
    assert_eq!(open_busy(&net, &src), busy(true));
    let found = block_on(src.busy_candidates());
    assert_eq!(found.len(), 1);
    assert_eq!(block_on(src.end_session(&found[0].session_id)), Ok(()));
    assert_eq!(net.count("Sessions/theirs/Playing/Stop"), 1);
    assert_eq!(net.count("Playing/Stop"), 1);
}

#[test]
fn an_admin_with_two_candidates_stops_nothing_by_itself() {
    let (net, src) = busy_jellyfin(
        true,
        vec![
            live_session("a", "u2", "tv1"),
            live_session("b", "u3", "tv2"),
        ],
    );
    assert_eq!(open_busy(&net, &src), busy(true));
    assert_eq!(block_on(src.busy_candidates()).len(), 2);
    assert_eq!(net.count("Playing/Stop"), 0);
}

#[test]
fn an_admin_without_a_candidate_has_no_end_button() {
    // Only the admin's own session holds the tuner.
    let (net, src) = busy_jellyfin(true, vec![live_session("mine", "u1", "tv0")]);
    assert_eq!(open_busy(&net, &src), busy(false));
}

#[test]
fn the_admin_state_is_read_from_the_server_policy() {
    let (net, src) = busy_jellyfin(false, vec![live_session("theirs", "u2", "tv1")]);
    block_on(src.refresh_admin());
    assert_eq!(net.count("/Users/u1"), 1);
    assert_eq!(open_busy(&net, &src), busy(true));
}

/// A Jellyfin source nobody told the admin state (every shell builds it like this); the server's policy says `admin`.
fn untold_jellyfin(admin: bool) -> (Arc<Script>, LiveSource<Script>) {
    let (clock, _epg, scope) = setup();
    let body = serde_json::json!([live_session("theirs", "u2", "tv1")]).to_string();
    let net = Script::new(move |r| {
        let p = path(r);
        if p.ends_with("/Sessions") {
            Some(body.clone())
        } else if p.ends_with("/Playing/Stop") {
            Some(String::new())
        } else if p.ends_with("/Users/u1") {
            Some(format!(r#"{{"Policy":{{"IsAdministrator":{admin}}}}}"#))
        } else {
            None
        }
    });
    let src = jellyfin(&net, &clock, None, &scope);
    (net, src)
}

#[test]
fn a_busy_tuner_asks_for_the_admin_state_nobody_passed() {
    let (net, src) = untold_jellyfin(true);
    assert_eq!(net.count("/Users/u1"), 0, "not before a tuner is busy");
    assert_eq!(open_busy(&net, &src), busy(true));
    let found = block_on(src.busy_candidates());
    assert_eq!(found.len(), 1);
    assert_eq!(block_on(src.end_session(&found[0].session_id)), Ok(()));
    assert_eq!(net.count("/Users/u1"), 1, "asked once");
    assert_eq!(net.count("Sessions/theirs/Playing/Stop"), 1);
}

#[test]
fn a_busy_tuner_of_a_plain_user_asks_once_and_never_for_the_sessions() {
    let (net, src) = untold_jellyfin(false);
    assert_eq!(open_busy(&net, &src), busy(false));
    assert_eq!(open_busy(&net, &src), busy(false));
    assert_eq!(net.count("/Users/u1"), 1);
    assert_eq!(net.count("/Sessions"), 0);
    assert_eq!(
        block_on(src.end_session("theirs")),
        Err(EndFailure::NotOnThisServer)
    );
}

#[test]
fn an_admin_question_without_an_answer_is_asked_again() {
    let (net, src) = untold_jellyfin(true);
    *net.refuse.lock().unwrap() = Some(|r| r.url.path().ends_with("/Users/u1").then_some(500));
    assert_eq!(open_busy(&net, &src), busy(false));
    *net.refuse.lock().unwrap() = None;
    assert_eq!(open_busy(&net, &src), busy(true));
}

#[test]
fn a_plex_session_list_tells_the_owner_nobody_named() {
    let (clock, _epg, scope) = setup();
    let net = Script::new(|r| {
        path(r).ends_with("/status/sessions").then(|| {
            r#"{"MediaContainer":{"Metadata":[{"live":"1","title":"One","User":{"id":"8","title":"bob"},"Session":{"id":"s-theirs"},"Player":{"machineIdentifier":"tv1","title":"TV"}}]}}"#
                .to_owned()
        })
    });
    let src = plex(&net, &clock, None, &scope);
    assert_eq!(block_on(src.busy_candidates()).len(), 1);

    // A guest is refused once and not asked for again.
    let guest = plex(&net, &clock, None, &scope);
    *net.refuse.lock().unwrap() =
        Some(|r| r.url.path().ends_with("/status/sessions").then_some(403));
    assert!(block_on(guest.busy_candidates()).is_empty());
    let asked = net.count("/status/sessions");
    assert!(block_on(guest.busy_candidates()).is_empty());
    assert_eq!(net.count("/status/sessions"), asked);
    assert_eq!(
        block_on(guest.end_session("s-theirs")),
        Err(EndFailure::NotOnThisServer)
    );
}

// ---- Plex live channels from the raw captures ---------------------------------------------

#[test]
fn live_channels() {
    // The raw answers of a real Plex Media Server (DVR with an HDHomeRun, three channels): the
    // channel list must load, never end as a failed list.
    let (clock, _, scope) = setup();
    let net = Script::new(|r| {
        let p = path(r);
        let name = if p.ends_with("/livetv/dvrs") {
            "plex-capture-dvrs.json"
        } else if p.ends_with("/livetv/epg/channelmap") {
            "plex-capture-channelmap.json"
        } else if p.ends_with("/livetv/epg/channels") {
            "plex-capture-epg-channels.json"
        } else {
            return None;
        };
        Some(fixture(name))
    });
    let src = plex(&net, &clock, None, &scope);
    let a = block_on(src.availability()).expect("availability");
    assert!(a.enabled);
    let page = block_on(src.channels(Page::from(0))).expect("channels");
    let names: Vec<&str> = page.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Swiftly One", "Swiftly Two", "Swiftly NoEPG"]);
    assert_eq!(page.total, Some(3));
}

#[test]
fn live_channels_provider_down_is_a_failure_not_an_empty_list() {
    // The guide provider (XMLTV) is down: the server still answers 200, with no names and a
    // channel map without keys. That is a failed list ("try again"), never "no channels".
    let (clock, _, scope) = setup();
    let net = Script::new(|r| {
        let p = path(r);
        if p.ends_with("/livetv/dvrs") {
            Some(fixture("plex-capture-dvrs.json"))
        } else if p.ends_with("/livetv/epg/channelmap") {
            Some(r#"{"MediaContainer":{"size":3,"ChannelMapping":[{"deviceIdentifier":"101","favorite":"0"},{"deviceIdentifier":"102","favorite":"0"}]}}"#.to_owned())
        } else if p.ends_with("/livetv/epg/channels") {
            Some(r#"{"MediaContainer":{"size":0,"message":"Error communicating with provider","status":-2}}"#.to_owned())
        } else {
            None
        }
    });
    let src = plex(&net, &clock, None, &scope);
    assert_eq!(
        block_on(src.channels(Page::from(0))).err(),
        Some(swiftly_livetv::GuideFailure::Server)
    );
}

// ---- Engine (v1) -------------------------------------------------------------------------

fn engine_fixture(name: &str) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-engine-client/tests/fixtures/livetv")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn engine(
    net: &Arc<swiftly_net::MockTransport>,
    clock: &Arc<Manual>,
    scope: &Scope,
) -> LiveSource<swiftly_net::MockTransport> {
    let client = swiftly_engine_client::EngineClient::new(
        Shared(net.clone()),
        "http://engine.test:8098",
        swiftly_engine_client::EngineConfig {
            device_id: "d".into(),
            device_name: "n".into(),
            client: "Swiftly Player".into(),
            client_version: "1".into(),
        },
    )
    .unwrap();
    client.set_token(Some("tok".into()));
    let common = LiveCommon::new(clock.clone(), None, scope.clone());
    let jelly = swiftly_jellyfin::JellyfinClient::new(
        Shared(net.clone()),
        "http://engine.test:8098",
        ClientConfig::new("d", "n", "1").kind(ServerKind::Swiftly),
    )
    .unwrap();
    LiveSource::engine(
        Arc::new(client),
        LiveSource::jellyfin(Arc::new(jelly), serde_json::json!({}), 0, common.clone()),
        common,
    )
}

fn engine_system(with_live_tv: bool) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../swiftly-proto/tests/fixtures/v1/system.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    if with_live_tv {
        v["features"].as_array_mut().unwrap().push("livetv".into());
    }
    v.to_string()
}

#[test]
fn engine_without_the_livetv_feature_answers_through_jellyfin() {
    let (clock, _, scope) = setup();
    let net = Arc::new(swiftly_net::MockTransport::new().route(
        "/swiftly/v1/system",
        200,
        &engine_system(false),
    ));
    let src = engine(&net, &clock, &scope);
    // Before the question and without the feature the family is the Jellyfin one.
    assert_eq!(src.family(), ServerFamily::Jellyfin);
    let _ = block_on(src.availability());
    assert_eq!(src.family(), ServerFamily::Jellyfin);
    assert_eq!(src.guide_scope(), GuideScope::PerChannel);
    assert!(
        net.requests()
            .iter()
            .all(|r| !r.url.path().contains("/swiftly/v1/livetv"))
    );
}

#[test]
fn engine_source_pages_locally_tunes_by_plan_and_closes_once() {
    let (clock, _, scope) = setup();
    let net = Arc::new(
        swiftly_net::MockTransport::new()
            .route("/swiftly/v1/system", 200, &engine_system(true))
            .route("/livetv/channels", 200, &engine_fixture("channels"))
            .route("/livetv/plan", 200, &engine_fixture("plan"))
            .route_method(
                swiftly_net::Method::Delete,
                "/livetv/streams/3137d55a68b38f2d7ef622cb4951a900",
                204,
                "",
            ),
    );
    let src = engine(&net, &clock, &scope);
    // The Engine lists `livetv`: asked on the first call, then it answers over v1.
    let page = block_on(src.channels(Page { start: 0, limit: 2 })).unwrap();
    assert_eq!(src.family(), ServerFamily::Engine);
    assert_eq!(src.guide_scope(), GuideScope::Global);

    // The first page reads the whole list once; the next page is served from it.
    assert_eq!((page.channels.len(), page.start), (2, 0));
    let rest = block_on(src.channels(Page { start: 2, limit: 2 })).unwrap();
    assert_eq!(rest.channels.len(), 1, "three channels in the recording");
    let lists = net
        .requests()
        .iter()
        .filter(|r| r.url.path().ends_with("/livetv/channels"))
        .count();
    assert_eq!(lists, 1);

    let tune = page.channels[0].tune.clone();
    let handle = block_on(src.open(
        &tune,
        3,
        &swiftly_livetv::SessionIds {
            session_id: "s".into(),
        },
    ))
    .unwrap();
    assert_eq!(handle.generation, 3);
    let close = handle.close.clone();
    block_on(src.close(&close, swiftly_livetv::CloseVia::Stopped));
    block_on(src.close(&close, swiftly_livetv::CloseVia::LiveStreams));
    let deletes = net
        .requests()
        .iter()
        .filter(|r| r.method == swiftly_net::Method::Delete)
        .count();
    assert_eq!(deletes, 1, "a second close of the same open sends nothing");
    // Another family's channel is not this server's.
    let jf = swiftly_livetv::TuneRef::Jellyfin {
        item_id: "x".into(),
    };
    assert_eq!(
        block_on(src.open(
            &jf,
            4,
            &swiftly_livetv::SessionIds {
                session_id: "s".into()
            }
        ))
        .unwrap_err(),
        swiftly_livetv::TuneFailure::NotFound
    );
}
