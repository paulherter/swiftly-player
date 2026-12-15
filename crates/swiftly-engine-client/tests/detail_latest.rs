//! The v1 detail (`EngineClient::detail`) and the newest-additions call, from built answers:
//! genres, studios, versions with their tracks and marks, the series of an episode, and the query
//! of `GET /items/latest`. No network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_engine_client::{EngineClient, EngineConfig, map, v1};
use swiftly_net::MockTransport;

fn id(n: u32) -> String {
    format!("{n:032x}")
}

fn client(mock: MockTransport) -> EngineClient<MockTransport> {
    let c = EngineClient::new(
        mock,
        "http://engine.test:8098",
        EngineConfig {
            device_id: "dev-1".into(),
            device_name: "Test".into(),
            client: "Swiftly Player".into(),
            client_version: "1.0".into(),
        },
    )
    .unwrap();
    c.set_token(Some("tok".into()));
    c
}

fn title(n: u32, kind: &str, name: &str, parent: Option<u32>) -> Value {
    let mut v = json!({"id": id(n), "libraryId": id(1), "kind": kind, "title": name,
        "sortTitle": name.to_lowercase(), "addedAt": 0, "modifiedAt": 0, "rev": 1, "files": []});
    if let Some(p) = parent {
        v["parentId"] = json!(id(p));
    }
    v
}

fn movie_with_tracks() -> Value {
    let mut m = title(10, "movie", "Movie", None);
    m["genres"] = json!(["Drama", "Sci-Fi"]);
    m["studios"] = json!([{"id": id(77), "name": "Acme Pictures"}]);
    m["files"] = json!([
        {"id": id(11), "name": "Movie (2020).mkv", "size": 1000, "container": "matroska,webm",
         "durationMs": 100_000, "bitrate": 8_000_000, "streams": [
            {"index": 0, "kind": "video", "codec": "hevc", "displayTitle": "2160p HEVC", "width": 3840,
             "height": 2160, "frameRate": 23.976, "hdrType": "DOVIWithHDR10", "dvProfile": 8,
             "bitDepth": 10, "profile": "Main 10", "isDefault": true, "isForced": false,
             "isExternal": false, "isHearingImpaired": false, "isText": false},
            {"index": 1, "kind": "audio", "codec": "eac3", "language": "eng", "channels": 6,
             "channelLayout": "5.1", "displayTitle": "English - EAC3 - 5.1", "isDefault": true,
             "isForced": false, "isExternal": false, "isHearingImpaired": false, "isText": false},
            {"index": 2, "kind": "subtitle", "codec": "subrip", "language": "ger", "title": "Forced",
             "isDefault": false, "isForced": true, "isExternal": true, "isHearingImpaired": false,
             "isText": true}]},
        {"id": id(12), "name": "Movie (2020) 1080p.mkv", "size": 500, "versionLabel": "1080p"}]);
    m
}

fn people() -> Value {
    json!({"people": [{"id": id(20), "name": "Ada", "kind": "actor", "role": "Eve"}]})
}

#[test]
fn detail_fills_genres_studios_versions_and_tracks() {
    let c = client(
        MockTransport::new()
            .route(
                &format!("/items/{}/people", id(10)),
                200,
                &people().to_string(),
            )
            .route(
                &format!("/items/{}", id(10)),
                200,
                &movie_with_tracks().to_string(),
            ),
    );
    let item = block_on(c.detail(&id(10).parse().unwrap())).unwrap();
    assert_eq!(
        item.genres.as_deref(),
        Some(&["Drama".to_owned(), "Sci-Fi".to_owned()][..])
    );
    let studio = &item.studios.as_ref().unwrap()[0];
    assert_eq!(
        (studio.id.as_deref(), studio.name.as_deref()),
        (Some(id(77).as_str()), Some("Acme Pictures"))
    );
    assert_eq!(item.people.as_ref().unwrap().len(), 1);
    let sources = item.media_sources.as_ref().unwrap();
    assert_eq!(sources.len(), 2);
    // A file name without its extension, the label of a version that has one.
    assert_eq!(sources[0].name.as_deref(), Some("Movie (2020)"));
    assert_eq!(sources[1].name.as_deref(), Some("1080p"));
    assert_eq!(sources[0].run_time_ticks, Some(1_000_000_000));
    assert_eq!(sources[0].default_audio_stream_index, Some(1));
    let streams = sources[0].media_streams.as_ref().unwrap();
    assert_eq!(streams.len(), 3);
    let video = &streams[0];
    assert_eq!(video.type_.as_deref(), Some("Video"));
    assert_eq!(
        video.video_range_type(),
        Some(swiftly_model::ColorRange::DolbyVisionHdr10)
    );
    assert_eq!(video.dv_profile(), Some(8));
    assert_eq!(
        (video.width, video.height, video.bit_depth),
        (Some(3840), Some(2160), Some(10))
    );
    assert!((video.frame_rate().unwrap() - 23.976).abs() < 1e-9);
    let audio = &streams[1];
    assert_eq!(
        (audio.language.as_deref(), audio.channels, audio.index),
        (Some("eng"), Some(6), Some(1))
    );
    let sub = &streams[2];
    assert_eq!(
        (sub.is_forced, sub.is_external, sub.title.as_deref()),
        (Some(true), Some(true), Some("Forced"))
    );
    // A file without probed tracks has none.
    assert!(sources[1].media_streams.is_none());
}

#[test]
fn a_title_without_genres_or_studios_states_empty_lists() {
    let c = client(
        MockTransport::new()
            .route(
                &format!("/items/{}/people", id(10)),
                200,
                &json!({"people": []}).to_string(),
            )
            .route(
                &format!("/items/{}", id(10)),
                200,
                &title(10, "movie", "Bare", None).to_string(),
            ),
    );
    let item = block_on(c.detail(&id(10).parse().unwrap())).unwrap();
    assert_eq!(item.genres, Some(Vec::new()));
    assert_eq!(item.studios, Some(Vec::new()));
}

#[test]
fn an_episode_gets_its_series_through_its_season() {
    let mut series = title(30, "series", "The Show", None);
    series["images"] = json!({"primary": {"tag": "p1"}, "backdrop": {"tag": "b1"},
        "logo": {"tag": "l1"}, "thumb": {"tag": "t1"}});
    let c = client(
        MockTransport::new()
            .route(
                &format!("/items/{}/people", id(32)),
                200,
                &people().to_string(),
            )
            .route(
                &format!("/items/{}", id(32)),
                200,
                &title(32, "episode", "Pilot", Some(31)).to_string(),
            )
            .route(
                &format!("/items/{}", id(31)),
                200,
                &title(31, "season", "Season 1", Some(30)).to_string(),
            )
            .route(&format!("/items/{}", id(30)), 200, &series.to_string()),
    );
    let ep = block_on(c.detail(&id(32).parse().unwrap())).unwrap();
    assert_eq!(ep.series_id.as_deref(), Some(id(30).as_str()));
    assert_eq!(ep.series_name.as_deref(), Some("The Show"));
    assert_eq!(ep.season_id.as_deref(), Some(id(31).as_str()));
    assert_eq!(ep.series_primary_image_tag.as_deref(), Some("p1"));
    assert_eq!(
        ep.parent_backdrop_image_tags.as_deref(),
        Some(&["b1".to_owned()][..])
    );
    assert_eq!(ep.parent_backdrop_item_id.as_deref(), Some(id(30).as_str()));
    assert_eq!(ep.parent_logo_image_tag.as_deref(), Some("l1"));
    assert_eq!(ep.parent_thumb_image_tag.as_deref(), Some("t1"));
}

#[test]
fn an_unknown_kind_is_not_a_detail() {
    let c = client(
        MockTransport::new()
            .route(
                &format!("/items/{}/people", id(10)),
                200,
                &people().to_string(),
            )
            .route(
                &format!("/items/{}", id(10)),
                200,
                &title(10, "hologram", "X", None).to_string(),
            ),
    );
    assert!(block_on(c.detail(&id(10).parse().unwrap())).is_err());
}

#[test]
fn latest_sends_library_limit_and_grouping() {
    let page =
        json!({"items": [title(40, "movie", "New", None), title(41, "series", "Show", None)]});
    let c = client(MockTransport::new().route("/items/latest", 200, &page.to_string()));
    let lib: v1::Id = id(1).parse().unwrap();
    let got = block_on(c.latest(Some(&lib), Some(30), true)).unwrap();
    let r = c.transport().last_request().unwrap();
    assert_eq!(r.url.path(), "/swiftly/v1/items/latest");
    let q = r.url.query().unwrap();
    assert!(
        q.contains("groupItems=true")
            && q.contains("limit=30")
            && q.contains(&format!("libraryId={}", id(1))),
        "{q}"
    );
    let list = map::latest(&got);
    assert_eq!(
        list.iter()
            .map(|i| i.type_.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["Movie", "Series"]
    );
}
