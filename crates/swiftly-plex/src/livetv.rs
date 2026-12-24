//! Live TV on a Plex Media Server: DVR and tuner info, channels, the guide grid, the airings on
//! now, tune and stop. Plain client methods that return `swiftly-livetv` types; the provider trait
//! is implemented later, in the view-model crate, over these calls.
//!
//! The calls and shapes come from captures of a local server with an HDHomeRun emulator
//! (`captures/plex` 03, 04, 08, 10, 14, 15, 20, 22, 26 of the Live TV notes).
//!
//! * The grid is global: one request returns the airings of **all** channels, so a caller fetches
//!   each time window once ([`GUIDE_SCOPE`]), never once per channel page.
//! * A token only ever appears inside [`SecretUrl`], whose `Debug` prints `<url>`.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelNumber, CloseRef, GuideFailure, GuideScope, ImageRef,
    LiveStreamHandle, LogoFallback, PlayMethod, Program, ProgramId, ProgramKind, SecretUrl,
    SeekInfo, TuneFailure, TuneRef, TunerInfo, UtcMs,
};
use swiftly_net::{ErrorKind, HttpTransport, Method, url_error};

use crate::client::PlexClient;
use crate::identity::PlexError;
use crate::loose;
use crate::playback::PlexPlayback;
use crate::wire::PlexStream;

/// The Plex grid answers for every channel at once.
pub const GUIDE_SCOPE: GuideScope = GuideScope::Global;

/// Airings asked for per grid page; the server's `totalSize` decides whether there is another.
pub const GRID_PAGE_SIZE: i64 = 500;

/// Time one guide or setup call may take.
pub const GUIDE_TIMEOUT: Duration = Duration::from_secs(15);

/// Time the grid call may take (it is the largest answer).
pub const GRID_TIMEOUT: Duration = Duration::from_secs(20);

/// Time a tune may take. A source that is down keeps the server waiting for minutes.
pub const TUNE_TIMEOUT: Duration = Duration::from_secs(15);

/// Time the stop call may take.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// A tune right after a stop can fail once because the tuner is not free yet (measured: 50 ms
/// was too early). The caller waits about this long and tunes once more, see
/// [`retry_after_stop_applies`].
pub const RETRY_AFTER_STOP_DELAY: Duration = Duration::from_millis(500);

/// What the first DVR of the server says: where its guide lives and how many tuners it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlexLiveTv {
    /// DVR key, part of the tune path.
    pub dvr_key: String,
    /// Media provider of the guide (`tv.plex.providers.epg.xmltv:<key>`), read from the DVR and
    /// never built.
    pub provider: String,
    /// Lineup the channel list is asked for.
    pub lineup: String,
    /// Uuid of the first tuner device.
    pub device_uuid: String,
    /// Tuners summed over the DVR's devices; `None` if the DVR names no device.
    pub tuner: TunerInfo,
    /// Channel keys the user enabled on the device; `None` if the DVR does not say.
    pub enabled_channels: Option<Vec<String>>,
}

impl PlexLiveTv {
    /// The shape every server family answers availability with. The guide runs as far as the
    /// lineup supplies data; three days ahead is what XMLTV lineups gave, the caller trims empty days.
    pub fn availability(&self, now: UtcMs) -> Availability {
        Availability {
            enabled: true,
            tuner: self.tuner,
            guide_days: (now, now.saturating_add(3 * 24 * 3_600_000)),
        }
    }
}

/// The airings of one guide window and what the grid says about the channels in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridWindow {
    /// Airings of every channel that has data in the window, in the server's order.
    pub programs: Vec<Program>,
    /// Channel name per channel, from `channelTitle` with the leading number removed.
    pub channel_titles: HashMap<ChannelId, String>,
}

/// How a stop call ended. Whether Plex accepts a second stop for the same session is not proven,
/// so the client never sends one by itself; the caller decides on `Failed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlexCloseOutcome {
    /// The server stopped the session.
    Stopped,
    /// The server does not know the session (already gone).
    Gone,
    /// The call did not get an answer or the answer was an error.
    Failed,
}

/// Plex answers a tune with "could not tune" when the tuner is not free yet or the source does
/// not deliver; the caller stops, waits [`RETRY_AFTER_STOP_DELAY`] and tunes once more.
pub fn retry_after_stop_applies(failure: &TuneFailure) -> bool {
    matches!(failure, TuneFailure::SourceDown)
}

/// Fills channel names the epg list did not have (a channel's name is then its number) with the
/// name the grid printed; a real name is never replaced.
pub fn apply_grid_names(channels: &mut [Channel], titles: &HashMap<ChannelId, String>) {
    for channel in channels {
        if (channel.name.is_empty() || channel.name == channel.number.text)
            && let Some(name) = titles.get(&channel.id).filter(|n| !n.is_empty())
        {
            channel.name.clone_from(name);
            channel.fallback = LogoFallback::from_name(name);
        }
    }
}

fn guide_failure(error: PlexError) -> GuideFailure {
    match error {
        PlexError::Request(kind) => match kind {
            ErrorKind::Decoding(_) => GuideFailure::Unreadable,
            ErrorKind::NotAuthenticated | ErrorKind::Http { status: 401, .. } => {
                GuideFailure::SessionExpired
            }
            ErrorKind::InvalidServerUrl
            | ErrorKind::Network { .. }
            | ErrorKind::Certificate(_)
            | ErrorKind::Transport(_)
            | ErrorKind::Cancelled => GuideFailure::Offline,
            _ => GuideFailure::Server,
        },
        PlexError::ServerUnreachable | PlexError::WrongServer => GuideFailure::Offline,
        _ => GuideFailure::Server,
    }
}

fn tune_failure(error: PlexError) -> TuneFailure {
    let PlexError::Request(kind) = error else {
        return TuneFailure::Offline;
    };
    match kind {
        ErrorKind::NotAuthenticated | ErrorKind::Http { status: 401, .. } => {
            TuneFailure::SessionExpired
        }
        ErrorKind::Http { status: 403, .. } => TuneFailure::Denied,
        ErrorKind::Http { status: 404, .. } => TuneFailure::NotFound,
        ErrorKind::Http { status, .. } => TuneFailure::Server(status),
        ErrorKind::Network { code } if code == url_error::TIMED_OUT => TuneFailure::Timeout,
        ErrorKind::Network { .. }
        | ErrorKind::InvalidServerUrl
        | ErrorKind::Certificate(_)
        | ErrorKind::Transport(_)
        | ErrorKind::Cancelled => TuneFailure::Offline,
        ErrorKind::Decoding(_) => TuneFailure::Server(200),
        _ => TuneFailure::Server(0),
    }
}

fn container(root: &Value) -> Option<&Value> {
    root.get("MediaContainer")
}

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text(v: &Value, key: &str) -> Option<String> {
    loose::string(v, key).filter(|s| !s.trim().is_empty())
}

/// Seconds to milliseconds.
fn ms(seconds: i64) -> UtcMs {
    seconds.saturating_mul(1000)
}

/// 720 lines or more, or a resolution the server names `hd`, `720`, `1080`, `4k`.
fn is_hd(media: &Value) -> bool {
    let lines = loose::int(media, "height").is_some_and(|h| h >= 720);
    let named = text(media, "videoResolution").is_some_and(|r| {
        let r = r.to_lowercase();
        r == "hd"
            || r == "4k"
            || r.trim_end_matches('p')
                .parse::<i64>()
                .is_ok_and(|n| n >= 720)
    });
    lines || named
}

/// One airing of the grid, the on-now hub or the detail answer. `None` without a channel, a
/// rating key or a usable time range (G-3).
fn program_of(item: &Value, with_image: bool) -> Option<Program> {
    let media = array(item, "Media").first()?;
    let channel = text(media, "channelIdentifier")?;
    let begins = loose::int(media, "beginsAt")?;
    let ends = loose::int(media, "endsAt")?;
    let rating_key = text(item, "ratingKey")?;
    let title = text(item, "title").unwrap_or_default();
    let show = text(item, "grandparentTitle");
    // l10n:keep (Plex field name)
    let genres: Vec<String> = array(item, "Genre")
        .iter()
        .filter_map(|g| text(g, "tag"))
        .collect();
    let has_genre = |needle: &str| genres.iter().any(|g| g.to_lowercase().contains(needle));
    let kind = if has_genre("news") {
        ProgramKind::News
    } else if has_genre("sport") {
        ProgramKind::Sports
    } else if has_genre("kids") || has_genre("children") {
        ProgramKind::Kids
    } else {
        match item.get("type").and_then(Value::as_str) {
            Some("episode") => ProgramKind::Series,
            Some("movie") => ProgramKind::Movie,
            _ => ProgramKind::Other,
        }
    };
    let (title, episode_title) = match show {
        Some(show) => (show, Some(title).filter(|t| !t.is_empty())),
        None => (title, None),
    };
    let program = Program {
        id: ProgramId(format!("{rating_key}@{begins}")),
        channel: ChannelId(channel),
        start: ms(begins),
        end: ms(ends),
        title,
        episode_title,
        overview: text(item, "summary"),
        season: loose::int(item, "parentIndex").and_then(|n| i32::try_from(n).ok()),
        episode: loose::int(item, "index").and_then(|n| i32::try_from(n).ok()),
        kind,
        is_premiere: loose::boolean(media, "premiere").unwrap_or(false),
        is_live: false,
        is_repeat: false,
        is_hd: is_hd(media),
        rating: text(item, "contentRating"),
        genres,
        image: with_image
            .then(|| {
                text(item, "thumb")
                    .or_else(|| text(item, "art"))
                    .map(|path| ImageRef { path, tag: None })
            })
            .flatten(),
    };
    program.is_valid().then_some(program)
}

/// The channel name a grid item prints (`"101 Swiftly One"`) without the number in front.
fn grid_channel_title(media: &Value) -> Option<(ChannelId, String)> {
    let id = text(media, "channelIdentifier")?;
    let full = text(media, "channelTitle").or_else(|| text(media, "channelCallSign"))?;
    let name = match text(media, "channelVcn") {
        Some(vcn) => full
            .strip_prefix(&vcn)
            .map(str::trim_start)
            .filter(|rest| !rest.is_empty() && rest.len() < full.len())
            .unwrap_or(&full),
        None => &full,
    };
    Some((ChannelId(id), name.to_owned()))
}

impl<T: HttpTransport + 'static> PlexClient<T> {
    /// `GET <path>` read as JSON, through the client's address handling.
    async fn live_get(
        &self,
        path: &str,
        query: &[(String, String)],
        page: Option<(i64, i64)>,
        timeout: Duration,
    ) -> Result<Value, PlexError> {
        let body = self
            .fetch(|| {
                let mut request = self.request(
                    Method::Get,
                    path,
                    query,
                    page.map(|p| p.0),
                    page.map(|p| p.1),
                )?;
                request.timeout = Some(timeout);
                Ok(request)
            })
            .await?;
        serde_json::from_slice(&body).map_err(|e| ErrorKind::Decoding(e.to_string()).into())
    }

    /// Does the server have Live TV, and where: `GET /livetv/dvrs`. The first DVR with a guide
    /// provider counts. `tuners` is a string on the wire (`"1"`); text or number, and anything
    /// unreadable is 0.
    ///
    /// # Errors
    /// [`GuideFailure::NoLiveTv`] without a DVR (an empty list or a 404).
    pub async fn live_tv(&self) -> Result<PlexLiveTv, GuideFailure> {
        let root = self
            .live_get("/livetv/dvrs", &[], None, GUIDE_TIMEOUT)
            .await
            .map_err(|e| match e {
                PlexError::Request(ErrorKind::Http { status: 404, .. }) => GuideFailure::NoLiveTv,
                other => guide_failure(other),
            })?;
        let dvrs = container(&root).map_or(&[][..], |c| array(c, "Dvr"));
        let dvr = dvrs
            .iter()
            .find(|d| text(d, "epgIdentifier").is_some() && text(d, "key").is_some())
            .ok_or(GuideFailure::NoLiveTv)?;
        let devices = array(dvr, "Device");
        let tuners: u32 = devices
            .iter()
            .map(|d| {
                loose::int(d, "tuners")
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0)
            })
            .fold(0, u32::saturating_add);
        let mappings: Vec<&Value> = devices
            .iter()
            .flat_map(|d| array(d, "ChannelMapping"))
            .collect();
        Ok(PlexLiveTv {
            dvr_key: text(dvr, "key").unwrap_or_default(),
            provider: text(dvr, "epgIdentifier").unwrap_or_default(),
            lineup: text(dvr, "lineup").unwrap_or_default(),
            device_uuid: devices
                .first()
                .and_then(|d| text(d, "uuid"))
                .unwrap_or_default(),
            tuner: TunerInfo {
                count: (!devices.is_empty()).then_some(tuners),
                busy_known: false,
            },
            enabled_channels: (!mappings.is_empty()).then(|| {
                mappings
                    .iter()
                    .filter(|m| loose::boolean(m, "enabled").unwrap_or(true))
                    .filter_map(|m| text(m, "channelKey"))
                    .collect()
            }),
        })
    }

    /// The channels: the device's channel map (what can be tuned) joined with the lineup's
    /// names. Two calls, no paging on the server; the caller pages locally. Number =
    /// `channelVcn`, else the device number; name = title, else call sign, else the device
    /// number (see [`apply_grid_names`] for the grid as a last source).
    ///
    /// # Errors
    /// A [`GuideFailure`] if either call fails.
    pub async fn live_channels(&self, tv: &PlexLiveTv) -> Result<Vec<Channel>, GuideFailure> {
        let lineup = ("lineup".to_string(), tv.lineup.clone());
        let named = self
            .live_get(
                "/livetv/epg/channels",
                std::slice::from_ref(&lineup),
                None,
                GUIDE_TIMEOUT,
            )
            .await
            .map_err(guide_failure)?;
        let map = self
            .live_get(
                "/livetv/epg/channelmap",
                &[("device".to_string(), tv.device_uuid.clone()), lineup],
                None,
                GUIDE_TIMEOUT,
            )
            .await
            .map_err(guide_failure)?;
        // A guide provider that does not answer makes the server reply 200 with `size` 0 and a
        // negative `status` ("Error communicating with provider"): a failed list, not an empty one.
        if [&named, &map].iter().any(|v| {
            container(v)
                .and_then(|c| loose::int(c, "status"))
                .is_some_and(|s| s < 0)
        }) {
            return Err(GuideFailure::Server);
        }
        let names: HashMap<String, &Value> = container(&named)
            .map_or(&[][..], |c| array(c, "Channel"))
            .iter()
            .filter_map(|c| Some((text(c, "key")?, c)))
            .collect();
        let channels = container(&map)
            .map_or(&[][..], |c| array(c, "ChannelMapping"))
            .iter()
            .filter_map(|m| {
                let key = text(m, "channelKey")?;
                if tv
                    .enabled_channels
                    .as_ref()
                    .is_some_and(|k| !k.contains(&key))
                {
                    return None;
                }
                let device_number = text(m, "deviceIdentifier").unwrap_or_else(|| key.clone());
                let info = names.get(&key);
                let number = info
                    .and_then(|c| text(c, "channelVcn"))
                    .unwrap_or_else(|| device_number.clone());
                let name = info
                    .and_then(|c| text(c, "title").or_else(|| text(c, "callSign")))
                    .unwrap_or_else(|| device_number.clone());
                let mut channel = Channel::new(
                    &key,
                    &number,
                    &name,
                    TuneRef::Plex {
                        dvr_key: tv.dvr_key.clone(),
                        channel_key: key.clone(),
                    },
                );
                channel.number = ChannelNumber::parse(&number);
                channel.favourite = loose::boolean(m, "favorite").unwrap_or(false);
                channel.logo = info
                    .and_then(|c| text(c, "thumb"))
                    .map(|path| ImageRef { path, tag: None });
                Some(channel)
            })
            .collect();
        Ok(channels)
    }

    /// The guide for one time window, all channels: `GET /{provider}/grid` with
    /// `beginsAt<=to&endsAt>=from`, paged by the server's `totalSize`. Call it once per window
    /// ([`GUIDE_SCOPE`]); channels without data in the window are simply absent.
    ///
    /// # Errors
    /// A [`GuideFailure`] if any page fails.
    pub async fn live_grid(
        &self,
        tv: &PlexLiveTv,
        from: UtcMs,
        to: UtcMs,
    ) -> Result<GridWindow, GuideFailure> {
        let path = format!("/{}/grid", tv.provider);
        let query = vec![
            ("type".to_string(), "1,4".to_string()),
            ("sort".to_string(), "beginsAt".to_string()),
            (
                "beginsAt<".to_string(),
                to.div_euclid(1000)
                    .saturating_add(i64::from(to.rem_euclid(1000) > 0))
                    .to_string(),
            ),
            ("endsAt>".to_string(), from.div_euclid(1000).to_string()),
        ];
        let mut window = GridWindow {
            programs: Vec::new(),
            channel_titles: HashMap::new(),
        };
        let mut start = 0;
        for _ in 0..200 {
            let root = self
                .live_get(&path, &query, Some((start, GRID_PAGE_SIZE)), GRID_TIMEOUT)
                .await
                .map_err(guide_failure)?;
            let Some(page) = container(&root) else {
                return Err(GuideFailure::Unreadable);
            };
            let items = array(page, "Metadata");
            for item in items {
                if let Some(program) = program_of(item, false) {
                    window.programs.push(program);
                }
                if let Some((id, name)) = array(item, "Media").first().and_then(grid_channel_title)
                {
                    window.channel_titles.entry(id).or_insert(name);
                }
            }
            let next = start + i64::try_from(items.len()).unwrap_or(0);
            let total = loose::int(page, "totalSize");
            if items.is_empty() || total.is_none_or(|t| next >= t) {
                break;
            }
            start = next;
        }
        Ok(window)
    }

    /// What is on now across the channels: `GET /{provider}/hubs/onnow/all`, at most `limit`.
    ///
    /// # Errors
    /// A [`GuideFailure`] if the call fails.
    pub async fn live_on_now(
        &self,
        tv: &PlexLiveTv,
        limit: u32,
    ) -> Result<Vec<Program>, GuideFailure> {
        let path = format!("/{}/hubs/onnow/all", tv.provider);
        let root = self
            .live_get(&path, &[], None, GUIDE_TIMEOUT)
            .await
            .map_err(guide_failure)?;
        let page = container(&root).ok_or(GuideFailure::Unreadable)?;
        Ok(array(page, "Metadata")
            .iter()
            .filter_map(|item| program_of(item, false))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect())
    }

    /// One airing with its picture: `GET /{provider}/metadata/{ratingKey}` (the program id is
    /// `ratingKey@beginsAt`). The shape is the grid item's; there is no capture of this route yet.
    ///
    /// # Errors
    /// A [`GuideFailure`] if the call fails or the answer holds no airing.
    pub async fn live_program_detail(
        &self,
        tv: &PlexLiveTv,
        id: &ProgramId,
    ) -> Result<Program, GuideFailure> {
        let rating_key = id.0.rsplit_once('@').map_or(id.0.as_str(), |(key, _)| key);
        let path = format!("/{}/metadata/{rating_key}", tv.provider);
        let root = self
            .live_get(&path, &[], None, GUIDE_TIMEOUT)
            .await
            .map_err(guide_failure)?;
        container(&root)
            .and_then(|c| array(c, "Metadata").first())
            .and_then(|item| program_of(item, true))
            .ok_or(GuideFailure::Unreadable)
    }

    /// Tunes a channel: `POST /livetv/dvrs/{dvr}/channels/{channel}/tune` with the player's own
    /// session id, 15 s, sent once. The handle's address is the growing HLS playlist with the
    /// token inside a [`SecretUrl`]; its `close` is what [`Self::live_close`] needs.
    ///
    /// # Errors
    /// A [`TuneFailure`]: a conflict (tuner in use) is `TunerBusy`; "could not tune" is
    /// `SourceDown` (see [`retry_after_stop_applies`]); no operation is `NotFound`.
    pub async fn live_open(
        &self,
        tune: &TuneRef,
        generation: u64,
        session_id: &str,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        let TuneRef::Plex {
            dvr_key,
            channel_key,
        } = tune
        else {
            return Err(TuneFailure::NotFound);
        };
        let path = format!(
            "/livetv/dvrs/{}/channels/{}/tune",
            PlexPlayback::escape(dvr_key),
            PlexPlayback::escape(channel_key)
        );
        self.settle_route().await.map_err(tune_failure)?;
        let mut request = self
            .request(Method::Post, &path, &[], None, None)
            .map_err(tune_failure)?;
        request.timeout = Some(TUNE_TIMEOUT);
        request.set_header("X-Plex-Session-Identifier", session_id);
        let body = self.fetch_once(request).await.map_err(tune_failure)?;
        let root: Value = serde_json::from_slice(&body).map_err(|_| TuneFailure::Server(200))?;
        let page = container(&root).ok_or(TuneFailure::Server(200))?;
        if loose::int(page, "status") == Some(-1) {
            return Err(TuneFailure::SourceDown);
        }
        let operation = array(page, "MediaSubscription")
            .first()
            .and_then(|s| array(s, "MediaGrabOperation").first())
            .ok_or(TuneFailure::NotFound)?;
        if text(operation, "status").as_deref() == Some("error") {
            return Err(match operation.get("Conflicts") {
                Some(conflicts) => TuneFailure::TunerBusy {
                    // The adapter knows whether the signed-in user is an admin.
                    can_end: false,
                    holder: array(conflicts, "MediaGrabOperation")
                        .first()
                        .and_then(|o| o.get("Metadata"))
                        .and_then(|m| text(m, "grandparentTitle").or_else(|| text(m, "title"))),
                },
                None => TuneFailure::SourceDown,
            });
        }
        let media = operation
            .get("Metadata")
            .and_then(|m| array(m, "Media").first())
            .ok_or(TuneFailure::Server(200))?;
        let part = array(media, "Part")
            .first()
            .ok_or(TuneFailure::Server(200))?;
        let key = text(part, "key").ok_or(TuneFailure::Server(200))?;
        let uuid = text(media, "uuid").ok_or(TuneFailure::Server(200))?;
        let base = self.base_url();
        let glue = if key.contains('?') { '&' } else { '?' };
        let url = format!(
            "{}{key}{glue}X-Plex-Token={}",
            base.as_str().trim_end_matches('/'),
            PlexPlayback::escape(&self.access_token())
        );
        Ok(LiveStreamHandle {
            channel: ChannelId(channel_key.clone()),
            generation,
            close: CloseRef::Plex {
                transcode_uuid: uuid,
                session_id: session_id.to_owned(),
            },
            url: SecretUrl::new(url),
            container: text(media, "container").or_else(|| text(part, "container")),
            seekable: SeekInfo::SinceTuneIn,
            method: PlayMethod::from_plex_decisions(
                operation
                    .get("Metadata")
                    .and_then(|m| m.get("TranscodeSession"))
                    .and_then(|t| t.get("videoDecision"))
                    .and_then(Value::as_str),
                operation
                    .get("Metadata")
                    .and_then(|m| m.get("TranscodeSession"))
                    .and_then(|t| t.get("audioDecision"))
                    .and_then(Value::as_str),
            ),
            tracks: array(part, "Stream")
                .iter()
                .filter_map(PlexStream::parse)
                .map(|s| self.mapper.stream(&s))
                .collect(),
        })
    }

    /// Stops a live session: `GET /video/:/transcode/universal/stop?session=<uuid>`, 10 s, sent
    /// once. One open is one close; whether a second stop is harmless is not proven, so a
    /// `Failed` outcome is for the caller to judge.
    pub async fn live_close(&self, close: &CloseRef) -> PlexCloseOutcome {
        let CloseRef::Plex { transcode_uuid, .. } = close else {
            return PlexCloseOutcome::Failed;
        };
        let query = [("session".to_string(), transcode_uuid.clone())];
        let Ok(mut request) = self.request(
            Method::Get,
            "/video/:/transcode/universal/stop",
            &query,
            None,
            None,
        ) else {
            return PlexCloseOutcome::Failed;
        };
        request.timeout = Some(STOP_TIMEOUT);
        match self.fetch_once(request).await {
            Ok(_) => PlexCloseOutcome::Stopped,
            Err(PlexError::Request(ErrorKind::Http { status: 404, .. })) => PlexCloseOutcome::Gone,
            Err(_) => PlexCloseOutcome::Failed,
        }
    }

    /// A14 [verify against a Plex Pass server: the capture server has no `/status/sessions`
    /// answer]: the live sessions of other accounts (`GET /status/sessions`): `live` set, a
    /// player id that is not this client, and a user other than `own_user_id`.
    ///
    /// # Errors
    /// The failed list request.
    pub async fn live_holder_candidates(
        &self,
        own_user_id: Option<&str>,
    ) -> Result<Vec<swiftly_livetv::HolderCandidate>, PlexError> {
        self.settle_route().await?;
        let mut list = self.request(Method::Get, "/status/sessions", &[], None, None)?;
        list.timeout = Some(STOP_TIMEOUT);
        let body = self.fetch_once(list).await?;
        let root: Value = serde_json::from_slice(&body)
            .map_err(|_| PlexError::Request(ErrorKind::Decoding("status sessions".to_owned())))?;
        let own = &self.identity.client_id;
        Ok(container(&root)
            .map(|c| array(c, "Metadata"))
            .unwrap_or_default()
            .iter()
            .filter_map(|m| {
                if !loose::boolean(m, "live").unwrap_or(false) {
                    return None;
                }
                let player = m.get("Player")?; // l10n:keep (Jellyfin/Plex protocol value)
                let machine = text(player, "machineIdentifier")?;
                let user = m.get("User");
                let user_id = user.and_then(|u| text(u, "id"));
                if &machine == own || (own_user_id.is_some() && user_id.as_deref() == own_user_id) {
                    return None;
                }
                Some(swiftly_livetv::HolderCandidate {
                    session_id: m.get("Session").and_then(|s| text(s, "id"))?,
                    user: user.and_then(|u| text(u, "title")),
                    device: text(player, "title"),
                    channel: text(m, "grandparentTitle").or_else(|| text(m, "title")),
                })
            })
            .collect())
    }

    /// A14 [verify]: `GET /status/sessions/terminate?sessionId=&reason=` for exactly this
    /// session. The server answers an error without Plex Pass or for a non-owner.
    ///
    /// # Errors
    /// The failed request; the caller maps an HTTP 4xx to "not on this server".
    pub async fn live_end_session(&self, session_id: &str) -> Result<(), PlexError> {
        let query = [
            ("sessionId".to_string(), session_id.to_owned()),
            (
                "reason".to_string(),
                "The tuner is needed for another channel.".to_string(),
            ),
        ];
        self.settle_route().await?;
        let mut stop = self.request(
            Method::Get,
            "/status/sessions/terminate",
            &query,
            None,
            None,
        )?;
        stop.timeout = Some(STOP_TIMEOUT);
        self.fetch_once(stop).await.map(|_| ())
    }
}
