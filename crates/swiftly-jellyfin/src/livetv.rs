//! The Live TV calls of Jellyfin and Emby (CORE-PLAN 6.1), as plain client methods that return
//! `swiftly-livetv` types. The `LiveTvProvider` trait is implemented later in `swiftly-vm`.
//!
//! Emby takes the same paths: [`crate::emby::rewrite_path`] leaves the `LiveTv/...`,
//! `Items/{id}/PlaybackInfo`, `Sessions/Playing*` and `LiveStreams/Close` paths as they are and
//! turns the favourite path into the user path. Nothing here was run against an Emby with
//! Premiere; the Emby branches are marked unverified in their tests.
//!
//! Tokens: the stream address from the server carries `ApiKey=...`, so it only leaves this module
//! inside a [`SecretUrl`]; no error or log text here contains it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelNumber, ChannelPage, CloseRef, FavOrigin,
    GuideFailure, ImageRef, LiveStreamHandle, LogoFallback, PlayMethod as LivePlayMethod, Program,
    ProgramKind, SecretUrl, SeekInfo, TuneFailure, TuneRef, TunerInfo, UtcMs,
};
use swiftly_model::{MediaStream, parse_timestamp, timestamp_days_before};
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method, TransportReason, url_error};

use crate::client::{JellyfinClient, Query};
use crate::endpoints::PlaybackInfoBody;
use crate::reporting::{PlayMethod, ReportPlan, live_report_body};
use crate::session::ServerKind;

/// Most channel ids one `GET LiveTv/Programs` carries; more go by `POST`.
const PROGRAMS_GET_MAX_CHANNELS: usize = 75;
const GUIDE_TIMEOUT: Duration = Duration::from_secs(15);
const PROGRAMS_TIMEOUT: Duration = Duration::from_secs(20);
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(10);
/// A 500 on an open that comes this soon after a close may be the server still counting the old
/// stream (one tuner): the caller retries once (rule 6 of the live session).
pub const OPEN_RETRY_AFTER_CLOSE: Duration = Duration::from_secs(3);
/// The first words of the text body Jellyfin sends for every failed open, tuner limit included (jf-51).
const OPEN_ERROR_TEXT: &str = "Error processing request";

/// Why an open failed, with what the caller needs for its own rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenError {
    /// The failure the screens and the retune ladder work with.
    pub failure: TuneFailure,
    /// The HTTP status of the answer; `None` when no answer came.
    pub status: Option<u16>,
    /// How long the request took until it failed.
    pub elapsed: Duration,
}

impl OpenError {
    /// The "one retry after a close" rule: an HTTP 500 that comes within
    /// [`OPEN_RETRY_AFTER_CLOSE`] of the close the caller sent before this open. The client keeps
    /// no clock of closes, so the caller passes the time since its close.
    pub fn retry_after_close(&self, since_close: Duration) -> bool {
        self.status == Some(500) && since_close <= OPEN_RETRY_AFTER_CLOSE
    }
}

// ---- wire ---------------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct InfoWire {
    is_enabled: bool,
    enabled_users: Vec<String>,
    services: Vec<ServiceWire>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct ServiceWire {
    tuners: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct GuideInfoWire {
    start_date: Option<String>,
    end_date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", bound = "T: Deserialize<'de>")]
struct ListWire<T> {
    #[serde(default = "Vec::new")]
    items: Vec<T>,
    #[serde(default)]
    total_record_count: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct UserDataWire {
    is_favorite: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct ChannelWire {
    id: String,
    name: Option<String>,
    number: Option<Value>,
    channel_number: Option<Value>,
    image_tags: HashMap<String, String>,
    user_data: Option<UserDataWire>,
    /// The server's own tags of the channel (`Fields=Tags`); the only group-like field a channel carries.
    tags: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct ProgramWire {
    id: String,
    channel_id: Option<String>,
    name: Option<String>,
    episode_title: Option<String>,
    overview: Option<String>,
    genres: Vec<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    parent_index_number: Option<i64>,
    index_number: Option<i64>,
    is_movie: bool,
    is_series: bool,
    is_sports: bool,
    is_news: bool,
    is_kids: bool,
    is_premiere: bool,
    is_live: bool,
    is_repeat: bool,
    #[serde(rename = "IsHD")]
    is_hd: bool,
    official_rating: Option<String>,
    image_tags: HashMap<String, String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct OpenWire {
    media_sources: Vec<OpenSourceWire>,
    play_session_id: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct OpenSourceWire {
    id: Option<String>,
    live_stream_id: Option<String>,
    transcoding_url: Option<String>,
    container: Option<String>,
    path: Option<String>,
    protocol: Option<String>,
    supports_direct_play: bool,
    is_remote: bool,
    requires_looping: bool,
    play_session_id: Option<String>,
    media_streams: Vec<MediaStream>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct SessionWire {
    id: String,
    user_id: Option<String>,
    user_name: Option<String>,
    device_id: Option<String>,
    device_name: Option<String>,
    now_playing_item: Option<SessionItemWire>,
    play_state: Option<SessionPlayStateWire>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct SessionItemWire {
    name: Option<String>,
    #[serde(rename = "Type")]
    item_type: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct SessionPlayStateWire {
    live_stream_id: Option<String>,
}

fn text_of(v: &Option<Value>) -> Option<String> {
    match v.as_ref()? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// `2026-11-29T22:15:00.0000000Z` (any fraction length) as milliseconds since 1970.
fn ms_of(text: &Option<String>) -> Option<UtcMs> {
    let secs = parse_timestamp(text.as_deref()?)?;
    Some((secs * 1000.0).round() as UtcMs)
}

/// Milliseconds as the whole-second ISO text the guide queries use.
fn iso(ms: UtcMs) -> String {
    timestamp_days_before(ms as f64 / 1000.0, 0)
}

fn primary_image(id: &str, tags: &HashMap<String, String>) -> Option<ImageRef> {
    tags.get("Primary").map(|tag| ImageRef {
        path: format!("Items/{id}/Images/Primary"),
        tag: Some(tag.clone()),
    })
}

/// The server's tags as `Channel::groups` ids (`tag:<name>`): trimmed, empty ones dropped, no repeats.
/// A server that sends no tags gives no groups (nothing is invented).
fn tag_groups(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        let id = format!("{}{tag}", swiftly_livetv::groups::TAG_PREFIX);
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn channel_of(w: ChannelWire) -> Option<Channel> {
    if w.id.is_empty() {
        return None;
    }
    let name = w.name.unwrap_or_default();
    let number = text_of(&w.channel_number)
        .or_else(|| text_of(&w.number))
        .unwrap_or_default();
    Some(Channel {
        id: ChannelId(w.id.clone()),
        number: ChannelNumber::parse(&number),
        fallback: LogoFallback::from_name(&name),
        logo: primary_image(&w.id, &w.image_tags),
        favourite: w.user_data.is_some_and(|d| d.is_favorite),
        hidden: false,
        groups: tag_groups(w.tags.as_deref().unwrap_or_default()),
        tune: TuneRef::Jellyfin { item_id: w.id },
        name,
    })
}

/// Movie, sports, news, then kids, then series; what the server flags nothing of is `Other`.
fn kind_of(w: &ProgramWire) -> ProgramKind {
    if w.is_movie {
        ProgramKind::Movie
    } else if w.is_sports {
        ProgramKind::Sports
    } else if w.is_news {
        ProgramKind::News
    } else if w.is_kids {
        ProgramKind::Kids
    } else if w.is_series {
        ProgramKind::Series
    } else {
        ProgramKind::Other
    }
}

/// A program without a channel, a start or an end, or with `end <= start`, is dropped (G-3).
fn program_of(w: ProgramWire) -> Option<Program> {
    let (start, end) = (ms_of(&w.start_date)?, ms_of(&w.end_date)?);
    let channel = w.channel_id.clone().filter(|c| !c.is_empty())?;
    let mut p = Program::new(&w.id, &channel, start, end, w.name.as_deref().unwrap_or(""));
    p.kind = kind_of(&w);
    p.episode_title = w.episode_title.filter(|t| !t.is_empty());
    p.overview = w.overview.filter(|t| !t.is_empty());
    p.season = w.parent_index_number.and_then(|n| i32::try_from(n).ok());
    p.episode = w.index_number.and_then(|n| i32::try_from(n).ok());
    p.is_premiere = w.is_premiere;
    p.is_live = w.is_live;
    p.is_repeat = w.is_repeat;
    p.is_hd = w.is_hd;
    p.rating = w.official_rating.filter(|r| !r.trim().is_empty());
    p.image = primary_image(&w.id, &w.image_tags);
    p.genres = w.genres;
    p.is_valid().then_some(p)
}

/// The value of one query parameter of a (relative) url; empty when absent.
fn query_value(url: &str, name: &str) -> String {
    url.split_once('?')
        .map(|(_, q)| q)
        .into_iter()
        .flat_map(|q| q.split('&'))
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
        .unwrap_or_default()
        .replace("%2C", ",")
        .replace("%2c", ",")
}

fn guide_failure(e: &ErrorKind) -> GuideFailure {
    match e {
        // The account may not use Live TV, or the server has no Live TV at all.
        ErrorKind::Http { status: 401, .. } | ErrorKind::NotAuthenticated => {
            GuideFailure::SessionExpired
        }
        ErrorKind::Http {
            status: 403 | 404, ..
        } => GuideFailure::NoLiveTv,
        ErrorKind::Network { .. }
        | ErrorKind::Certificate(_)
        | ErrorKind::Transport(_)
        | ErrorKind::Cancelled => GuideFailure::Offline,
        ErrorKind::Decoding(_) => GuideFailure::Unreadable,
        _ => GuideFailure::Server,
    }
}

fn open_error(e: ErrorKind, elapsed: Duration) -> OpenError {
    let (failure, status) = match e {
        ErrorKind::Http { status, body } => (
            match status {
                500 if body
                    .as_deref()
                    .is_some_and(|b| b.starts_with(OPEN_ERROR_TEXT)) =>
                {
                    TuneFailure::TunerBusy {
                        holder: None,
                        can_end: false,
                    }
                }
                401 => TuneFailure::SessionExpired,
                403 => TuneFailure::Denied,
                404 => TuneFailure::NotFound,
                other => TuneFailure::Server(other),
            },
            Some(status),
        ),
        ErrorKind::Network { code } if code == url_error::TIMED_OUT => (TuneFailure::Timeout, None),
        ErrorKind::NotAuthenticated => (TuneFailure::SessionExpired, None),
        ErrorKind::Transport(TransportReason::LoginPage) => (TuneFailure::Denied, None),
        ErrorKind::Decoding(_) => (TuneFailure::Server(200), None),
        _ => (TuneFailure::Offline, None),
    };
    OpenError {
        failure,
        status,
        elapsed,
    }
}

fn timed(mut req: HttpRequest, timeout: Duration) -> HttpRequest {
    req.timeout = Some(timeout);
    req
}

impl<T: HttpTransport> JellyfinClient<T> {
    fn absolute(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_owned()
        } else {
            format!(
                "{}/{}",
                self.base_text.trim_end_matches('/'),
                path.trim_start_matches('/')
            )
        }
    }

    // ---- guide --------------------------------------------------------------------------

    /// `GET LiveTv/Info` and `GET LiveTv/GuideInfo`. Live TV is on when the server says so and
    /// lists this user. Emby: `Services` is optional; with Live TV on but an empty first channel page
    /// the answer is `NeedsPremiere` (one more request, `limit=1`).
    ///
    /// # Errors
    /// A [`GuideFailure`] from the server answer.
    pub async fn livetv_availability(&self) -> Result<Availability, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let info: InfoWire = self
            .live_get("LiveTv/Info", &Query::new(), GUIDE_TIMEOUT)
            .await?;
        let tuners: usize = info.services.iter().map(|x| x.tuners.len()).sum();
        let tuner = TunerInfo {
            count: u32::try_from(tuners).ok().filter(|n| *n > 0),
            busy_known: false,
        };
        if !info.is_enabled || !info.enabled_users.contains(&s.user_id) {
            return Ok(Availability {
                enabled: false,
                tuner,
                guide_days: (0, 0),
            });
        }
        let guide: GuideInfoWire = self
            .live_get("LiveTv/GuideInfo", &Query::new(), GUIDE_TIMEOUT)
            .await?;
        let guide_days = (
            ms_of(&guide.start_date).ok_or(GuideFailure::Unreadable)?,
            ms_of(&guide.end_date).ok_or(GuideFailure::Unreadable)?,
        );
        if self.config.kind == ServerKind::Emby
            && self.livetv_channels(0, 1).await?.channels.is_empty()
        {
            return Err(GuideFailure::NeedsPremiere);
        }
        Ok(Availability {
            enabled: true,
            tuner,
            guide_days,
        })
    }

    /// `GET LiveTv/Channels` page: the server's own order (by number), with pictures and the
    /// favourite flag, without the current program. `limit` is 75 in the app.
    ///
    /// # Errors
    /// A [`GuideFailure`] from the server answer.
    pub async fn livetv_channels(
        &self,
        start: u32,
        limit: u32,
    ) -> Result<ChannelPage, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let q = Query::new()
            .add("userId", &s.user_id)
            .add("startIndex", start)
            .add("limit", limit)
            .add("addCurrentProgram", false)
            .add("enableImages", true)
            .add("enableUserData", true)
            .add("enableFavoriteSorting", false)
            .add("fields", "Tags");
        let list: ListWire<ChannelWire> =
            self.live_get("LiveTv/Channels", &q, GUIDE_TIMEOUT).await?;
        Ok(ChannelPage {
            channels: list.items.into_iter().filter_map(channel_of).collect(),
            start,
            total: list.total_record_count.and_then(|n| u32::try_from(n).ok()),
        })
    }

    /// The programs of `channels` that overlap `[from, to)`, in start order. Up to 75 channels
    /// go by `GET`, more by `POST` (same fields). A program with no usable time is dropped.
    /// The POST has no own retry here: the caller retries after 500 ms on a transport error.
    ///
    /// # Errors
    /// A [`GuideFailure`] from the server answer.
    pub async fn livetv_programs(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
    ) -> Result<Vec<Program>, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let (min_end, max_start) = (iso(from + 1000), iso(to - 1000));
        let ids: Vec<&str> = channels.iter().map(|c| c.0.as_str()).collect();
        let list: ListWire<ProgramWire> = if ids.len() > PROGRAMS_GET_MAX_CHANNELS {
            let body = serde_json::json!({
                "UserId": s.user_id,
                "ChannelIds": ids,
                "MinEndDate": min_end,
                "MaxStartDate": max_start,
                "EnableImages": false,
                "EnableUserData": false,
                "SortBy": ["StartDate"],
                "Limit": 5000,
            });
            let req = self
                .request(
                    "LiveTv/Programs",
                    Method::Post,
                    &Query::new(),
                    Some(Self::json_body(&body).map_err(|e| guide_failure(&e))?),
                )
                .map_err(|e| guide_failure(&e))?;
            self.send(timed(req, PROGRAMS_TIMEOUT))
                .await
                .map_err(|e| guide_failure(&e))?
        } else {
            let q = Query::new()
                .add("userId", &s.user_id)
                .add("channelIds", ids.join(","))
                .add("minEndDate", min_end)
                .add("maxStartDate", max_start)
                .add("enableImages", false)
                .add("enableUserData", false)
                .add("sortBy", "StartDate")
                .add("limit", 5000);
            self.live_get("LiveTv/Programs", &q, PROGRAMS_TIMEOUT)
                .await?
        };
        Ok(list.items.into_iter().filter_map(program_of).collect())
    }

    /// `GET LiveTv/Programs/{id}`: the full program with overview, genres and picture.
    ///
    /// # Errors
    /// A [`GuideFailure`]; `Unreadable` when the answer has no usable time.
    pub async fn livetv_program(&self, id: &str) -> Result<Program, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let q = Query::new().add("userId", &s.user_id);
        let wire: ProgramWire = self
            .live_get(&format!("LiveTv/Programs/{id}"), &q, GUIDE_TIMEOUT)
            .await?;
        program_of(wire).ok_or(GuideFailure::Unreadable)
    }

    /// `GET LiveTv/Programs/Recommended?isAiring=true`: what is on now, one per channel.
    ///
    /// # Errors
    /// A [`GuideFailure`] from the server answer.
    pub async fn livetv_on_now(&self, limit: u32) -> Result<Vec<Program>, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let q = Query::new()
            .add("userId", &s.user_id)
            .add("isAiring", true)
            .add("limit", limit)
            .add("enableImages", false);
        let list: ListWire<ProgramWire> = self
            .live_get("LiveTv/Programs/Recommended", &q, GUIDE_TIMEOUT)
            .await?;
        Ok(list.items.into_iter().filter_map(program_of).collect())
    }

    /// `POST|DELETE UserFavoriteItems/{channel}` (Emby: the user path). No retry.
    ///
    /// # Errors
    /// A [`GuideFailure`] from the server answer.
    pub async fn livetv_set_favourite(
        &self,
        channel: &ChannelId,
        on: bool,
    ) -> Result<FavOrigin, GuideFailure> {
        let s = self.require_session().map_err(|e| guide_failure(&e))?;
        let method = if on { Method::Post } else { Method::Delete };
        let q = Query::new().add("userId", &s.user_id);
        let req = self
            .request(
                &format!("UserFavoriteItems/{}", channel.0),
                method,
                &q,
                None,
            )
            .map_err(|e| guide_failure(&e))?;
        self.send_ignoring_body(timed(req, GUIDE_TIMEOUT))
            .await
            .map_err(|e| guide_failure(&e))?;
        Ok(FavOrigin::Server)
    }

    async fn live_get<D: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        q: &Query,
        timeout: Duration,
    ) -> Result<D, GuideFailure> {
        let req = self.get(path, q).map_err(|e| guide_failure(&e))?;
        self.send(timed(req, timeout))
            .await
            .map_err(|e| guide_failure(&e))
    }

    // ---- tune ---------------------------------------------------------------------------

    /// Opens a channel: `POST Items/{channel}/PlaybackInfo?userId=U` with `AutoOpenLiveStream`
    /// and `IsPlayback` (direct play where the server offers it, else the HLS transcode), 20 s, never retried. `profile` is the
    /// device profile as JSON. The handle carries the id of the open stream and the stream
    /// address (with the token, inside a [`SecretUrl`]).
    ///
    /// The server opens a stream and counts a consumer. Release it exactly once, see
    /// [`Self::report_live_stopped`] and [`Self::close_live_stream`].
    ///
    /// # Errors
    /// [`OpenError`]: tuner busy (HTTP 500 with the server's error text), not found, denied,
    /// timeout, offline, or a server failure; a 200 without a live stream id is `Server(200)`.
    pub async fn open_live_stream<P: Serialize>(
        &self,
        channel: &ChannelId,
        profile: &P,
        max_streaming_bitrate: i64,
        generation: u64,
    ) -> Result<LiveStreamHandle, OpenError> {
        let started = Instant::now();
        let fail = |e: ErrorKind| open_error(e, started.elapsed());
        let s = self.require_session().map_err(fail)?;
        let body = Self::json_body(&PlaybackInfoBody {
            user_id: None,
            device_profile: profile,
            max_streaming_bitrate,
            auto_open_live_stream: true,
            is_playback: Some(true),
            enable_direct_play: true,
            enable_direct_stream: true,
            enable_transcoding: true,
            audio_stream_index: None,
            subtitle_stream_index: None,
            media_source_id: None,
        })
        .map_err(fail)?;
        let q = Query::new().add("userId", &s.user_id);
        let req = self
            .request(
                &format!("Items/{}/PlaybackInfo", channel.0),
                Method::Post,
                &q,
                Some(body),
            )
            .map_err(fail)?;
        let wire: OpenWire = self.send(timed(req, OPEN_TIMEOUT)).await.map_err(fail)?;
        let no_stream = || OpenError {
            failure: TuneFailure::Server(200),
            status: Some(200),
            elapsed: started.elapsed(),
        };
        let source = wire
            .media_sources
            .into_iter()
            .next()
            .ok_or_else(no_stream)?;
        let live_stream_id = source
            .live_stream_id
            .clone()
            .filter(|i| !i.is_empty())
            .ok_or_else(no_stream)?;
        let play_session_id = wire
            .play_session_id
            .or_else(|| source.play_session_id.clone())
            .unwrap_or_default();
        let close = CloseRef::Jellyfin {
            item_id: channel.0.clone(),
            live_stream_id: live_stream_id.clone(),
            play_session_id: play_session_id.clone(),
            media_source_id: source.id.clone().unwrap_or_default(),
        };
        let Some((url, method)) =
            self.live_address(channel, &source, &live_stream_id, &play_session_id)
        else {
            // The server counts this open as a consumer: let go of it, once, or the tuner stays taken. The channel
            // failed either way, so an answer to the close changes nothing.
            let _ = self.close_live_stream(&close).await;
            return Err(no_stream());
        };
        Ok(LiveStreamHandle {
            channel: channel.clone(),
            generation,
            close,
            url: SecretUrl::new(url),
            container: source.container,
            seekable: SeekInfo::SinceTuneIn,
            tracks: source.media_streams,
            method,
        })
    }

    /// The address a live source is played at and how.
    ///
    /// A source the server marks `IsRemote` + `Protocol=Http` (an M3U tuner entry with a public address) is read at
    /// its own `Path` when the server says it can be played directly, and also when the path is a manifest
    /// (`.m3u8`, `.m3u`, `.mpd`): since Jellyfin 12 `M3UTunerHost.CreateMediaSourceInfo` sets `SupportsDirectPlay`
    /// to false for every manifest, because the server cannot hand a playlist with relative variant and segment
    /// addresses out under its own url. Read at its origin those addresses resolve, so nothing is lost. The server's
    /// own HLS transcode of such a source needs 12 to 16 s for its first playlist, longer than the engine waits
    /// (10 s). A source that must be looped by the server (`RequiresLooping`) and every non-remote or non-HTTP
    /// source keeps using the transcoding address.
    ///
    /// Without a transcoding address the server hands the open stream out as it is: an M3U channel with
    /// `AllowStreamSharing` and a TS source is read once by the server (`SharedHttpStream`, `IsRemote=false`, `Path` a
    /// loopback address of the server itself), allowed for direct play, and gets no `TranscodingUrl`. It is played at
    /// `Videos/{channel}/stream?static=true` with the `liveStreamId`, as the server's own web client does.
    /// `None`: the server offers no way to play it.
    fn live_address(
        &self,
        channel: &ChannelId,
        source: &OpenSourceWire,
        live_stream_id: &str,
        play_session_id: &str,
    ) -> Option<(String, LivePlayMethod)> {
        if let Some(path) = Self::own_address(source) {
            return Some((path.to_owned(), LivePlayMethod::DirectPlay));
        }
        if let Some(url) = source.transcoding_url.as_deref().filter(|u| !u.is_empty()) {
            // `TranscodingUrl` is present, so the server converts; its reasons ride in the url.
            let method =
                LivePlayMethod::from_jellyfin_reasons(&query_value(url, "TranscodeReasons"));
            return Some((self.absolute(url), method));
        }
        if !source.supports_direct_play {
            return None;
        }
        let mut url = self
            .stream_url(
                &channel.0,
                source.id.as_deref(),
                Some(play_session_id).filter(|p| !p.is_empty()),
            )
            .ok()?;
        url.query_pairs_mut()
            .append_pair("liveStreamId", live_stream_id);
        Some((url.into(), LivePlayMethod::DirectPlay))
    }

    /// The source's own public address, when the app should play it instead of the server's conversion.
    fn own_address(source: &OpenSourceWire) -> Option<&str> {
        let path = source.path.as_deref()?;
        let public_http = source.is_remote
            && !source.requires_looping
            && source.protocol.as_deref() == Some("Http")
            && (path.starts_with("http://") || path.starts_with("https://"));
        (public_http && (source.supports_direct_play || is_manifest_path(path))).then_some(path)
    }

    /// Switches the audio or subtitle track of an open channel: `POST Items/{channel}/PlaybackInfo` with the
    /// open stream's `liveStreamId`, no auto-open. The answer carries the same `LiveStreamId` and a new stream
    /// address; the tuner count does not change, nothing is opened or closed.
    ///
    /// # Errors
    /// [`OpenError`] as for [`Self::open_live_stream`]; an answer for another stream id is `Server(200)`.
    pub async fn change_live_tracks<P: Serialize>(
        &self,
        handle: &LiveStreamHandle,
        profile: &P,
        max_streaming_bitrate: i64,
        audio: Option<i64>,
        subtitle: Option<i64>,
    ) -> Result<LiveStreamHandle, OpenError> {
        let started = Instant::now();
        let fail = |e: ErrorKind| open_error(e, started.elapsed());
        let s = self.require_session().map_err(fail)?;
        let CloseRef::Jellyfin {
            live_stream_id,
            media_source_id,
            play_session_id,
            ..
        } = &handle.close
        else {
            return Err(fail(ErrorKind::Cancelled));
        };
        let body = Self::json_body(&PlaybackInfoBody {
            user_id: None,
            device_profile: profile,
            max_streaming_bitrate,
            auto_open_live_stream: false,
            is_playback: Some(true),
            enable_direct_play: true,
            enable_direct_stream: true,
            enable_transcoding: true,
            audio_stream_index: audio,
            subtitle_stream_index: subtitle,
            media_source_id: Some(media_source_id.as_str()),
        })
        .map_err(fail)?;
        let q = Query::new()
            .add("userId", &s.user_id)
            .add("liveStreamId", live_stream_id);
        let req = self
            .request(
                &format!("Items/{}/PlaybackInfo", handle.channel.0),
                Method::Post,
                &q,
                Some(body),
            )
            .map_err(fail)?;
        let wire: OpenWire = self.send(timed(req, OPEN_TIMEOUT)).await.map_err(fail)?;
        let no_stream = || OpenError {
            failure: TuneFailure::Server(200),
            status: Some(200),
            elapsed: started.elapsed(),
        };
        let source = wire
            .media_sources
            .into_iter()
            .next()
            .ok_or_else(no_stream)?;
        if source.live_stream_id.as_deref() != Some(live_stream_id.as_str()) {
            return Err(no_stream());
        }
        // Nothing was opened here, so a missing address closes nothing: the stream belongs to `handle`.
        let (url, method) = self
            .live_address(&handle.channel, &source, live_stream_id, play_session_id)
            .ok_or_else(no_stream)?;
        let mut new = handle.clone();
        new.url = SecretUrl::new(url);
        new.method = method;
        if !source.media_streams.is_empty() {
            new.tracks = source.media_streams;
        }
        Ok(new)
    }

    // ---- reports and close --------------------------------------------------------------

    /// `POST Sessions/Playing`: the live stream plays (carries `LiveStreamId`). Send it once the
    /// engine started; only then is `Stopped` the way to release the stream.
    ///
    /// # Errors
    /// The failed request; a [`CloseRef`] that is not a Jellyfin one is [`ErrorKind::Cancelled`].
    pub async fn report_live_start(&self, close: &CloseRef, ticks: i64) -> Result<(), ErrorKind> {
        self.live_report("Sessions/Playing", close, ticks, false)
            .await
    }

    /// `POST Sessions/Playing/Progress` for a live stream (carries `LiveStreamId`).
    ///
    /// # Errors
    /// As [`Self::report_live_start`].
    pub async fn report_live_progress(
        &self,
        close: &CloseRef,
        ticks: i64,
        paused: bool,
    ) -> Result<(), ErrorKind> {
        self.live_report("Sessions/Playing/Progress", close, ticks, paused)
            .await
    }

    /// `POST Sessions/Playing/Stopped` for a live stream: the server stops the transcode and
    /// lets go of one consumer of the stream. **Send exactly ONE of this and
    /// [`Self::close_live_stream`] per open:** this one when `report_live_start` was
    /// acknowledged, else the close. Neither is repeated, because the server counts consumers and
    /// does not check who lets go (a second call can end another viewer's shared stream).
    /// If this call fails, the caller may stop the transcode with [`Self::stop_encoding`].
    ///
    /// # Errors
    /// As [`Self::report_live_start`]. Not retried here.
    pub async fn report_live_stopped(&self, close: &CloseRef, ticks: i64) -> Result<(), ErrorKind> {
        self.live_report("Sessions/Playing/Stopped", close, ticks, false)
            .await
    }

    /// `POST LiveStreams/Close?liveStreamId=ID` (204): lets go of one consumer of the open
    /// stream without a play report. **Send exactly ONE of this and
    /// [`Self::report_live_stopped`] per open** (this one when no `Start` was acknowledged). The
    /// server decrements a consumer count without checking the owner, so a second close can end
    /// a stream another viewer shares; therefore a failed call is returned and never repeated
    /// here. The caller (not this client) decides what a failure means.
    ///
    /// # Errors
    /// The failed request; a [`CloseRef`] that is not a Jellyfin one is [`ErrorKind::Cancelled`].
    pub async fn close_live_stream(&self, close: &CloseRef) -> Result<(), ErrorKind> {
        let CloseRef::Jellyfin { live_stream_id, .. } = close else {
            return Err(ErrorKind::Cancelled);
        };
        self.require_session()?;
        let q = Query::new().add("liveStreamId", live_stream_id);
        let req = self.request("LiveStreams/Close", Method::Post, &q, None)?;
        self.send_ignoring_body(timed(req, RELEASE_TIMEOUT)).await
    }

    /// A14: the other users' live TV sessions (`GET Sessions`). A session counts when it plays a
    /// live TV channel (`NowPlayingItem.Type == TvChannel`, or a live stream id without another
    /// item type), has a device id, and belongs to another user than the signed-in one on a
    /// device other than this one. Nothing is stopped here.
    ///
    /// # Errors
    /// The failed list request.
    pub async fn livetv_holder_candidates(
        &self,
    ) -> Result<Vec<swiftly_livetv::HolderCandidate>, ErrorKind> {
        let me = self.require_session()?;
        let list: Vec<SessionWire> = self
            .send(timed(
                self.request("Sessions", Method::Get, &Query::new(), None)?,
                RELEASE_TIMEOUT,
            ))
            .await?;
        let own_device = &self.config.device_id;
        Ok(list
            .into_iter()
            .filter(|s| {
                let kind = s
                    .now_playing_item
                    .as_ref()
                    .and_then(|i| i.item_type.as_deref());
                let stream = s
                    .play_state
                    .as_ref()
                    .and_then(|p| p.live_stream_id.as_deref())
                    .is_some_and(|id| !id.is_empty());
                let live = kind == Some("TvChannel") || (stream && kind.is_none());
                let device = s.device_id.as_deref().filter(|d| !d.is_empty());
                live && device.is_some_and(|d| d != own_device.as_str())
                    && s.user_id.as_deref() != Some(me.user_id.as_str())
                    && !s.id.is_empty()
            })
            .map(|s| swiftly_livetv::HolderCandidate {
                session_id: s.id,
                user: s.user_name.filter(|n| !n.is_empty()),
                device: s.device_name.filter(|n| !n.is_empty()),
                channel: s
                    .now_playing_item
                    .and_then(|i| i.name)
                    .filter(|n| !n.is_empty()),
            })
            .collect())
    }

    /// A14: `POST Sessions/{id}/Playing/Stop` for exactly this session. Only an administrator
    /// may stop another user's session; the caller checks that first.
    ///
    /// # Errors
    /// The failed request.
    pub async fn livetv_end_session(&self, session_id: &str) -> Result<(), ErrorKind> {
        self.require_session()?;
        let req = self.request(
            &format!("Sessions/{session_id}/Playing/Stop"),
            Method::Post,
            &Query::new(),
            None,
        )?;
        self.send_ignoring_body(timed(req, RELEASE_TIMEOUT)).await
    }

    async fn live_report(
        &self,
        path: &str,
        close: &CloseRef,
        ticks: i64,
        paused: bool,
    ) -> Result<(), ErrorKind> {
        let CloseRef::Jellyfin {
            item_id,
            live_stream_id,
            play_session_id,
            media_source_id,
        } = close
        else {
            return Err(ErrorKind::Cancelled);
        };
        self.require_session()?;
        let plan = ReportPlan {
            play_session_id: Some(play_session_id.clone()),
            media_source_id: Some(media_source_id.clone()),
            method: PlayMethod::Transcode,
        };
        let body = Self::json_body(&live_report_body(
            item_id,
            &plan,
            live_stream_id,
            ticks,
            paused,
        ))?;
        let req = self.request(path, Method::Post, &Query::new(), Some(body))?;
        self.send_ignoring_body(timed(req, RELEASE_TIMEOUT)).await
    }
}

/// True when the url's path ends in a streaming manifest extension (a query string does not hide it).
fn is_manifest_path(path: &str) -> bool {
    let end = path.find(['?', '#']).unwrap_or(path.len());
    let path = path[..end].to_ascii_lowercase();
    [".m3u8", ".m3u", ".mpd"].iter().any(|e| path.ends_with(e))
}
