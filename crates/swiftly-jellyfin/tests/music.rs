//! The music calls: exact address, query, method and body of each request against the mock transport, and the
//! decoding of Jellyfin-shaped answers (`tests/fixtures/music_*.json`). No network is touched.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use futures_executor::block_on;
use serde_json::{Value, json};
use swiftly_jellyfin::{
    ArtistsQuery, ClientConfig, DIRECT_CODECS, DIRECT_CONTAINERS, FavoriteHold, ItemsQuery,
    JellyfinClient, PlayMethod, ReportPlan, ServerDecision, ServerKind, Session, TrackIndices,
    audio_device_profile, can_play_direct, transcode_bitrate, transcode_bitrate_with_server,
};
use swiftly_model::{AudioFormat, PlaybackInfoResponse, switches};
use swiftly_net::{ErrorKind, HttpRequest, Method, MockTransport};

const BASE: &str = "https://tv.example.de";

fn client_with(transport: MockTransport, kind: ServerKind) -> JellyfinClient<MockTransport> {
    let c = JellyfinClient::new(
        transport,
        BASE,
        ClientConfig::new("dev", "Test", "1.0")
            .program("Swiftly Music")
            .kind(kind),
    )
    .expect("client");
    c.set_session(Some(Session {
        access_token: "T".into(),
        user_id: "u1".into(),
        user_name: "t".into(),
        server_url: BASE.into(),
        kind,
    }));
    c
}

fn client(transport: MockTransport) -> JellyfinClient<MockTransport> {
    client_with(transport, ServerKind::Jellyfin)
}

fn last(c: &JellyfinClient<MockTransport>) -> HttpRequest {
    c.transport().last_request().expect("request")
}

fn body(r: &HttpRequest) -> Value {
    serde_json::from_slice(r.body.as_ref().expect("body")).expect("json body")
}

fn ids(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("id{i}")).collect()
}

// ---- items: artist ids, filters, extra fields ----------------------------------------------

#[test]
fn items_query_carries_artist_ids_album_artist_ids_filters_and_extra_fields() {
    // The switch is process-wide and on by default; this binary's other tests do not read it.
    switches::set_hide_empty_series(false);
    let c =
        client(MockTransport::new().route_fixture("/Items", "tests/fixtures/music_tracks.json"));
    let q = ItemsQuery {
        include_item_types: vec!["Audio".into()],
        recursive: true,
        artist_ids: vec!["ar1".into(), "ar2".into()],
        album_artist_ids: vec!["ar3".into()],
        filters: vec!["IsFavorite".into(), "IsPlayed".into()],
        extra_fields: vec![
            "MediaSources".into(),
            "ParentId".into(),
            "DateCreated".into(),
        ],
        ..ItemsQuery::default()
    };
    let page = block_on(c.items(&q)).expect("items");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Items?userId=u1&Limit=100&StartIndex=0&SortBy=SortName&SortOrder=Ascending&Fields=Overview,PrimaryImageAspectRatio,ProviderIds,SortName,DateCreated,ChildCount,MediaSources,ParentId&Recursive=true&IncludeItemTypes=Audio&Filters=IsFavorite,IsPlayed&ArtistIds=ar1,ar2&AlbumArtistIds=ar3"
    );
    assert_eq!(page.total_record_count, 2);
}

#[test]
fn items_without_the_music_options_ask_exactly_as_before() {
    switches::set_hide_empty_series(false);
    let c = client(MockTransport::new());
    block_on(c.items(&ItemsQuery::default())).expect("items");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Items?userId=u1&Limit=100&StartIndex=0&SortBy=SortName&SortOrder=Ascending&Fields=Overview,PrimaryImageAspectRatio,ProviderIds,SortName,DateCreated,ChildCount&Recursive=false"
    );
}

#[test]
fn track_answer_decodes_the_music_fields_and_an_odd_field_costs_only_itself() {
    let c =
        client(MockTransport::new().route_fixture("/Items", "tests/fixtures/music_tracks.json"));
    let page = block_on(c.items(&ItemsQuery::default())).expect("items");
    assert_eq!(page.items.len(), 2);
    let t = &page.items[0];
    assert_eq!(t.album.as_deref(), Some("First Record"));
    assert_eq!(t.album_id.as_deref(), Some("a1"));
    assert_eq!(t.album_primary_image_tag.as_deref(), Some("tag-a1"));
    assert_eq!(t.album_artist.as_deref(), Some("The Band"));
    assert_eq!(t.artists.as_ref().map(Vec::len), Some(2));
    assert_eq!(
        t.artist_items.as_ref().and_then(|a| a[1].name.as_deref()),
        Some("Guest")
    );
    assert_eq!(
        (t.index_number, t.parent_index_number, t.production_year),
        (Some(1), Some(1), Some(2019))
    );
    assert_eq!(t.normalization_gain, Some(-7.25));
    assert_eq!(t.has_lyrics, Some(true));
    let f = t.audio_format().expect("format");
    assert_eq!(
        (
            f.codec.as_deref(),
            f.bit_depth,
            f.sample_rate,
            f.bit_rate,
            f.channels
        ),
        (
            Some("flac"),
            Some(24),
            Some(96_000),
            Some(1_411_200),
            Some(2)
        )
    );
    assert!(f.is_lossless());
    // Track two has a wrong Album, AlbumArtists, NormalizationGain, one wrong artist and BitRate: it is still there.
    let t2 = &page.items[1];
    assert_eq!(
        (
            t2.album.as_deref(),
            t2.album_artists.as_ref(),
            t2.normalization_gain
        ),
        (None, None, None)
    );
    assert_eq!(t2.artists.as_deref(), Some(&["The Band".to_owned()][..]));
    let f2 = t2.audio_format().expect("format");
    assert_eq!(
        (f2.codec.as_deref(), f2.bit_rate, f2.sample_rate),
        (Some("mp3"), Some(320_000), Some(44_100))
    );
}

// ---- artists, instant mix, playlist tracks --------------------------------------------------

#[test]
fn artists_and_album_artists_ask_with_paging_favourites_library_and_search() {
    let c = client(
        MockTransport::new()
            .route_fixture("/Artists/AlbumArtists", "tests/fixtures/music_artists.json"),
    );
    let q = ArtistsQuery {
        parent_id: Some("lib".into()),
        favorites_only: true,
        search_term: Some("be bop".into()),
        start_index: 100,
        limit: 50,
        ..ArtistsQuery::default()
    };
    let page = block_on(c.album_artists(&q)).expect("artists");
    let r = last(&c);
    assert_eq!(r.method, Method::Get);
    assert_eq!(
        r.url.as_str(),
        "https://tv.example.de/Artists/AlbumArtists?userId=u1&Fields=SortName,ChildCount&EnableUserData=true&EnableImageTypes=Primary,Backdrop&ImageTypeLimit=1&SortBy=SortName&SortOrder=Ascending&StartIndex=100&Limit=50&isFavorite=true&parentId=lib&searchTerm=be%20bop"
    );
    assert_eq!(page.total_record_count, 42);
    assert_eq!(page.items[0].type_.as_deref(), Some("MusicArtist"));
    assert_eq!(page.items.len(), 2);

    block_on(c.artists(&ArtistsQuery::default())).expect("artists");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Artists?userId=u1&Fields=SortName,ChildCount&EnableUserData=true&EnableImageTypes=Primary,Backdrop&ImageTypeLimit=1&SortBy=SortName&SortOrder=Ascending&StartIndex=0&Limit=100"
    );
}

#[test]
fn instant_mix_and_playlist_tracks() {
    let c = client(
        MockTransport::new()
            .route_fixture("/Items/t1/InstantMix", "tests/fixtures/music_tracks.json")
            .route_fixture("/Playlists/pl/Items", "tests/fixtures/music_tracks.json"),
    );
    let mix = block_on(c.instant_mix("t1", 40)).expect("mix");
    assert_eq!(mix.len(), 2);
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Items/t1/InstantMix?userId=u1&Limit=40&Fields=MediaSources,DateCreated,Genres,ParentId&EnableUserData=true&EnableImageTypes=Primary&ImageTypeLimit=1"
    );
    block_on(c.playlist_tracks("pl")).expect("tracks");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Playlists/pl/Items?userId=u1&Limit=2000&Fields=MediaSources,DateCreated,Genres,ParentId&EnableUserData=true&EnableImageTypes=Primary&ImageTypeLimit=1"
    );
}

// ---- lyrics ---------------------------------------------------------------------------------

#[test]
fn lyrics_decode_and_skip_what_cannot_be_read() {
    let c = client(
        MockTransport::new().route_fixture("/Audio/t1/Lyrics", "tests/fixtures/music_lyrics.json"),
    );
    let l = block_on(c.lyrics("t1")).expect("lyrics").expect("some");
    assert_eq!(
        last(&c).url.as_str(),
        "https://tv.example.de/Audio/t1/Lyrics"
    );
    assert_eq!(l.metadata.title.as_deref(), Some("Opening"));
    assert_eq!(
        (l.metadata.length_ticks, l.metadata.offset_ticks),
        (Some(245_000_000), Some(-5_000_000))
    );
    assert!(l.is_synced());
    // "junk" is skipped; the empty line and the line with wrong types stay as lines without words or time.
    assert_eq!(l.lines.len(), 4);
    assert_eq!(l.lines[0].text, "First line");
    assert_eq!(l.lines[0].start_seconds(), Some(12.0));
    assert_eq!(l.lines[1].start_ticks, Some(250_000_000));
    assert_eq!(
        (l.lines[3].text.as_str(), l.lines[3].start_ticks),
        ("", None)
    );
}

#[test]
fn no_lyrics_is_none_not_an_error() {
    let c =
        client(MockTransport::new().route("/Audio/gone/Lyrics", 404, r#"{"title":"Not Found"}"#));
    assert_eq!(block_on(c.lyrics("gone")).expect("404 is no lyrics"), None);
    let c = client(MockTransport::new().route(
        "/Lyrics",
        200,
        r#"{"Metadata":{},"Lyrics":[{"Text":" "}]}"#,
    ));
    assert_eq!(block_on(c.lyrics("x")).expect("ok"), None, "no word at all");
    let c = client(MockTransport::new().route("/Lyrics", 500, "boom"));
    assert!(matches!(
        block_on(c.lyrics("x")),
        Err(ErrorKind::Http { status: 500, .. })
    ));
}

// ---- playlists ------------------------------------------------------------------------------

#[test]
fn playlist_create_posts_name_ids_user_and_media_type() {
    let c = client(MockTransport::new().route_method(
        Method::Post,
        "/Playlists",
        200,
        r#"{"Id":"newpl"}"#,
    ));
    let id = block_on(c.playlist_create("Road trip", &ids(2))).expect("create");
    assert_eq!(id, "newpl");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (Method::Post, "https://tv.example.de/Playlists")
    );
    assert_eq!(
        body(&r),
        json!({"Name": "Road trip", "Ids": ["id0", "id1"], "UserId": "u1", "MediaType": "Audio"})
    );
    assert_eq!(r.header("Content-Type"), Some("application/json"));
    let c = client(MockTransport::new().route("/Playlists", 200, "{}"));
    assert!(matches!(
        block_on(c.playlist_create("x", &[])),
        Err(ErrorKind::Decoding(_))
    ));
}

#[test]
fn playlist_add_and_remove_go_in_chunks_of_fifty() {
    let c = client(MockTransport::new().route("/Playlists/pl/Items", 204, ""));
    block_on(c.playlist_add("pl", &ids(120))).expect("add");
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 3);
    assert!(seen.iter().all(|r| r.method == Method::Post));
    let count = |r: &HttpRequest| {
        let q = r
            .url
            .query_pairs()
            .find(|(k, _)| k == "ids")
            .expect("ids")
            .1
            .into_owned();
        q.split(',').count()
    };
    assert_eq!(seen.iter().map(count).collect::<Vec<_>>(), [50, 50, 20]);
    assert!(seen[0].url.as_str().ends_with("&userId=u1"));
    assert!(
        seen[0]
            .url
            .as_str()
            .starts_with("https://tv.example.de/Playlists/pl/Items?ids=id0,id1,")
    );

    c.transport().clear_requests();
    block_on(c.playlist_remove("pl", &["e1".into(), "e2".into()])).expect("remove");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (
            Method::Delete,
            "https://tv.example.de/Playlists/pl/Items?entryIds=e1,e2"
        )
    );
    c.transport().clear_requests();
    block_on(c.playlist_add("pl", &[])).expect("nothing to add");
    block_on(c.playlist_remove("pl", &[])).expect("nothing to remove");
    assert!(c.transport().requests().is_empty());
}

#[test]
fn playlist_move_rename_and_delete() {
    let c = client(MockTransport::new().route("", 204, ""));
    block_on(c.playlist_move("pl", "entry-7", 3)).expect("move");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (
            Method::Post,
            "https://tv.example.de/Playlists/pl/Items/entry-7/Move/3"
        )
    );
    block_on(c.playlist_rename("pl", "New name")).expect("rename");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (Method::Post, "https://tv.example.de/Playlists/pl")
    );
    assert_eq!(body(&r), json!({"Name": "New name"}));
    block_on(c.playlist_delete("pl")).expect("delete");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (Method::Delete, "https://tv.example.de/Items/pl")
    );
}

#[test]
fn a_playlist_failure_is_an_http_error() {
    let c = client(MockTransport::new().route("/Move/0", 400, "bad index"));
    assert!(matches!(
        block_on(c.playlist_move("pl", "e", 0)),
        Err(ErrorKind::Http { status: 400, .. })
    ));
}

// ---- favourites -----------------------------------------------------------------------------

#[test]
fn favourite_uses_the_new_path_and_both_methods() {
    let c = client(MockTransport::new().route("/UserFavoriteItems/t1", 200, "{}"));
    block_on(c.favorite_set("t1", true)).expect("on");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (
            Method::Post,
            "https://tv.example.de/UserFavoriteItems/t1?userId=u1"
        )
    );
    block_on(c.favorite_set("t1", false)).expect("off");
    assert_eq!(last(&c).method, Method::Delete);
    assert_eq!(c.transport().requests().len(), 2);
}

#[test]
fn favourite_falls_back_to_the_old_path_on_404_and_remembers_it() {
    let c = client(
        MockTransport::new()
            .route("/UserFavoriteItems/t1", 404, "")
            .route("/Users/u1/FavoriteItems/t1", 200, "{}"),
    );
    block_on(c.favorite_set("t1", true)).expect("on via fallback");
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[1].url.as_str(),
        "https://tv.example.de/Users/u1/FavoriteItems/t1"
    );
    assert_eq!(seen[1].method, Method::Post);
    // The next call goes straight to the old path.
    c.transport().clear_requests();
    block_on(c.favorite_set("t2", false)).expect("off");
    let seen = c.transport().requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].method, seen[0].url.as_str()),
        (
            Method::Delete,
            "https://tv.example.de/Users/u1/FavoriteItems/t2"
        )
    );
}

#[test]
fn favourite_405_falls_back_too_and_other_errors_do_not() {
    let c = client(MockTransport::new().route("/UserFavoriteItems/t1", 405, ""));
    block_on(c.favorite_set("t1", true)).expect("405 falls back");
    assert_eq!(c.transport().requests().len(), 2);
    let c = client(MockTransport::new().route("/UserFavoriteItems/t1", 500, "boom"));
    assert!(matches!(
        block_on(c.favorite_set("t1", true)),
        Err(ErrorKind::Http { status: 500, .. })
    ));
    assert_eq!(c.transport().requests().len(), 1);
}

#[test]
fn a_favourite_switched_while_playing_is_set_again_after_the_report() {
    let c = client(MockTransport::new());
    let hold = FavoriteHold::new();
    // Not switched: nothing is sent.
    block_on(c.favorite_after_report(&hold, "t1", false)).expect("noop");
    assert!(c.transport().requests().is_empty());
    hold.remember("t1", true);
    block_on(c.favorite_after_report(&hold, "t1", false)).expect("again");
    assert_eq!(c.transport().requests().len(), 1);
    assert_eq!(hold.wanted("t1"), Some(true), "kept until the track ends");
    block_on(c.favorite_after_report(&hold, "t1", true)).expect("again at the end");
    assert_eq!(c.transport().requests().len(), 2);
    assert_eq!(hold.wanted("t1"), None);
}

// ---- audio playback info and the decision --------------------------------------------------

#[test]
fn audio_playback_info_posts_the_audio_profile_without_opening_a_live_stream() {
    let c = client(MockTransport::new().route_fixture(
        "/Items/t1/PlaybackInfo",
        "tests/fixtures/music_playbackinfo.json",
    ));
    let info = block_on(c.audio_playback_info("t1", Some(192))).expect("info");
    let r = last(&c);
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url.as_str(),
        "https://tv.example.de/Items/t1/PlaybackInfo?userId=u1&AutoOpenLiveStream=false"
    );
    let b = body(&r);
    let profile = &b["DeviceProfile"];
    assert_eq!(profile["MaxStreamingBitrate"], 192_000);
    assert_eq!(profile["MusicStreamingTranscodingBitrate"], 192_000);
    assert_eq!(profile["TranscodingProfiles"][0]["Container"], "mp3");
    assert_eq!(profile["TranscodingProfiles"][0]["Protocol"], "http");
    assert_eq!(info.play_session_id.as_deref(), Some("ps-1"));
    let d = ServerDecision::from_playback_info(&info).expect("decision");
    assert!(!d.direct);
    assert_eq!(
        d.max_kbit,
        Some(192),
        "the lower of audioBitRate and maxStreamingBitrate"
    );
    assert_eq!(
        ServerDecision::from_playback_info(&PlaybackInfoResponse::default()),
        None
    );
}

#[test]
fn device_profile_lists_the_direct_formats_and_leaves_out_wma_ape_dsd_ac3() {
    let p = audio_device_profile(None);
    assert_eq!(p["MaxStreamingBitrate"], 100_000_000);
    assert_eq!(p["MusicStreamingTranscodingBitrate"], 320_000);
    let direct = &p["DirectPlayProfiles"][0];
    let containers: Vec<&str> = direct["Container"].as_str().unwrap().split(',').collect();
    let codecs: Vec<&str> = direct["AudioCodec"].as_str().unwrap().split(',').collect();
    for c in DIRECT_CONTAINERS {
        assert!(containers.contains(c), "container {c}");
    }
    for c in DIRECT_CODECS {
        assert!(codecs.contains(c), "codec {c}");
    }
    assert!(codecs.contains(&"pcm_s24le"));
    for yes in ["ogg", "oga", "opus", "webm", "mka"] {
        assert!(containers.contains(&yes), "container {yes}");
    }
    for yes in ["opus", "vorbis"] {
        assert!(codecs.contains(&yes), "codec {yes}");
    }
    for no in ["wma", "asf", "ape", "dsf", "wv", "caf"] {
        assert!(!containers.contains(&no), "container {no}");
    }
    for no in [
        "wmav2", "wmapro", "ape", "dsd", "wavpack", "ac3", "eac3", "mp2",
    ] {
        assert!(!codecs.contains(&no), "codec {no}");
    }
    assert_eq!(p["DirectPlayProfiles"].as_array().map(Vec::len), Some(1));
}

fn fmt(container: &str, codec: &str, kbit: Option<i64>) -> AudioFormat {
    AudioFormat {
        container: (!container.is_empty()).then(|| container.to_owned()),
        codec: (!codec.is_empty()).then(|| codec.to_owned()),
        bit_rate: kbit.map(|k| k * 1000),
        ..AudioFormat::default()
    }
}

#[test]
fn which_files_play_directly_and_which_are_converted() {
    assert!(can_play_direct(None), "no information: try it");
    for (container, codec) in [
        ("flac", "flac"),
        ("mp3", "mp3"),
        ("m4a", "aac"),
        ("m4a", "alac"),
        ("wav", "pcm_s24le"),
        ("aiff", "pcm_s16be"),
        ("flac", ""),
        ("ogg", "opus"),
        ("ogg", "vorbis"),
        ("opus", "opus"),
        ("webm", "opus"),
        ("", "vorbis"),
    ] {
        assert!(
            can_play_direct(Some(&fmt(container, codec, None))),
            "{container} {codec}"
        );
    }
    for (container, codec) in [
        ("asf", "wmav2"),
        ("wma", ""),
        ("ape", "ape"),
        ("dsf", "dsd_lsbf"),
        ("mp3", "opus"),
        ("m4a", "opus"),
        ("", "eac3"),
        ("", "ac3"),
        ("", "mp2"),
        ("caf", "alac"),
    ] {
        assert!(
            !can_play_direct(Some(&fmt(container, codec, None))),
            "{container} {codec}"
        );
    }
}

#[test]
fn conversion_rate_follows_the_old_rule() {
    let opus = fmt("asf", "wmav2", Some(128));
    let flac = fmt("flac", "flac", None);
    let mp3_320 = fmt("mp3", "mp3", Some(320));
    let mp3_unknown = fmt("mp3", "mp3", None);
    // Not playable: always converted, at 320 or the limit.
    assert_eq!(transcode_bitrate(Some(&opus), None), Some(320));
    assert_eq!(transcode_bitrate(Some(&opus), Some(128)), Some(128));
    assert_eq!(transcode_bitrate(Some(&opus), Some(900)), Some(320));
    // Playable and no limit: as it is.
    assert_eq!(transcode_bitrate(Some(&flac), None), None);
    assert_eq!(transcode_bitrate(None, None), None);
    // A limit converts lossless files, lossy ones above it or of unknown rate; not those under it.
    assert_eq!(transcode_bitrate(Some(&flac), Some(256)), Some(256));
    assert_eq!(transcode_bitrate(Some(&mp3_320), Some(192)), Some(192));
    assert_eq!(transcode_bitrate(Some(&mp3_320), Some(320)), None);
    assert_eq!(transcode_bitrate(Some(&mp3_unknown), Some(192)), Some(192));
    assert_eq!(
        transcode_bitrate(Some(&mp3_320), Some(0)),
        None,
        "0 is no limit"
    );
}

#[test]
fn the_server_can_force_a_conversion_and_a_lower_limit() {
    let flac = fmt("flac", "flac", None);
    let locked = ServerDecision {
        direct: false,
        max_kbit: None,
    };
    let capped = ServerDecision {
        direct: true,
        max_kbit: Some(128),
    };
    assert_eq!(transcode_bitrate_with_server(Some(&flac), None, None), None);
    assert_eq!(
        transcode_bitrate_with_server(Some(&flac), None, Some(&locked)),
        Some(320)
    );
    assert_eq!(
        transcode_bitrate_with_server(Some(&flac), Some(256), Some(&locked)),
        Some(256)
    );
    assert_eq!(
        transcode_bitrate_with_server(Some(&flac), Some(256), Some(&capped)),
        Some(128)
    );
    assert_eq!(
        transcode_bitrate_with_server(Some(&flac), None, Some(&capped)),
        Some(128)
    );
}

// ---- stream addresses -----------------------------------------------------------------------

#[test]
fn direct_stream_address_has_extension_static_true_and_the_token_in_the_query() {
    let c = client(MockTransport::new());
    let u = c
        .audio_stream_url("t1", Some("FLAC"), None, None)
        .expect("url");
    assert_eq!(
        u.as_str(),
        "https://tv.example.de/Audio/t1/stream.flac?static=true&mediaSourceId=t1&deviceId=dev&ApiKey=T"
    );
    let u = c
        .audio_stream_url("t1", Some("m4a"), Some("src"), Some("ps"))
        .expect("url");
    assert_eq!(
        u.as_str(),
        "https://tv.example.de/Audio/t1/stream.m4a?static=true&mediaSourceId=src&deviceId=dev&playSessionId=ps&ApiKey=T"
    );
    // A container the engine does not open gets no extension (the server then decides by the file).
    let u = c
        .audio_stream_url("t1", Some("wma"), None, None)
        .expect("url");
    assert!(
        u.as_str()
            .starts_with("https://tv.example.de/Audio/t1/stream?static=true"),
        "{u}"
    );
    let u = c.audio_stream_url("t1", None, None, None).expect("url");
    assert!(u.path().ends_with("/stream"));
    assert_eq!(
        c.transport().requests().len(),
        0,
        "building an address sends nothing"
    );
}

#[test]
fn transcoded_stream_address_is_mp3_with_the_rate_in_bits() {
    let c = client(MockTransport::new());
    let u = c.audio_transcode_url("t1", 320, None, None).expect("url");
    assert_eq!(
        u.as_str(),
        "https://tv.example.de/Audio/t1/stream.mp3?static=false&audioCodec=mp3&audioBitRate=320000&maxAudioChannels=2&estimateContentLength=true&mediaSourceId=t1&deviceId=dev&ApiKey=T"
    );
    let u = c
        .audio_transcode_url("t1", 128, Some("s"), Some("ps"))
        .expect("url");
    let pairs: Vec<(String, String)> = u
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert!(pairs.contains(&("audioBitRate".into(), "128000".into())));
    assert!(pairs.contains(&("playSessionId".into(), "ps".into())));
    assert!(pairs.contains(&("mediaSourceId".into(), "s".into())));
}

#[test]
fn stream_addresses_use_the_server_kinds_token_name_and_need_a_session() {
    let emby = client_with(MockTransport::new(), ServerKind::Emby);
    let u = emby
        .audio_stream_url("t1", Some("mp3"), None, None)
        .expect("url");
    assert!(u.as_str().ends_with("&api_key=T"), "{u}");
    let none = JellyfinClient::new(MockTransport::new(), BASE, ClientConfig::new("d", "n", "1"))
        .expect("client");
    assert_eq!(
        none.audio_stream_url("t1", None, None, None),
        Err(ErrorKind::NotAuthenticated)
    );
    assert_eq!(
        none.audio_transcode_url("t1", 320, None, None),
        Err(ErrorKind::NotAuthenticated)
    );
    // The address never prints its token.
    let c = client(MockTransport::new());
    let shown =
        swiftly_net::redact::url(&c.audio_stream_url("t1", Some("flac"), None, None).unwrap());
    assert!(!shown.contains("ApiKey=T"), "{shown}");
}

// ---- reporting works for songs ---------------------------------------------------------------

#[test]
fn reports_of_a_song_carry_what_the_server_needs() {
    let c = client(MockTransport::new());
    let plan = ReportPlan {
        play_session_id: Some("ps-1".into()),
        media_source_id: Some("t1".into()),
        method: PlayMethod::DirectPlay,
    };
    block_on(c.report_start("t1", &plan, 0, TrackIndices::default())).expect("start");
    let r = last(&c);
    assert_eq!(
        (r.method, r.url.as_str()),
        (Method::Post, "https://tv.example.de/Sessions/Playing")
    );
    assert_eq!(
        body(&r),
        json!({"ItemId": "t1", "PlaySessionId": "ps-1", "PositionTicks": 0, "IsPaused": false,
               "MediaSourceId": "t1", "PlayMethod": "DirectPlay", "CanSeek": true})
    );
    let converted = ReportPlan {
        method: PlayMethod::Transcode,
        ..plan.clone()
    };
    block_on(c.report_progress(
        "t1",
        &converted,
        1_200_000_000,
        true,
        TrackIndices::default(),
    ))
    .expect("progress");
    let r = last(&c);
    assert_eq!(
        r.url.as_str(),
        "https://tv.example.de/Sessions/Playing/Progress"
    );
    let b = body(&r);
    assert_eq!(
        (
            b["PositionTicks"].clone(),
            b["IsPaused"].clone(),
            b["PlayMethod"].clone()
        ),
        (json!(1_200_000_000), json!(true), json!("Transcode"))
    );
    assert!(b.get("AudioStreamIndex").is_none() && b.get("SubtitleStreamIndex").is_none());
    block_on(c.report_stopped("t1", &plan, 2_450_000_000)).expect("stopped");
    let r = last(&c);
    assert_eq!(
        r.url.as_str(),
        "https://tv.example.de/Sessions/Playing/Stopped"
    );
    assert_eq!(body(&r)["PositionTicks"], json!(2_450_000_000_i64));
}
