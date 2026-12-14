//! Smoke test of the music calls against the public Jellyfin demo. Never runs by default:
//! `cargo test -p swiftly-jellyfin --test music_live -- --ignored --nocapture`.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_jellyfin::{
    ArtistsQuery, ClientConfig, ItemsQuery, JellyfinClient, TRACK_FIELDS, can_play_direct,
    transcode_bitrate,
};
use swiftly_net::{ReqwestTransport, redact};

const DEMO: &str = "https://demo.jellyfin.org/stable";

fn block_on_tokio<F: std::future::Future>(f: F) -> F::Output {
    // reqwest needs a tokio runtime; futures-executor has none.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(f)
}

#[test]
#[ignore = "needs the internet: https://demo.jellyfin.org/stable (user demo, empty password)"]
fn demo_albums_tracks_stream_url_and_lyrics() {
    block_on_tokio(async {
        let transport = ReqwestTransport::new().expect("transport");
        let c = JellyfinClient::new(
            transport,
            DEMO,
            ClientConfig::new("swiftly-music-live-test", "Live Test", "0").program("Swiftly Music"),
        )
        .expect("client");
        let info = c.public_system_info().await.expect("server info");
        println!("server: {:?} {:?}", info.server_name, info.version);
        c.authenticate("demo", "").await.expect("sign in");

        let albums = c
            .items(&ItemsQuery {
                include_item_types: vec!["MusicAlbum".into()],
                recursive: true,
                limit: 5,
                ..ItemsQuery::default()
            })
            .await
            .expect("albums");
        println!(
            "music albums: {} of {}",
            albums.items.len(),
            albums.total_record_count
        );
        let Some(album) = albums.items.first() else {
            println!("the demo has no music: nothing more to check");
            return;
        };
        println!("album: {:?} by {:?}", album.name, album.album_artist);

        let tracks = c
            .items(&ItemsQuery {
                include_item_types: vec!["Audio".into()],
                parent_id: Some(album.id.clone()),
                recursive: true,
                sort_by: "ParentIndexNumber,IndexNumber,SortName".into(),
                extra_fields: TRACK_FIELDS.split(',').map(str::to_owned).collect(),
                ..ItemsQuery::default()
            })
            .await
            .expect("tracks");
        println!("tracks: {}", tracks.items.len());
        assert!(!tracks.items.is_empty());
        let track = &tracks.items[0];
        let format = track.audio_format();
        println!(
            "track: {:?} no {:?} album {:?} artists {:?} format {format:?}",
            track.name, track.index_number, track.album, track.artists
        );
        assert!(track.album.is_some(), "a track names its album");
        let direct = can_play_direct(format.as_ref());
        let url = if let Some(kbit) = transcode_bitrate(format.as_ref(), None) {
            c.audio_transcode_url(&track.id, kbit, None, None)
        } else {
            let container = format.as_ref().and_then(|f| f.container.as_deref());
            c.audio_stream_url(&track.id, container, None, None)
        }
        .expect("stream url");
        println!("direct: {direct}, stream url: {}", redact::url(&url));
        assert!(url.query().is_some_and(|q| q.contains("ApiKey=")));

        let lyrics = c.lyrics(&track.id).await.expect("lyrics call");
        println!("lyrics: {:?}", lyrics.as_ref().map(|l| l.lines.len()));

        let artists = c
            .album_artists(&ArtistsQuery {
                limit: 3,
                ..ArtistsQuery::default()
            })
            .await
            .expect("artists");
        println!(
            "album artists: {} of {}",
            artists.items.len(),
            artists.total_record_count
        );

        let info = c
            .audio_playback_info(&track.id, None)
            .await
            .expect("playback info");
        println!(
            "playback info: {} versions, session {:?}",
            info.media_sources.len(),
            info.play_session_id
        );
        c.sign_off().await;
    });
}
