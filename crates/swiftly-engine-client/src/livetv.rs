//! Live TV over the Engine's own v1 API (`/swiftly/v1/livetv/...`): the typed calls, and the same
//! shapes the Jellyfin and Plex clients hand to the core (`swiftly-livetv`).
//!
//! The server already applies its rules (duplicates collapsed, groups, per-person favourites,
//! age limits), so nothing of that is redone here:
//!
//! * a channel id is stable; an alternate's id is never shown, the plan picks the stream;
//! * the guide is global (one window answers every channel, paged by channels);
//! * a tune is a plan (`POST /livetv/plan`), a stop is `DELETE /livetv/streams/{id}`.

use std::time::Duration;

use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelNumber, CloseRef, FavOrigin, GuideFailure, ImageRef,
    LiveStreamHandle, LogoFallback, PlayMethod, Program, ProgramId, ProgramKind, SecretUrl,
    SeekInfo, TuneFailure, TuneRef, TunerInfo, UtcMs,
};
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method, url_error};
use swiftly_proto::livetv as wire;
use swiftly_proto::v1::Id;

use crate::client::EngineClient;
use crate::error::EngineError;

/// Time one list, guide or favourite call may take.
pub const GUIDE_TIMEOUT: Duration = Duration::from_secs(15);

/// Time a tune may take (the server may have to look at several streams of the channel).
pub const TUNE_TIMEOUT: Duration = Duration::from_secs(15);

/// Time the stop call may take.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// Channels asked for per list page (the server's maximum).
pub const CHANNEL_PAGE: u32 = 500;

/// Channels asked for per guide page (the server's maximum).
pub const GUIDE_PAGE: u32 = 100;

/// The longest window one guide call answers (48 hours).
pub const GUIDE_WINDOW_MS: i64 = 48 * 3_600_000;

/// Most pages one walk takes (a guard against a server that never says it is done).
const MAX_PAGES: u32 = 200;

/// Which channels a list call asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveChannelsQuery {
    /// A group name from [`wire::LiveGroup`].
    pub group: Option<String>,
    /// Only the person's favourites.
    pub favorite: bool,
    /// Text search in the name.
    pub q: Option<String>,
    /// Leave `now` and `next` out.
    pub without_now: bool,
    /// Channels per page (server default 100, max 500).
    pub limit: Option<u32>,
    /// The `nextCursor` of the previous page.
    pub cursor: Option<String>,
}

/// One guide window: from, to (ms), the page size and the cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveGuideQuery {
    /// Start of the window; the server's default is now.
    pub from_ms: Option<i64>,
    /// End of the window; at most 48 h after `from`.
    pub to_ms: Option<i64>,
    /// Only one group.
    pub group: Option<String>,
    /// Only favourites.
    pub favorite: bool,
    /// Channels per page (default 20, max 100).
    pub limit: Option<u32>,
    /// The `nextCursor` of the previous page.
    pub cursor: Option<String>,
}

fn pairs(items: Vec<(&'static str, Option<String>)>) -> Vec<(&'static str, String)> {
    items
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k, v)))
        .collect()
}

fn timed(mut req: HttpRequest, timeout: Duration) -> HttpRequest {
    req.timeout = Some(timeout);
    req
}

impl<T: HttpTransport> EngineClient<T> {
    /// `GET /livetv`: show the tab only when `enabled`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_info(&self) -> Result<wire::LiveInfo, EngineError> {
        let req = timed(
            self.request(Method::Get, "livetv", &[], None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `GET /livetv/channels`: one page.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_channels(
        &self,
        q: &LiveChannelsQuery,
    ) -> Result<wire::LiveChannelPage, EngineError> {
        let query = pairs(vec![
            ("group", q.group.clone()),
            ("favorite", q.favorite.then(|| "true".to_owned())),
            ("q", q.q.clone()),
            ("now", q.without_now.then(|| "false".to_owned())),
            ("limit", q.limit.map(|n| n.to_string())),
            ("cursor", q.cursor.clone()),
        ]);
        let req = timed(
            self.request(Method::Get, "livetv/channels", &query, None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `GET /livetv/channels/{id}`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_channel(&self, id: &str) -> Result<wire::LiveChannel, EngineError> {
        let path = format!("livetv/channels/{id}");
        let req = timed(
            self.request(Method::Get, &path, &[], None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `PUT` / `DELETE /livetv/channels/{id}/favorite`: the channel with its new `favorite`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_set_favorite(
        &self,
        id: &str,
        on: bool,
    ) -> Result<wire::LiveChannel, EngineError> {
        let method = if on { Method::Put } else { Method::Delete };
        let path = format!("livetv/channels/{id}/favorite");
        let req = timed(self.request(method, &path, &[], None, true)?, GUIDE_TIMEOUT);
        self.call(req).await
    }

    /// `GET /livetv/groups`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_groups(&self) -> Result<wire::LiveGroupList, EngineError> {
        let req = timed(
            self.request(Method::Get, "livetv/groups", &[], None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `GET /livetv/guide`: one window, one page of channels.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_guide(&self, q: &LiveGuideQuery) -> Result<wire::LiveGuidePage, EngineError> {
        let query = pairs(vec![
            ("from", q.from_ms.map(|n| n.to_string())),
            ("to", q.to_ms.map(|n| n.to_string())),
            ("group", q.group.clone()),
            ("favorite", q.favorite.then(|| "true".to_owned())),
            ("limit", q.limit.map(|n| n.to_string())),
            ("cursor", q.cursor.clone()),
        ]);
        let req = timed(
            self.request(Method::Get, "livetv/guide", &query, None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `GET /livetv/programs/{id}`.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_program(&self, id: &str) -> Result<wire::LiveProgramDetail, EngineError> {
        let path = format!("livetv/programs/{id}");
        let req = timed(
            self.request(Method::Get, &path, &[], None, true)?,
            GUIDE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `POST /livetv/plan`: where to play a channel.
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_plan(
        &self,
        request: &wire::LivePlanRequest,
    ) -> Result<wire::LivePlan, EngineError> {
        let body = serde_json::to_vec(request).map_err(|e| EngineError::Decode(e.to_string()))?;
        let req = timed(
            self.request(Method::Post, "livetv/plan", &[], Some(body), true)?,
            TUNE_TIMEOUT,
        );
        self.call(req).await
    }

    /// `DELETE /livetv/streams/{streamId}`: releases the stream (204).
    ///
    /// # Errors
    /// See [`EngineError`].
    pub async fn live_close_stream(&self, stream_id: &str) -> Result<(), EngineError> {
        let path = format!("livetv/streams/{stream_id}");
        let req = timed(
            self.request(Method::Delete, &path, &[], None, true)?,
            STOP_TIMEOUT,
        );
        self.call_unit(req).await
    }

    // ---- the same calls in the core's shapes -----------------------------------------------

    /// Whether Live TV is on for this person, and what the guide covers.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the call.
    pub async fn live_availability(&self, now: UtcMs) -> Result<Availability, GuideFailure> {
        let info = self.live_info().await.map_err(guide_failure)?;
        Ok(availability(&info, now))
    }

    /// Every channel, in the server's order, the pages walked to the end.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the first failing page.
    pub async fn live_all_channels(&self) -> Result<Vec<Channel>, GuideFailure> {
        let mut out = Vec::new();
        let mut cursor = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .live_channels(&LiveChannelsQuery {
                    limit: Some(CHANNEL_PAGE),
                    cursor: cursor.clone(),
                    ..LiveChannelsQuery::default()
                })
                .await
                .map_err(guide_failure)?;
            out.extend(page.items.iter().map(channel));
            match page.next_cursor {
                Some(next) if !page.items.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        Ok(out)
    }

    /// The airings of `[from, to)` for every channel (the Engine's guide is global; it answers
    /// windows of at most 48 h, longer ones are asked in parts).
    ///
    /// # Errors
    /// The [`GuideFailure`] of the first failing page.
    pub async fn live_grid(&self, from: UtcMs, to: UtcMs) -> Result<Vec<Program>, GuideFailure> {
        let mut out: Vec<Program> = Vec::new();
        let mut start = from;
        while start < to {
            let end = to.min(start.saturating_add(GUIDE_WINDOW_MS));
            let mut cursor = None;
            for _ in 0..MAX_PAGES {
                let page = self
                    .live_guide(&LiveGuideQuery {
                        from_ms: Some(start),
                        to_ms: Some(end),
                        limit: Some(GUIDE_PAGE),
                        cursor: cursor.clone(),
                        ..LiveGuideQuery::default()
                    })
                    .await
                    .map_err(guide_failure)?;
                for row in &page.rows {
                    out.extend(row.programs.iter().filter_map(program));
                }
                match page.next_cursor {
                    Some(next) if !page.rows.is_empty() => cursor = Some(next),
                    _ => break,
                }
            }
            start = end;
        }
        // A programme that crosses two parts comes back from both.
        let mut seen = std::collections::HashSet::new();
        out.retain(|p| seen.insert(p.id.clone()));
        Ok(out)
    }

    /// One programme with its overview.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the call; an unusable time range is `Unreadable`.
    pub async fn live_program_detail(&self, id: &ProgramId) -> Result<Program, GuideFailure> {
        let detail = self.live_program(&id.0).await.map_err(guide_failure)?;
        program(&detail.program).ok_or(GuideFailure::Unreadable)
    }

    /// What is on air now, up to `limit` programmes, in the channel order.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the first failing page.
    pub async fn live_on_now(&self, limit: u32) -> Result<Vec<Program>, GuideFailure> {
        let mut out = Vec::new();
        let mut cursor = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .live_channels(&LiveChannelsQuery {
                    limit: Some(CHANNEL_PAGE),
                    cursor: cursor.clone(),
                    ..LiveChannelsQuery::default()
                })
                .await
                .map_err(guide_failure)?;
            out.extend(
                page.items
                    .iter()
                    .filter_map(|c| c.now.as_ref().and_then(program)),
            );
            if out.len() >= limit as usize {
                break;
            }
            match page.next_cursor {
                Some(next) if !page.items.is_empty() => cursor = Some(next),
                _ => break,
            }
        }
        out.truncate(limit as usize);
        Ok(out)
    }

    /// Marks or unmarks a channel; the server keeps it per person.
    ///
    /// # Errors
    /// The [`GuideFailure`] of the call.
    pub async fn live_favourite(
        &self,
        channel: &ChannelId,
        on: bool,
    ) -> Result<FavOrigin, GuideFailure> {
        self.live_set_favorite(&channel.0, on)
            .await
            .map_err(guide_failure)?;
        Ok(FavOrigin::Server)
    }

    /// Tunes a channel: a plan, then the signed address of the stream. The handle's close
    /// reference is what [`Self::live_close`] needs.
    ///
    /// # Errors
    /// A [`TuneFailure`].
    pub async fn live_open(
        &self,
        tune: &TuneRef,
        generation: u64,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        let TuneRef::Engine { channel_id } = tune else {
            return Err(TuneFailure::NotFound);
        };
        let channel_id: Id = channel_id.parse().map_err(|_| TuneFailure::NotFound)?;
        let plan = self
            .live_plan(&wire::LivePlanRequest {
                channel_id,
                source_id: None,
            })
            .await
            .map_err(tune_failure)?;
        let url = self.absolute(&plan.url).ok_or(TuneFailure::Server(200))?;
        Ok(LiveStreamHandle {
            channel: ChannelId(plan.channel.id.to_string()),
            generation,
            close: CloseRef::Engine {
                stream_id: plan.stream_id,
            },
            url: SecretUrl::new(url),
            container: Some(plan.container),
            // A live stream has no seeking and no end.
            seekable: SeekInfo::None,
            // The Engine passes the station's bytes through; nothing is converted.
            method: PlayMethod::DirectPlay,
            tracks: Vec::new(),
        })
    }

    /// Releases an opened stream. Never fails: a stream the server no longer knows is gone.
    pub async fn live_close(&self, close: &CloseRef) {
        if let CloseRef::Engine { stream_id } = close {
            let _ = self.live_close_stream(stream_id).await;
        }
    }

    /// The plan's address as a full URL: the Engine answers a path under its own base.
    fn absolute(&self, url: &str) -> Option<String> {
        if url.starts_with("http://") || url.starts_with("https://") {
            return Some(url.to_owned());
        }
        self.base_url()
            .join(url.trim_start_matches('/'))
            .ok()
            .map(|u| u.to_string())
    }
}

/// Whether the Engine lists Live TV v1 (`features` has `livetv`). Never decided by version.
#[must_use]
pub fn lists_live_tv(system: &swiftly_proto::v1::System) -> bool {
    system.features.iter().any(|f| f == "livetv")
}

// ---- mapping ----------------------------------------------------------------------------------

/// The shape every server family answers availability with. The guide runs as far as the
/// Engine has data; without any, three days from `now`.
#[must_use]
pub fn availability(info: &wire::LiveInfo, now: UtcMs) -> Availability {
    let from = info.guide_from_ms.unwrap_or(now);
    let to = info
        .guide_to_ms
        .unwrap_or_else(|| now.saturating_add(3 * 24 * 3_600_000));
    Availability {
        enabled: info.enabled,
        // The Engine has no tuners: a channel is a pass-through of a station.
        tuner: TunerInfo {
            count: None,
            busy_known: false,
        },
        guide_days: if info.enabled { (from, to) } else { (0, 0) },
    }
}

/// A channel of the line-up. The logo is the v1 image path with its tag; the group ids are
/// `tag:<name>` like the other families'.
#[must_use]
pub fn channel(c: &wire::LiveChannel) -> Channel {
    let id = c.id.to_string();
    Channel {
        id: ChannelId(id.clone()),
        number: ChannelNumber::parse(c.number.as_deref().unwrap_or_default()),
        name: c.name.clone(),
        logo: c.logo_url.as_ref().map(|path| ImageRef {
            // The query (`?tag=`) is the tag; the address builder adds its own.
            path: path.split('?').next().unwrap_or(path).to_owned(),
            tag: c.logo_tag.clone().or_else(|| tag_of(path)),
        }),
        fallback: LogoFallback::from_name(&c.name),
        favourite: c.favorite,
        hidden: false,
        groups: groups(&c.groups),
        tune: TuneRef::Engine { channel_id: id },
    }
}

fn tag_of(path: &str) -> Option<String> {
    path.split_once("tag=")
        .map(|(_, t)| t.split('&').next().unwrap_or(t).to_owned())
        .filter(|t| !t.is_empty())
}

fn groups(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        let id = format!("{}{name}", swiftly_livetv::groups::TAG_PREFIX);
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn kind(k: wire::ProgramKind) -> ProgramKind {
    match k {
        wire::ProgramKind::Movie => ProgramKind::Movie,
        wire::ProgramKind::Series => ProgramKind::Series,
        wire::ProgramKind::News => ProgramKind::News,
        wire::ProgramKind::Sports => ProgramKind::Sports,
        wire::ProgramKind::Kids => ProgramKind::Kids,
        wire::ProgramKind::Other | wire::ProgramKind::Unknown => ProgramKind::Other,
    }
}

/// One programme; `None` when its time range is unusable.
#[must_use]
pub fn program(p: &wire::LiveProgram) -> Option<Program> {
    let mut out = Program::new(
        &p.id.to_string(),
        &p.channel_id.to_string(),
        p.start_ms,
        p.end_ms,
        &p.title,
    );
    out.episode_title.clone_from(&p.subtitle);
    out.overview.clone_from(&p.overview);
    out.season = p.season;
    out.episode = p.episode;
    out.kind = kind(p.kind);
    out.is_premiere = p.is_new;
    out.is_repeat = p.is_repeat;
    out.genres.clone_from(&p.categories);
    out.is_valid().then_some(out)
}

// ---- failures ---------------------------------------------------------------------------------

fn status_of(e: &EngineError) -> Option<u16> {
    match e {
        EngineError::Api { status, .. } | EngineError::Status { status, .. } => Some(*status),
        _ => None,
    }
}

/// What a failed guide, list or favourite call means for the screen.
#[must_use]
pub fn guide_failure(e: EngineError) -> GuideFailure {
    if let Some(status) = status_of(&e) {
        return match status {
            401 => GuideFailure::SessionExpired,
            // The person may not use Live TV (an age limit), or the Engine has no v1 Live TV.
            403 | 404 => GuideFailure::NoLiveTv,
            _ => GuideFailure::Server,
        };
    }
    match e {
        EngineError::NotSignedIn => GuideFailure::SessionExpired,
        EngineError::Decode(_) => GuideFailure::Unreadable,
        EngineError::InvalidUrl => GuideFailure::Offline,
        EngineError::Transport(kind) => match kind {
            ErrorKind::NotAuthenticated | ErrorKind::Http { status: 401, .. } => {
                GuideFailure::SessionExpired
            }
            ErrorKind::Decoding(_) => GuideFailure::Unreadable,
            ErrorKind::Http { .. } => GuideFailure::Server,
            _ => GuideFailure::Offline,
        },
        _ => GuideFailure::Server,
    }
}

/// What a failed plan means for the player.
#[must_use]
pub fn tune_failure(e: EngineError) -> TuneFailure {
    if let Some(status) = status_of(&e) {
        return match status {
            401 => TuneFailure::SessionExpired,
            403 => TuneFailure::Denied,
            404 => TuneFailure::NotFound,
            // The station's stream does not answer.
            502 | 503 => TuneFailure::SourceDown,
            other => TuneFailure::Server(other),
        };
    }
    match e {
        EngineError::NotSignedIn => TuneFailure::SessionExpired,
        EngineError::Decode(_) => TuneFailure::Server(200),
        EngineError::Transport(ErrorKind::Network { code }) if code == url_error::TIMED_OUT => {
            TuneFailure::Timeout
        }
        EngineError::Transport(ErrorKind::NotAuthenticated) => TuneFailure::SessionExpired,
        EngineError::Transport(ErrorKind::Http { status, .. }) => TuneFailure::Server(status),
        _ => TuneFailure::Offline,
    }
}
