//! The Jellyfin calls a music client needs, beside the video ones: artists, instant mix, lyrics, playlists, favourites,
//! the audio `PlaybackInfo` with its device profile and the two kinds of stream address. Ported from the old music app
//! (`JellyfinQuelle.swift`, `Jellyfinfavoriten.swift`, `Aushandeln.swift`, `Abspielregel.swift`).
//!
//! Track and album lists themselves are [`JellyfinClient::items`] with `IncludeItemTypes` `Audio` or `MusicAlbum`,
//! [`ItemsQuery::artist_ids`](crate::ItemsQuery::artist_ids) and friends; a genre mix is the same call with `genres`
//! and `sort_by` `Random`. The music fields of an [`Item`] are in `swiftly-model`.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;
use serde_json::{Value, json};
use swiftly_model::{AudioFormat, Item, ItemsResponse, PlaybackInfoResponse};
use swiftly_net::{ErrorKind, HttpTransport, Method, Url};

use crate::client::{JellyfinClient, Query};
use crate::query::build_url;

/// `Fields` of a track list: the file versions (container, codec, bit depth, sample rate), the date added, the genres
/// and the parent. Pass them split by comma as [`crate::ItemsQuery::extra_fields`].
pub const TRACK_FIELDS: &str = "MediaSources,DateCreated,Genres,ParentId";
/// `Fields` of an album list.
pub const ALBUM_FIELDS: &str = "DateCreated,Genres,ChildCount,SortName";
/// `Fields` of an artist list.
pub const ARTIST_FIELDS: &str = "SortName,ChildCount";
/// `Filters` value: only favourites.
pub const FILTER_IS_FAVORITE: &str = "IsFavorite";
/// `Filters` value: only what was played.
pub const FILTER_IS_PLAYED: &str = "IsPlayed";
/// `Filters` value: only what was not played yet.
pub const FILTER_IS_UNPLAYED: &str = "IsUnplayed";
/// How many ids one playlist request carries: they stand in the address.
pub const PLAYLIST_CHUNK: usize = 50;

/// Containers the engine opens as they are (`swiftly-audio`: Symphonia and libopus); WMA, APE and DSD are not here.
pub const DIRECT_CONTAINERS: &[&str] = &[
    "mp3", "mpeg", "mpga", "m4a", "m4b", "mp4", "aac", "adts", "flac", "wav", "wave", "aif",
    "aiff", "aifc", "alac", "ogg", "oga", "opus", "webm", "mka",
];
/// Codecs the engine decodes; `pcm*` of any width is accepted on top. WMA, APE, DSD, MP2 and AC-3 are not here: they
/// are converted. (Vorbis and Opus only in their own containers, see [`can_play_direct`].)
pub const DIRECT_CODECS: &[&str] = &[
    "mp3", "mpeg", "aac", "he-aac", "heaac", "aac_latm", "alac", "flac", "vorbis", "opus",
];
/// The PCM names the device profile lists besides [`DIRECT_CODECS`].
const PCM_PROFILE_CODECS: &[&str] = &["pcm_s16le", "pcm_s24le", "pcm_f32le"];
/// What a conversion produces: MP3, one address, no HLS (`Abspielregel.umwandlung`).
pub const TRANSCODE_CODEC: &str = "mp3";
/// The rate of a conversion without a limit, in kbit/s.
pub const TRANSCODE_KBIT: i64 = 320;

/// Whether the device plays the file as it is (`Abspielregel.kannDirekt`). Without an audio format the answer is yes: the
/// player tries the file, and only an error would say otherwise; a conversion on suspicion is the worse mistake.
pub fn can_play_direct(format: Option<&AudioFormat>) -> bool {
    let Some(f) = format else { return true };
    if let Some(c) = f.container.as_deref().map(str::to_ascii_lowercase)
        && !c.is_empty()
        && !DIRECT_CONTAINERS.contains(&c.as_str())
    {
        return false;
    }
    if let Some(c) = f.codec.as_deref().map(str::to_ascii_lowercase)
        && !c.is_empty()
        && !(DIRECT_CODECS.contains(&c.as_str()) || c.starts_with("pcm"))
    {
        return false;
    }
    // Vorbis and Opus are opened in Ogg, Opus files, WebM and Matroska, not in MP4.
    if matches!(
        f.codec.as_deref().map(str::to_ascii_lowercase).as_deref(),
        Some("vorbis" | "opus")
    ) && !["ogg", "oga", "opus", "webm", "mka", ""].contains(
        &f.container
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
    ) {
        return false;
    }
    true
}

/// The rate to convert to in kbit/s, `None` for "play as it is" (`Abspielregel.umwandlung(fuer:hoechstens:)`). A file the
/// device cannot play is converted at [`TRANSCODE_KBIT`] or the limit if that is lower. With a limit, lossless files are
/// converted too, and lossy ones whose rate is above the limit or unknown; a file at or under the limit stays as it is.
pub fn transcode_bitrate(format: Option<&AudioFormat>, limit_kbit: Option<i64>) -> Option<i64> {
    let limit = limit_kbit.filter(|l| *l > 0);
    if !can_play_direct(format) {
        return Some(limit.map_or(TRANSCODE_KBIT, |l| l.min(TRANSCODE_KBIT)));
    }
    let limit = limit?;
    if let Some(f) = format
        && !f.is_lossless()
        && f.kilobits().is_some_and(|rate| rate <= limit)
    {
        return None;
    }
    Some(limit.min(TRANSCODE_KBIT))
}

/// What the server said to the device profile (`Serverentscheid`): whether it lets the file play as it is, and the
/// highest rate it allows for a conversion (an administrator's cap on remote connections).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerDecision {
    /// `SupportsDirectPlay` or `SupportsDirectStream` of the first version.
    pub direct: bool,
    /// Lowest of `audioBitRate` and `maxStreamingBitrate` in the `TranscodingUrl`, in kbit/s.
    pub max_kbit: Option<i64>,
}

impl ServerDecision {
    /// Reads the first version of a `PlaybackInfo` answer; `None` when it names none.
    pub fn from_playback_info(info: &PlaybackInfoResponse) -> Option<Self> {
        let source = info.media_sources.first()?;
        let direct = source.supports_direct_play.unwrap_or(true)
            || source.supports_direct_stream.unwrap_or(false);
        let mut max_kbit: Option<i64> = None;
        if let Some(text) = &source.transcoding_url {
            let base = Url::parse("https://x.invalid/").ok()?;
            if let Ok(url) = base.join(text) {
                for (name, value) in url.query_pairs() {
                    let name = name.to_ascii_lowercase();
                    if matches!(name.as_str(), "audiobitrate" | "maxstreamingbitrate")
                        && let Ok(bits) = value.parse::<i64>()
                        && bits > 0
                    {
                        let kbit = bits / 1000;
                        max_kbit = Some(max_kbit.map_or(kbit, |m| m.min(kbit)));
                    }
                }
            }
        }
        Some(Self { direct, max_kbit })
    }
}

/// [`transcode_bitrate`] with the server's word: the stricter limit counts, and a server that does not let the file play
/// as it is makes it a conversion even where the device could play it (`Serverentscheid.umwandlung`).
pub fn transcode_bitrate_with_server(
    format: Option<&AudioFormat>,
    limit_kbit: Option<i64>,
    server: Option<&ServerDecision>,
) -> Option<i64> {
    let limit = [limit_kbit, server.and_then(|s| s.max_kbit)]
        .into_iter()
        .flatten()
        .min();
    if let Some(kbit) = transcode_bitrate(format, limit) {
        return Some(kbit);
    }
    match server {
        Some(s) if !s.direct => Some(limit.map_or(TRANSCODE_KBIT, |l| l.min(TRANSCODE_KBIT))),
        _ => None,
    }
}

/// The device profile of `PlaybackInfo` for audio (`Geraeteprofil.rumpf`): the containers and codecs of
/// [`DIRECT_CONTAINERS`] and [`DIRECT_CODECS`] play directly, everything else is converted to MP3 over plain HTTP.
/// `max_kbit` is the user's limit; without one the bitrates are 100 Mbit/s.
pub fn audio_device_profile(max_kbit: Option<i64>) -> Value {
    let rate = max_kbit.filter(|k| *k > 0).unwrap_or(100_000) * 1000;
    let mut containers = DIRECT_CONTAINERS.to_vec();
    containers.sort_unstable();
    let mut codecs = DIRECT_CODECS.to_vec();
    codecs.sort_unstable();
    codecs.extend_from_slice(PCM_PROFILE_CODECS);
    json!({
        "MaxStreamingBitrate": rate,
        "MaxStaticBitrate": rate,
        "MusicStreamingTranscodingBitrate": rate.min(TRANSCODE_KBIT * 1000),
        "DirectPlayProfiles": [{
            "Type": "Audio", // l10n:keep (Jellyfin/Plex protocol value)
            "Container": containers.join(","), // l10n:keep (Jellyfin/Plex protocol value)
            "AudioCodec": codecs.join(","),
        }],
        "TranscodingProfiles": [{
            "Type": "Audio", // l10n:keep (Jellyfin/Plex protocol value)
            "Container": TRANSCODE_CODEC, // l10n:keep (Jellyfin/Plex protocol value)
            "AudioCodec": TRANSCODE_CODEC,
            "Protocol": "http",
            "Context": "Streaming",
            "MaxAudioChannels": "2",
        }],
        "CodecProfiles": [],
        "SubtitleProfiles": [],
    })
}

/// The arguments of [`JellyfinClient::artists`] and [`JellyfinClient::album_artists`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistsQuery {
    /// Only artists of this music library (`parentId`).
    pub parent_id: Option<String>,
    /// Page size (`Limit`), default 100.
    pub limit: i64,
    /// Offset (`StartIndex`), default 0.
    pub start_index: i64,
    /// `SortBy`, default `SortName`.
    pub sort_by: String,
    /// `SortOrder`, default `Ascending`.
    pub sort_order: String,
    /// Only favourites (`isFavorite`).
    pub favorites_only: bool,
    /// Free text (`searchTerm`).
    pub search_term: Option<String>,
}

impl Default for ArtistsQuery {
    fn default() -> Self {
        Self {
            parent_id: None,
            limit: 100,
            start_index: 0,
            sort_by: "SortName".into(),
            sort_order: "Ascending".into(),
            favorites_only: false,
            search_term: None,
        }
    }
}

/// One line of a song text. Jellyfin counts in 100 ns ticks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricLine {
    /// The words; empty for an instrumental gap.
    pub text: String,
    /// When the line starts; `None` in a text without timing.
    pub start_ticks: Option<i64>,
}

impl LyricLine {
    /// The start in seconds.
    pub fn start_seconds(&self) -> Option<f64> {
        self.start_ticks.map(|t| t as f64 / 10_000_000.0)
    }
}

/// The header of a song text (`Metadata`); every part is optional.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsMetadata {
    /// Artist.
    pub artist: Option<String>,
    /// Album.
    pub album: Option<String>,
    /// Title.
    pub title: Option<String>,
    /// Who wrote the text.
    pub author: Option<String>,
    /// Who made this file (`By`).
    pub by: Option<String>,
    /// Shift of all start times in ticks.
    pub offset_ticks: Option<i64>,
    /// Length of the song in ticks.
    pub length_ticks: Option<i64>,
    /// The server's word on timing.
    pub is_synced: Option<bool>,
}

/// The text of a song (`GET Audio/{id}/Lyrics`), read on its own field by field: an entry or field of the wrong type is
/// skipped and never fails the text (`JLiedtext`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lyrics {
    /// The header.
    pub metadata: LyricsMetadata,
    /// The lines in order.
    pub lines: Vec<LyricLine>,
}

fn text_of(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_owned)
}

fn ticks_of(v: &Value, key: &str) -> Option<i64> {
    let n = v.get(key)?.as_number()?;
    n.as_i64().or_else(|| {
        let f = n.as_f64()?;
        (f.is_finite() && f.abs() < 9e18).then_some(f as i64)
    })
}

impl Lyrics {
    /// Reads the answer of the server.
    pub fn from_json(v: &Value) -> Self {
        let meta = v.get("Metadata").unwrap_or(&Value::Null);
        let metadata = LyricsMetadata {
            artist: text_of(meta, "Artist"),
            album: text_of(meta, "Album"), // l10n:keep (Jellyfin/Plex protocol value)
            title: text_of(meta, "Title"),
            author: text_of(meta, "Author"),
            by: text_of(meta, "By"),
            offset_ticks: ticks_of(meta, "Offset"),
            length_ticks: ticks_of(meta, "Length"),
            is_synced: meta.get("IsSynced").and_then(Value::as_bool),
        };
        let lines = v
            .get("Lyrics")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|l| l.is_object())
            .map(|l| LyricLine {
                text: text_of(l, "Text").unwrap_or_default(),
                start_ticks: ticks_of(l, "Start"), // l10n:keep (Jellyfin/Plex protocol value)
            })
            .collect();
        Self { metadata, lines }
    }

    /// No line has a word: nothing to show (`Liedtext.istLeer`).
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| l.text.trim().is_empty())
    }

    /// The lines carry start times, so the text can follow the song.
    pub fn is_synced(&self) -> bool {
        self.metadata
            .is_synced
            .unwrap_or_else(|| self.lines.iter().any(|l| l.start_ticks.is_some()))
    }
}

/// Which tracks the user switched a heart on or off for while they play. The server writes the position report's old copy
/// of the track's user data back, so a heart set during playback is gone after the next progress or stop report
/// (measured on Jellyfin 12.1, `Jellyfinfavoriten.swift:4-24`). Remember the choice here with [`FavoriteHold::remember`],
/// and after every report of that track call [`JellyfinClient::favorite_after_report`].
#[derive(Default)]
pub struct FavoriteHold {
    switched: Mutex<HashMap<String, bool>>,
}

impl FavoriteHold {
    /// An empty hold.
    pub fn new() -> Self {
        Self::default()
    }

    fn with<R>(&self, f: impl FnOnce(&mut HashMap<String, bool>) -> R) -> R {
        f(&mut self.switched.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The user switched this track's heart.
    pub fn remember(&self, item_id: &str, on: bool) {
        self.with(|m| m.insert(item_id.to_owned(), on));
    }

    /// What the user wants for this track, if they switched it.
    pub fn wanted(&self, item_id: &str) -> Option<bool> {
        self.with(|m| m.get(item_id).copied())
    }

    /// The track is done (after `Stopped`): the next start reads the state fresh.
    pub fn forget(&self, item_id: &str) {
        self.with(|m| m.remove(item_id));
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CreatedPlaylist {
    id: String,
}

impl<T: HttpTransport> JellyfinClient<T> {
    /// A query with what a list of tracks shows: user data and one small picture.
    fn track_list_query(&self, user_id: &str, limit: i64) -> Query {
        Query::new()
            .add("userId", user_id)
            .add("Limit", limit)
            .add("Fields", TRACK_FIELDS)
            .add("EnableUserData", "true")
            .add("EnableImageTypes", "Primary")
            .add("ImageTypeLimit", 1)
    }

    async fn artist_list(&self, path: &str, a: &ArtistsQuery) -> Result<ItemsResponse, ErrorKind> {
        let s = self.require_session()?;
        let mut q = Query::new()
            .add("userId", &s.user_id)
            .add("Fields", ARTIST_FIELDS)
            .add("EnableUserData", "true")
            .add("EnableImageTypes", "Primary,Backdrop")
            .add("ImageTypeLimit", 1)
            .add("SortBy", &a.sort_by)
            .add("SortOrder", &a.sort_order)
            .add("StartIndex", a.start_index)
            .add("Limit", a.limit);
        if a.favorites_only {
            q.push("isFavorite", "true");
        }
        if let Some(p) = &a.parent_id {
            q.push("parentId", p);
        }
        if let Some(t) = &a.search_term {
            q.push("searchTerm", t);
        }
        self.send(self.get(path, &q)?).await
    }

    /// `GET Artists`: everyone who appears on a track, composers and guests included (search, `ArtistItems`).
    pub async fn artists(&self, a: &ArtistsQuery) -> Result<ItemsResponse, ErrorKind> {
        self.artist_list("Artists", a).await
    }

    /// `GET Artists/AlbumArtists`: the artists that have albums of their own (the artist list of the library).
    pub async fn album_artists(&self, a: &ArtistsQuery) -> Result<ItemsResponse, ErrorKind> {
        self.artist_list("Artists/AlbumArtists", a).await
    }

    /// `GET Items/{id}/InstantMix`: a mix of tracks like this song, album, artist, playlist or genre item.
    pub async fn instant_mix(&self, item_id: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        let s = self.require_session()?;
        let q = self.track_list_query(&s.user_id, limit);
        Ok(self
            .send::<ItemsResponse>(self.get(&format!("Items/{item_id}/InstantMix"), &q)?)
            .await?
            .items)
    }

    /// `GET Playlists/{id}/Items`, in the playlist's order, with the fields of a track list. Every entry carries its
    /// `PlaylistItemId` ([`Item::playlist_item_id`]), which [`Self::playlist_remove`] and [`Self::playlist_move`] take.
    pub async fn playlist_tracks(&self, playlist: &str) -> Result<Vec<Item>, ErrorKind> {
        let s = self.require_session()?;
        let q = self.track_list_query(&s.user_id, 2000);
        Ok(self
            .send::<ItemsResponse>(self.get(&format!("Playlists/{playlist}/Items"), &q)?)
            .await?
            .items)
    }

    /// `GET Audio/{id}/Lyrics`. A 404 means the server has no text for the song: `Ok(None)`, not an error; a text
    /// without a single word is `None` as well.
    pub async fn lyrics(&self, item_id: &str) -> Result<Option<Lyrics>, ErrorKind> {
        self.require_session()?;
        let req = self.get(&format!("Audio/{item_id}/Lyrics"), &Query::new())?;
        match self.send::<Value>(req).await {
            Ok(v) => {
                let lyrics = Lyrics::from_json(&v);
                Ok((!lyrics.is_empty()).then_some(lyrics))
            }
            Err(ErrorKind::Http { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `POST Playlists` with the tracks to start with; the id of the new playlist.
    pub async fn playlist_create(
        &self,
        name: &str,
        track_ids: &[String],
    ) -> Result<String, ErrorKind> {
        let s = self.require_session()?;
        let body = Self::json_body(&json!({
            "Name": name, // l10n:keep (Jellyfin/Plex protocol value)
            "Ids": track_ids,
            "UserId": s.user_id,
            "MediaType": "Audio", // l10n:keep (Jellyfin/Plex protocol value)
        }))?;
        let req = self.request("Playlists", Method::Post, &Query::new(), Some(body))?; // l10n:keep (Jellyfin/Plex protocol value)
        Ok(self.send::<CreatedPlaylist>(req).await?.id)
    }

    /// `POST Playlists/{id}` with a new name (Jellyfin 10.9 and later).
    pub async fn playlist_rename(&self, playlist: &str, name: &str) -> Result<(), ErrorKind> {
        self.require_session()?;
        let body = Self::json_body(&json!({ "Name": name }))?; // l10n:keep (Jellyfin/Plex protocol value)
        let req = self.request(
            &format!("Playlists/{playlist}"),
            Method::Post,
            &Query::new(),
            Some(body),
        )?;
        self.send_ignoring_body(req).await
    }

    /// `POST Playlists/{id}/Items?ids=…`: adds tracks at the end, [`PLAYLIST_CHUNK`] ids per request.
    pub async fn playlist_add(
        &self,
        playlist: &str,
        track_ids: &[String],
    ) -> Result<(), ErrorKind> {
        let s = self.require_session()?;
        for chunk in track_ids.chunks(PLAYLIST_CHUNK) {
            let q = Query::new()
                .add("ids", chunk.join(","))
                .add("userId", &s.user_id);
            let req = self.request(
                &format!("Playlists/{playlist}/Items"),
                Method::Post,
                &q,
                None,
            )?;
            self.send_ignoring_body(req).await?;
        }
        Ok(())
    }

    /// `DELETE Playlists/{id}/Items?entryIds=…`: removes entries by their `PlaylistItemId`, not by track id (a track can
    /// be in a playlist twice, and the wrong one would go), [`PLAYLIST_CHUNK`] per request.
    pub async fn playlist_remove(
        &self,
        playlist: &str,
        entry_ids: &[String],
    ) -> Result<(), ErrorKind> {
        self.require_session()?;
        for chunk in entry_ids.chunks(PLAYLIST_CHUNK) {
            let q = Query::new().add("entryIds", chunk.join(","));
            let req = self.request(
                &format!("Playlists/{playlist}/Items"),
                Method::Delete,
                &q,
                None,
            )?;
            self.send_ignoring_body(req).await?;
        }
        Ok(())
    }

    /// `POST Playlists/{id}/Items/{entry}/Move/{newIndex}`: moves one entry (its `PlaylistItemId`) to a place.
    pub async fn playlist_move(
        &self,
        playlist: &str,
        entry_id: &str,
        new_index: i64,
    ) -> Result<(), ErrorKind> {
        self.require_session()?;
        let req = self.request(
            &format!("Playlists/{playlist}/Items/{entry_id}/Move/{new_index}"),
            Method::Post,
            &Query::new(),
            None,
        )?;
        self.send_ignoring_body(req).await
    }

    /// `DELETE Items/{id}`: deletes the playlist.
    pub async fn playlist_delete(&self, playlist: &str) -> Result<(), ErrorKind> {
        self.require_session()?;
        let req = self.request(
            &format!("Items/{playlist}"),
            Method::Delete,
            &Query::new(),
            None,
        )?;
        self.send_ignoring_body(req).await
    }

    /// Switches a favourite for a song, album, artist or playlist: `POST` or `DELETE UserFavoriteItems/{id}` (Jellyfin
    /// 10.9 and later); on 404 or 405 `Users/{userId}/FavoriteItems/{id}`, which every server knows. After the first
    /// refusal the old path is used for the rest of the session.
    pub async fn favorite_set(&self, item_id: &str, on: bool) -> Result<(), ErrorKind> {
        let s = self.require_session()?;
        let method = if on { Method::Post } else { Method::Delete };
        if !self.state().favorites_old_path {
            let q = Query::new().add("userId", &s.user_id);
            let req = self.request(&format!("UserFavoriteItems/{item_id}"), method, &q, None)?;
            match self.send_ignoring_body(req).await {
                Err(ErrorKind::Http {
                    status: 404 | 405, ..
                }) => self.state().favorites_old_path = true,
                other => return other,
            }
        }
        let req = self.request(
            &format!("Users/{}/FavoriteItems/{item_id}", s.user_id),
            method,
            &Query::new(),
            None,
        )?;
        self.send_ignoring_body(req).await
    }

    /// Sets the heart again after a playback report of a track the user switched meanwhile (see [`FavoriteHold`]); `ended`
    /// after the `Stopped` report, which also drops the track from the hold. Does nothing for a track not switched.
    pub async fn favorite_after_report(
        &self,
        hold: &FavoriteHold,
        item_id: &str,
        ended: bool,
    ) -> Result<(), ErrorKind> {
        let Some(on) = hold.wanted(item_id) else {
            return Ok(());
        };
        let result = self.favorite_set(item_id, on).await;
        if ended {
            hold.forget(item_id);
        }
        result
    }

    /// `POST {path}` with a JSON body, the answer unread: the playback reports of the music client (`Sessions/Playing`,
    /// `Sessions/Playing/Progress`, `Sessions/Playing/Stopped`), whose body carries more than a [`crate::ReportPlan`]:
    /// the queue, the repeat mode and the volume, so another device sees what plays here.
    pub async fn post_report(&self, path: &str, body: &Value) -> Result<(), ErrorKind> {
        self.require_session()?;
        let req = self.request(
            path,
            Method::Post,
            &Query::new(),
            Some(Self::json_body(body)?),
        )?;
        self.send_ignoring_body(req).await
    }

    /// `POST UserPlayedItems/{id}?userId&datePlayed`: marks a song as played at a time (`date_played` is ISO 8601 in UTC),
    /// for a listen that happened while the server could not be reached.
    pub async fn played_at(&self, item_id: &str, date_played: &str) -> Result<(), ErrorKind> {
        let s = self.require_session()?;
        let q = Query::new()
            .add("userId", &s.user_id)
            .add("datePlayed", date_played);
        let req = self.request(
            &format!("UserPlayedItems/{item_id}"),
            Method::Post,
            &q,
            None,
        )?;
        self.send_ignoring_body(req).await
    }

    /// `POST Items/{id}/PlaybackInfo` for a song with [`audio_device_profile`] and `AutoOpenLiveStream=false`: the server
    /// answers whether the file may play as it is ([`ServerDecision::from_playback_info`]) and gives the `PlaySessionId`
    /// of the reports. `max_kbit` is the user's limit for this network.
    pub async fn audio_playback_info(
        &self,
        item_id: &str,
        max_kbit: Option<i64>,
    ) -> Result<PlaybackInfoResponse, ErrorKind> {
        let s = self.require_session()?;
        let body = Self::json_body(&json!({ "DeviceProfile": audio_device_profile(max_kbit) }))?;
        let q = Query::new()
            .add("userId", &s.user_id)
            .add("AutoOpenLiveStream", "false");
        let req = self.request(
            &format!("Items/{item_id}/PlaybackInfo"),
            Method::Post,
            &q,
            Some(body),
        )?;
        self.send(req).await
    }

    fn audio_url(
        &self,
        path: &str,
        mut q: Query,
        media_source_id: Option<&str>,
        item_id: &str,
        play_session_id: Option<&str>,
    ) -> Result<Url, ErrorKind> {
        let s = self.require_session()?;
        q.push("mediaSourceId", media_source_id.unwrap_or(item_id));
        q.push("deviceId", &self.config.device_id);
        if let Some(p) = play_session_id {
            q.push("playSessionId", p);
        }
        // The player fetches by itself and sends no headers: the token goes in the address (`ApiKey`; `api_key` is gone
        // in Jellyfin 12, and Emby only knows that one).
        q.push(self.token_name(), &s.access_token);
        build_url(&self.base_url, path, &q.0).ok_or(ErrorKind::InvalidServerUrl)
    }

    /// The address of the file as it is: `Audio/{id}/stream.{ext}?static=true&…&ApiKey=…`. The extension is the
    /// container when the device opens it ([`DIRECT_CONTAINERS`]); the player recognises the format by it. `media_source_id`
    /// defaults to the item id.
    pub fn audio_stream_url(
        &self,
        item_id: &str,
        container: Option<&str>,
        media_source_id: Option<&str>,
        play_session_id: Option<&str>,
    ) -> Result<Url, ErrorKind> {
        let ext = container
            .map(str::to_ascii_lowercase)
            .filter(|c| DIRECT_CONTAINERS.contains(&c.as_str()));
        let path = match ext {
            Some(e) => format!("Audio/{item_id}/stream.{e}"),
            None => format!("Audio/{item_id}/stream"),
        };
        let q = Query::new().add("static", "true");
        self.audio_url(&path, q, media_source_id, item_id, play_session_id)
    }

    /// The address of the converted stream: `Audio/{id}/stream.mp3?static=false&audioCodec=mp3&audioBitRate=<kbit*1000>&…`,
    /// stereo, one continuous response (no HLS), with `estimateContentLength` so the player knows a length.
    pub fn audio_transcode_url(
        &self,
        item_id: &str,
        kbit: i64,
        media_source_id: Option<&str>,
        play_session_id: Option<&str>,
    ) -> Result<Url, ErrorKind> {
        let q = Query::new()
            .add("static", "false")
            .add("audioCodec", TRANSCODE_CODEC)
            .add("audioBitRate", kbit * 1000)
            .add("maxAudioChannels", 2)
            .add("estimateContentLength", "true");
        self.audio_url(
            &format!("Audio/{item_id}/stream.{TRANSCODE_CODEC}"),
            q,
            media_source_id,
            item_id,
            play_session_id,
        )
    }
}
