//! Connect for the music client: the sessions of the account as a music app reads them, the
//! capabilities it reports and the one call that carries a command to another session. Ported from
//! the old music app (`Musiksitzung.swift` `JSitzung`, `Fernbedienung.swift`, `JellyfinConnect.swift`).
//!
//! What a command means, when to send it and what the answers do is the business of the Connect
//! machines in `swiftly-music`; this module only has the wire: addresses, queries, bodies and the
//! lenient reading of `GET Sessions`.

use serde_json::{Value, json};
use swiftly_model::{Item, parse_timestamp};
use swiftly_net::{ErrorKind, HttpTransport, Method, TransportReason};

use crate::client::{JellyfinClient, Query};

/// `activeWithinSeconds` like Jellyfin Web: a browser window that did nothing for a quarter of an
/// hour still stands ready.
pub const SESSIONS_ACTIVE_WITHIN: u32 = 960;

/// The commands Swiftly Music announces (`Musikfaehigkeiten.befehle`). Every name must be one of the
/// server's `GeneralCommandType`; one wrong value makes the server drop the whole report and the
/// session is controllable by nobody.
pub const MUSIC_COMMANDS: [&str; 9] = [
    "Play",
    "PlayState",
    "PlayNext",
    "SetVolume",
    "Mute",
    "Unmute",
    "ToggleMute",
    "SetRepeatMode",
    "SetShuffleQueue",
];

/// One entry of `NowPlayingQueue`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    /// The track id.
    pub id: String,
    /// `PlaylistItemId`: the same track may stand twice in a queue.
    pub entry_id: Option<String>,
}

/// `SessionInfoDto` as far as music needs it. Read leniently: a field of an unexpected type only
/// empties that field; an entry without a text `Id` is dropped (see [`MusicSession::list_from_value`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MusicSession {
    /// Session id.
    pub id: String,
    /// `UserId`.
    pub user_id: Option<String>,
    /// `DeviceId`.
    pub device_id: Option<String>,
    /// `DeviceName`, raw.
    pub device_name: Option<String>,
    /// `Client`: "Jellyfin Web", "Swiftly Music", "Finamp".
    pub program: Option<String>,
    /// `SupportsRemoteControl`.
    pub takes_commands: bool,
    /// `PlayableMediaTypes` contains `Audio`.
    pub plays_audio: bool,
    /// `SupportedCommands`.
    pub commands: Vec<String>,
    /// `NowPlayingItem`.
    pub running: Option<Item>,
    /// `PlayState.IsPaused`.
    pub paused: bool,
    /// `PlayState.PositionTicks`.
    pub position_ticks: Option<i64>,
    /// `PlayState.VolumeLevel`.
    pub volume: Option<i64>,
    /// `PlayState.RepeatMode`.
    pub repeat_mode: Option<String>,
    /// `PlayState.PlaybackOrder` (10.9+), else `ShuffleMode`.
    pub order: Option<String>,
    /// `NowPlayingQueue`.
    pub queue: Vec<QueueEntry>,
    /// `NowPlayingQueueFullItems`.
    pub queue_full: Vec<Item>,
    /// `PlaylistItemId` of the running entry.
    pub entry_id: Option<String>,
    /// `LastActivityDate`, unix seconds.
    pub last_activity: Option<f64>,
    /// `LastPlaybackCheckIn`, unix seconds; the server writes "never" as year 1.
    pub last_check_in: Option<f64>,
    /// `LastPausedDate`, unix seconds; "never" is dropped as well.
    pub last_paused: Option<f64>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().map(str::to_owned)
}

fn date(v: &Value, key: &str) -> Option<f64> {
    parse_timestamp(v.get(key)?.as_str()?).filter(|t| *t > 0.0)
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    let list = v?.as_array()?;
    list.iter()
        .map(|e| e.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
}

impl MusicSession {
    /// One session; `None` without a text `Id`.
    pub fn from_value(v: &Value) -> Option<Self> {
        let id = text(v, "Id").filter(|i| !i.is_empty())?;
        let capable = v.get("Capabilities");
        let types = strings(v.get("PlayableMediaTypes"))
            .or_else(|| strings(capable.and_then(|c| c.get("PlayableMediaTypes"))))
            .unwrap_or_default();
        let commands = strings(v.get("SupportedCommands"))
            .or_else(|| strings(capable.and_then(|c| c.get("SupportedCommands"))))
            .unwrap_or_default();
        let state = v.get("PlayState").filter(|s| s.is_object());
        let in_state = |k: &str| state.and_then(|s| s.get(k));
        let queue = v
            .get("NowPlayingQueue")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(|e| {
                        Some(QueueEntry {
                            id: text(e, "Id").filter(|i| !i.is_empty())?,
                            entry_id: text(e, "PlaylistItemId"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let queue_full = v
            .get("NowPlayingQueueFullItems")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(|e| serde_json::from_value::<Item>(e.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            id,
            user_id: text(v, "UserId"),
            device_id: text(v, "DeviceId"),
            device_name: text(v, "DeviceName"),
            program: text(v, "Client"),
            takes_commands: v
                .get("SupportsRemoteControl")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            plays_audio: types.iter().any(|t| t == "Audio"), // l10n:keep (Jellyfin/Plex protocol value)
            commands,
            running: v
                .get("NowPlayingItem")
                .and_then(|i| serde_json::from_value::<Item>(i.clone()).ok()),
            paused: in_state("IsPaused")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            position_ticks: in_state("PositionTicks").and_then(Value::as_i64),
            volume: in_state("VolumeLevel").and_then(Value::as_i64),
            repeat_mode: in_state("RepeatMode")
                .and_then(Value::as_str)
                .map(str::to_owned),
            order: in_state("PlaybackOrder")
                .and_then(Value::as_str)
                .or_else(|| in_state("ShuffleMode").and_then(Value::as_str))
                .map(str::to_owned),
            queue,
            queue_full,
            entry_id: text(v, "PlaylistItemId"),
            last_activity: date(v, "LastActivityDate"),
            last_check_in: date(v, "LastPlaybackCheckIn"),
            last_paused: date(v, "LastPausedDate"),
        })
    }

    /// The whole answer of `GET Sessions`; entries that do not read are left out, a non-array is empty.
    pub fn list_from_value(v: &Value) -> Vec<Self> {
        v.as_array()
            .map(|l| l.iter().filter_map(Self::from_value).collect())
            .unwrap_or_default()
    }
}

/// Address, query and body of one command to another session (`Fernanfrage`). Always a `POST`.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteRequest {
    /// Path below the server address, e.g. `Sessions/{id}/Playing/Pause`.
    pub path: String,
    /// Query pairs in the order they go out.
    pub query: Vec<(String, String)>,
    /// JSON body, if any.
    pub body: Option<Value>,
}

impl RemoteRequest {
    /// `POST Sessions/{id}/Playing/{command}`: `Pause`, `Unpause`, `PlayPause`, `Stop`, `NextTrack`,
    /// `PreviousTrack`.
    pub fn playstate(session: &str, command: &str) -> Self {
        Self {
            path: format!("Sessions/{session}/Playing/{command}"),
            query: Vec::new(),
            body: None,
        }
    }

    /// `POST Sessions/{id}/Playing/Seek?seekPositionTicks=…`; negative and non-finite seconds are 0.
    pub fn seek(session: &str, seconds: f64) -> Self {
        let mut r = Self::playstate(session, "Seek");
        r.query
            .push(("seekPositionTicks".into(), ticks(seconds).to_string()));
        r
    }

    /// `POST Sessions/{id}/Command` with a `GeneralCommand` body: `Name` and string `Arguments`.
    pub fn general(session: &str, name: &str, arguments: &[(&str, &str)]) -> Self {
        let args: serde_json::Map<String, Value> = arguments
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned())))
            .collect();
        Self {
            path: format!("Sessions/{session}/Command"),
            query: Vec::new(),
            body: Some(json!({"Name": name, "Arguments": args})), // l10n:keep (Jellyfin/Plex protocol value)
        }
    }

    /// `POST Sessions/{id}/Playing?playCommand=…&itemIds=a,b,c`. The ids go in the address (an
    /// upstream proxy may refuse lines over 8 KB, hence the cap of 200 in the caller). `start` and
    /// `seconds` go out only when set.
    pub fn play(
        session: &str,
        play_command: &str,
        ids: &[String],
        start: Option<usize>,
        seconds: Option<f64>,
    ) -> Self {
        let mut query = vec![
            ("playCommand".to_owned(), play_command.to_owned()),
            ("itemIds".to_owned(), ids.join(",")),
        ];
        if let Some(start) = start {
            query.push(("startIndex".into(), start.to_string()));
        }
        if let Some(s) = seconds.filter(|s| s.is_finite() && *s > 0.0) {
            query.push(("startPositionTicks".into(), ticks(s).to_string()));
        }
        Self {
            path: format!("Sessions/{session}/Playing"),
            query,
            body: None,
        }
    }
}

/// Seconds to ticks of 100 ns, rounded; never negative.
fn ticks(seconds: f64) -> i64 {
    if !seconds.is_finite() {
        return 0;
    }
    (seconds.max(0.0) * 10_000_000.0).round() as i64
}

impl<T: HttpTransport> JellyfinClient<T> {
    /// `GET Sessions?controllableByUserId&activeWithinSeconds=960`, unfiltered. Which of them are offered
    /// as devices is decided by the Connect rules in `swiftly-music`.
    pub async fn music_sessions(&self) -> Result<Vec<MusicSession>, ErrorKind> {
        let s = self.require_session()?;
        let q = Query::new()
            .add("controllableByUserId", &s.user_id)
            .add("activeWithinSeconds", SESSIONS_ACTIVE_WITHIN);
        let raw: Value = self.send(self.get("Sessions", &q)?).await?;
        Ok(MusicSession::list_from_value(&raw))
    }

    /// `POST Sessions/Capabilities/Full` for a music session: `Audio` only, the nine
    /// [`MUSIC_COMMANDS`]. Without it the session stays grey in Jellyfin Web and nobody can control it.
    pub async fn report_music_capabilities(&self) -> Result<(), ErrorKind> {
        let body = Self::json_body(&json!({
            "PlayableMediaTypes": ["Audio"], // l10n:keep (Jellyfin/Plex protocol value)
            "SupportedCommands": MUSIC_COMMANDS,
            "SupportsMediaControl": true,
            "SupportsPersistentIdentifier": true,
        }))?;
        let req = self.request(
            "Sessions/Capabilities/Full",
            Method::Post,
            &Query::new(),
            Some(body),
        )?;
        if self.execute(req).await?.is_success() {
            Ok(())
        } else {
            Err(ErrorKind::Transport(TransportReason::Other(
                swiftly_l10n::tr("Fähigkeiten konnten nicht gemeldet werden.").into(),
            )))
        }
    }

    /// Sends one command to another session. A refusal is "the other device did not react".
    pub async fn remote_post(&self, r: &RemoteRequest) -> Result<(), ErrorKind> {
        let mut q = Query::new();
        for (k, v) in &r.query {
            q.push(k, v);
        }
        let body = match &r.body {
            Some(b) => Some(Self::json_body(b)?),
            None => None,
        };
        let req = self.request(&r.path, Method::Post, &q, body)?;
        if self.execute(req).await?.is_success() {
            Ok(())
        } else {
            Err(ErrorKind::Transport(TransportReason::RemoteDeviceSilent))
        }
    }
}
