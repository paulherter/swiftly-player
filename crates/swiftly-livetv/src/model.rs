//! The data the shells and the state machines share (CORE-PLAN section 2). Ids are opaque strings.

use std::fmt;

use serde::{Deserialize, Serialize};
use swiftly_model::MediaStream;

/// Milliseconds since 1970 UTC.
pub type UtcMs = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerFamily {
    Jellyfin,
    Emby,
    Plex,
    /// A Swiftly Engine, over its own v1 Live TV API.
    Engine,
}

/// Stable channel id. Jellyfin/Emby: the channel item id. Plex: the lineup key that tunes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ChannelId(pub String);

/// Program id: Jellyfin program id, Plex rating key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProgramId(pub String);

/// A server image: a path (or tag url part) the shell resolves with the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    pub path: String,
    pub tag: Option<String>,
}

/// A channel number as the server prints it, plus a total sort key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelNumber {
    pub text: String,
    /// `"12.1"` is `(12, 1, "")`; text without leading digits is `(u32::MAX, 0, text)`.
    pub sort: (u32, u32, String),
}

impl ChannelNumber {
    /// Total: never fails. `"12"` is `(12, 0, "")`, `"12.1"` is `(12, 1, "")`, `"12a"` is
    /// `(12, 0, "a")`, `"S4"` and `""` sort last.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let (major, rest) = split_digits(text);
        let sort = match major {
            None => (u32::MAX, 0, text.to_owned()),
            Some(major) => match rest.strip_prefix('.').map(split_digits) {
                Some((Some(minor), tail)) => (major, minor, tail.to_owned()),
                _ => (major, 0, rest.to_owned()),
            },
        };
        Self {
            text: text.to_owned(),
            sort,
        }
    }
}

impl PartialOrd for ChannelNumber {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ChannelNumber {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort
            .cmp(&other.sort)
            .then_with(|| self.text.cmp(&other.text))
    }
}

/// Leading ASCII digits as a number (saturating) and the remainder.
fn split_digits(s: &str) -> (Option<u32>, &str) {
    let end = s
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(s.len());
    if end == 0 {
        return (None, s);
    }
    let value = s[..end].bytes().fold(0u32, |acc, b| {
        acc.saturating_mul(10).saturating_add(u32::from(b - b'0'))
    });
    (Some(value), &s[end..])
}

/// Tile shown when a channel has no logo (LT-18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogoFallback {
    pub initials: String,
    /// `hash(name) % 360`, stable across launches and platforms.
    pub hue: u16,
}

impl LogoFallback {
    pub fn from_name(name: &str) -> Self {
        let initials: String = name
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|w| w.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        // FNV-1a over the UTF-8 bytes: fixed algorithm, so the hue never moves between builds.
        let mut hash: u32 = 0x811c_9dc5;
        for b in name.trim().to_lowercase().bytes() {
            hash ^= u32::from(b);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        Self {
            initials,
            hue: (hash % 360) as u16,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TuneRef {
    Jellyfin {
        item_id: String,
    },
    Plex {
        dvr_key: String,
        channel_key: String,
    },
    /// A Swiftly Engine channel: the plan is asked for the channel id (the server picks the stream).
    Engine {
        channel_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: ChannelId,
    pub number: ChannelNumber,
    pub name: String,
    pub logo: Option<ImageRef>,
    pub fallback: LogoFallback,
    pub favourite: bool,
    pub hidden: bool,
    /// Group ids the channel belongs to besides All and Favourites (see `groups`).
    pub groups: Vec<String>,
    pub tune: TuneRef,
}

impl Channel {
    /// A plain channel: no logo, not a favourite, not hidden, no groups.
    pub fn new(id: &str, number: &str, name: &str, tune: TuneRef) -> Self {
        Self {
            id: ChannelId(id.to_owned()),
            number: ChannelNumber::parse(number),
            name: name.to_owned(),
            logo: None,
            fallback: LogoFallback::from_name(name),
            favourite: false,
            hidden: false,
            groups: Vec::new(),
            tune,
        }
    }

    /// List order: favourites first when asked, then number, then name, then id, so the order is
    /// the same after every reload.
    pub fn cmp_order(&self, other: &Self, favourites_first: bool) -> std::cmp::Ordering {
        let fav = if favourites_first {
            other.favourite.cmp(&self.favourite)
        } else {
            std::cmp::Ordering::Equal
        };
        fav.then_with(|| self.number.sort.cmp(&other.number.sort))
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| self.id.cmp(&other.id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramKind {
    Movie,
    Series,
    Sports,
    News,
    Kids,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub id: ProgramId,
    pub channel: ChannelId,
    pub start: UtcMs,
    pub end: UtcMs,
    pub title: String,
    pub episode_title: Option<String>,
    pub overview: Option<String>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub kind: ProgramKind,
    pub is_premiere: bool,
    pub is_live: bool,
    /// The server marks the airing as a rerun (Jellyfin `IsRepeat`; Plex has no such flag).
    pub is_repeat: bool,
    /// High definition: Jellyfin `IsHD`, or the video of the airing is 720 lines or more (Plex).
    pub is_hd: bool,
    /// Content rating as the server prints it (`OfficialRating`, `contentRating`).
    pub rating: Option<String>,
    pub genres: Vec<String>,
    /// Only on a detail fetch (LT-04).
    pub image: Option<ImageRef>,
}

impl Program {
    pub fn new(id: &str, channel: &str, start: UtcMs, end: UtcMs, title: &str) -> Self {
        Self {
            id: ProgramId(id.to_owned()),
            channel: ChannelId(channel.to_owned()),
            start,
            end,
            title: title.to_owned(),
            episode_title: None,
            overview: None,
            season: None,
            episode: None,
            kind: ProgramKind::Other,
            is_premiere: false,
            is_live: false,
            is_repeat: false,
            is_hd: false,
            rating: None,
            genres: Vec::new(),
            image: None,
        }
    }

    /// The text keys of the flags a card prints, in a fixed order. Every flag is a word, never
    /// colour alone (A7).
    pub fn flag_keys(&self) -> Vec<&'static str> {
        [
            (self.is_live, "Live"),    // l10n:keep (catalogue key: the host translates it)
            (self.is_premiere, "Neu"), // l10n:keep (catalogue key: the host translates it)
            (self.is_repeat, "Wiederholung"), // l10n:keep (catalogue key: the host translates it)
            (self.is_hd, "HD"),        // l10n:keep (catalogue key: the host translates it)
        ]
        .into_iter()
        .filter_map(|(on, key)| on.then_some(key))
        .collect()
    }

    /// A program with `end <= start` is dropped at parse time (G-3).
    pub fn is_valid(&self) -> bool {
        self.end > self.start
    }
}

/// What is on now and next on one channel. `progress` is 0.0..=1.0 of the current program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NowNext {
    pub channel: ChannelId,
    pub now: Option<Program>,
    pub next: Option<Program>,
    pub progress: Option<f32>,
    pub at: UtcMs,
}

/// The visible time range of the guide (G-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideWindow {
    pub origin: UtcMs,
    pub end: UtcMs,
    pub now: UtcMs,
    pub day_start_local: UtcMs,
    pub tz_offset_min: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellKind {
    Program(ProgramId),
    Gap,
    Block(Vec<ProgramId>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideCell {
    pub start: UtcMs,
    pub end: UtcMs,
    /// Minutes from the window origin; neighbouring cells share the boundary exactly.
    pub start_min: u32,
    pub end_min: u32,
    pub kind: CellKind,
    /// Program title; the titles joined by " / " for a block; empty for a gap.
    pub title: String,
    pub clipped_start: bool,
    pub clipped_end: bool,
    pub airing: bool,
    /// Accessibility label (LT-26): title and local time range.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideRow {
    pub channel: ChannelId,
    pub index: u32,
    pub cells: Vec<GuideCell>,
    /// False while the row is a skeleton.
    pub loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupKind {
    All,
    Favourites,
    Movies,
    Sports,
    News,
    Kids,
    ServerTag(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelGroup {
    pub id: String,
    pub kind: GroupKind,
    pub title_key: String,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FavOrigin {
    Server,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favourite {
    pub channel: ChannelId,
    pub since: UtcMs,
    pub origin: FavOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunerInfo {
    pub count: Option<u32>,
    pub busy_known: bool,
}

/// What closing a live stream needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseRef {
    Jellyfin {
        item_id: String,
        live_stream_id: String,
        play_session_id: String,
        media_source_id: String,
    },
    Plex {
        transcode_uuid: String,
        session_id: String,
    },
    /// The open stream of an Engine plan (`DELETE /livetv/streams/{streamId}`).
    Engine { stream_id: String },
}

/// Which release a close sends (CORE-PLAN D9): exactly one per open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseVia {
    /// Jellyfin and Emby: `Sessions/Playing/Stopped` with the live stream id, after a `Start` the
    /// server acknowledged. Plex has one stop call and ignores this.
    Stopped,
    /// Jellyfin and Emby: `LiveStreams/Close`, for everything else (zaps, aborts, a `Start` in
    /// flight or unanswered, retunes, timeouts).
    LiveStreams,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeekInfo {
    None,
    SinceTuneIn,
    Window { seconds: u32 },
}

/// A stream url that may carry a token: `Debug` never prints it; `expose` is for the engine load.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretUrl(String);

impl SecretUrl {
    pub fn new(url: impl Into<String>) -> Self {
        Self(url.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<url>")
    }
}

/// Whether the server plays the stream as it is or converts it (A6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayMethod {
    DirectPlay,
    /// `reason_key` is a German text key for the `Translator`.
    Transcode {
        reason_key: String,
    },
}

impl PlayMethod {
    const GENERIC: &'static str = "Wird umgewandelt";

    /// From the `TranscodeReasons` of a Jellyfin stream (comma separated names; empty or unknown
    /// names give the generic text).
    #[must_use]
    pub fn from_jellyfin_reasons(reasons: &str) -> Self {
        let (mut video, mut audio, mut container, mut bitrate) = (false, false, false, false);
        for r in reasons.split(',').map(str::trim) {
            match r {
                "ContainerBitrateExceedsLimit" => bitrate = true,
                "ContainerNotSupported" => container = true,
                r if r.starts_with("Video") || r.ends_with("VideoNotSupported") => video = true, // l10n:keep (Jellyfin protocol value)
                r if r.starts_with("Audio") => audio = true, // l10n:keep (Jellyfin protocol value)
                "RefFramesNotSupported" => video = true,
                _ => {}
            }
        }
        let key = match (video, audio, container, bitrate) {
            (true, true, ..) => "Video und Ton werden umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (true, false, ..) => "Video wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (false, true, ..) => "Ton wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (false, false, true, _) => "Container wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (false, false, false, true) => "Bitrate zu hoch, wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            _ => Self::GENERIC,
        };
        Self::Transcode {
            reason_key: key.to_owned(),
        }
    }

    /// From the `videoDecision` / `audioDecision` of a Plex transcode session: `copy` and
    /// `directplay` are direct play, `transcode` is a conversion.
    #[must_use]
    pub fn from_plex_decisions(video: Option<&str>, audio: Option<&str>) -> Self {
        let on = |d: Option<&str>| d == Some("transcode");
        let key = match (on(video), on(audio)) {
            (true, true) => "Video und Ton werden umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (true, false) => "Video wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (false, true) => "Ton wird umgewandelt", // l10n:keep (catalogue key: the host translates it)
            (false, false) => return Self::DirectPlay,
        };
        Self::Transcode {
            reason_key: key.to_owned(),
        }
    }

    /// The text key to show: the reason, or "played directly".
    #[must_use]
    pub fn text_key(&self) -> &str {
        match self {
            Self::DirectPlay => "Direkt abgespielt", // l10n:keep (catalogue key: the host translates it)
            Self::Transcode { reason_key } => reason_key,
        }
    }
}

/// An opened live stream. Not serialisable on purpose (it holds a secret url).
#[derive(Debug, Clone, PartialEq)]
pub struct LiveStreamHandle {
    pub channel: ChannelId,
    pub generation: u64,
    pub close: CloseRef,
    pub url: SecretUrl,
    pub container: Option<String>,
    pub seekable: SeekInfo,
    pub tracks: Vec<MediaStream>,
    pub method: PlayMethod,
}

/// Another viewer's live session that may hold the tuner (A14). The shell shows the list when
/// there are several; `session_id` is what ends exactly that session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderCandidate {
    pub session_id: String,
    pub user: Option<String>,
    pub device: Option<String>,
    pub channel: Option<String>,
}

/// Why ending another session did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndFailure {
    /// Not an admin, or the server has no such call (Plex without Plex Pass).
    NotOnThisServer,
    Failed,
}

impl EndFailure {
    #[must_use]
    pub fn text_key(self) -> &'static str {
        match self {
            // l10n:keep (catalogue key: the host translates it)
            Self::NotOnThisServer => {
                "Auf diesem Server kannst du den anderen Stream nicht beenden."
            }
            Self::Failed => "Der andere Stream ließ sich nicht beenden.", // l10n:keep (catalogue key: the host translates it)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TuneFailure {
    /// `can_end`: the signed-in user may end the holder's stream (an admin, on a server that has
    /// a session stop); the shell shows "Anderen Stream beenden" only then (A14).
    TunerBusy {
        holder: Option<String>,
        can_end: bool,
    },
    SourceDown,
    NotFound,
    /// The server answered 403: this account may not watch this channel.
    Denied,
    /// The server answered 401: the token is gone (signed in elsewhere, revoked). Never a missing right.
    SessionExpired,
    Timeout,
    Server(u16),
    Offline,
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideFailure {
    Offline,
    Server,
    Unreadable,
    /// 403 or 404 on the Live TV endpoints.
    NoLiveTv,
    /// 401: the token is gone; the shell takes the signed-out path.
    SessionExpired,
    /// Emby: the guide needs a Premiere licence.
    NeedsPremiere,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveLostCause {
    /// The playlist ended (`ENDLIST`).
    Ended,
    EngineError(String),
    /// 404 on the playlist.
    StaleId,
    Network,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sort(t: &str) -> (u32, u32, String) {
        ChannelNumber::parse(t).sort
    }

    #[test]
    fn channel_numbers() {
        assert_eq!(sort("12.1"), (12, 1, String::new()));
        assert_eq!(sort("12"), (12, 0, String::new()));
        assert_eq!(sort("S4"), (u32::MAX, 0, "S4".to_owned()));
        assert_eq!(sort(""), (u32::MAX, 0, String::new()));
        assert_eq!(sort("12a"), (12, 0, "a".to_owned()));
        assert_eq!(sort("12."), (12, 0, ".".to_owned()));
        assert_eq!(sort(" 7 "), (7, 0, String::new()));
        assert_eq!(sort("99999999999"), (u32::MAX, 0, String::new()));
        assert!(ChannelNumber::parse("2") < ChannelNumber::parse("10"));
        assert!(ChannelNumber::parse("12") < ChannelNumber::parse("12.1"));
        assert!(ChannelNumber::parse("12.1") < ChannelNumber::parse("S4"));
    }

    #[test]
    fn fallback_is_stable() {
        let f = LogoFallback::from_name("Das Erste HD");
        assert_eq!(f.initials, "DE");
        assert_eq!(f, LogoFallback::from_name(" das erste hd"));
        assert!(f.hue < 360);
        assert_eq!(LogoFallback::from_name("").initials, "");
    }

    #[test]
    fn secret_url_hidden_in_debug() {
        let h = format!("{:?}", SecretUrl::new("https://x/?ApiKey=abc"));
        assert_eq!(h, "<url>");
    }
}
