//! Ported rules the host calls directly: the track mapping for engines that report their own
//! ids (VLC), the subtitle cue lookup, the "(Original)" audio tag, the next-episode version
//! and the one-time `utAuto` migration.

use std::sync::Arc;

use swiftly_model::{MediaSource, MediaStream};
use swiftly_playback::original_audio;
use swiftly_playback::subtitle_cues::SubtitleCues;
use swiftly_playback::track_mapping::{PlayerTrack, SubtitleFile, TrackMapping};
use swiftly_settings::Settings;

use crate::error::CoreError;
use crate::settings::{Backing, SettingsStore};

/// A track as the engine reports it (libVLC style ids: `audio/1`, `spu/3`, `<md5>/spu/0`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HostTrack {
    /// The engine's identifier.
    pub identifier: String,
    /// Track name.
    pub name: String,
    /// As reported: `ger`, `German` or empty.
    pub language: Option<String>,
    /// Codec in the spelling the rules use.
    pub codec: Option<String>,
    /// Channel count.
    pub channels: Option<i64>,
}

/// A subtitle file loaded into the engine.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostSubtitleFile {
    /// The server's `Index` of the stream.
    pub index: i64,
    /// Full address.
    pub address: String,
    /// MD5 of the address as lowercase hex.
    pub attribute: Option<String>,
}

/// Server index per position of the engine's lists (`None`: no match).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostTrackMapping {
    /// Per position in the audio list.
    pub audio: Vec<Option<i64>>,
    /// Per position in the subtitle list.
    pub subtitle: Vec<Option<i64>>,
}

fn host(t: HostTrack) -> PlayerTrack {
    PlayerTrack {
        identifier: t.identifier,
        name: t.name,
        language: t.language,
        codec: t.codec,
        channels: t.channels,
    }
}

fn failed(what: &str) -> CoreError {
    CoreError::Failed {
        message: what.to_owned(),
    }
}

/// Maps the engine's track lists onto the server's streams (`TrackMapping.compose`): the
/// decision is made by the server's index, the engine is addressed by position among the
/// embedded tracks, and only when the counts agree. `streams_json` is the `MediaStreams` array
/// of the chosen source.
///
/// # Errors
/// When `streams_json` is not a `MediaStreams` array.
#[uniffi::export]
pub fn map_host_tracks(
    audio: Vec<HostTrack>,
    subtitle: Vec<HostTrack>,
    streams_json: String,
    files: Vec<HostSubtitleFile>,
) -> Result<HostTrackMapping, CoreError> {
    let streams: Vec<MediaStream> = serde_json::from_str(&streams_json)
        .map_err(|_| failed("streams are not a MediaStreams array"))?;
    let audio: Vec<PlayerTrack> = audio.into_iter().map(host).collect();
    let subtitle: Vec<PlayerTrack> = subtitle.into_iter().map(host).collect();
    let files: Vec<SubtitleFile> = files
        .into_iter()
        .map(|f| SubtitleFile {
            index: f.index,
            address: f.address,
            attribute: f.attribute,
        })
        .collect();
    let m = TrackMapping::compose(&audio, &subtitle, &streams, &files);
    Ok(HostTrackMapping {
        audio: m.audio,
        subtitle: m.subtitle,
    })
}

/// A parsed subtitle file for the lookup at a time (SRT or WebVTT text).
#[derive(uniffi::Object)]
pub struct SubtitleCueIndex {
    cues: SubtitleCues,
}

#[uniffi::export]
impl SubtitleCueIndex {
    /// Parses the text of a subtitle file.
    #[uniffi::constructor]
    pub fn parse(raw: String) -> Arc<Self> {
        Arc::new(Self {
            cues: SubtitleCues::parse(&raw),
        })
    }

    /// The text showing at `seconds`, if any (a long cue behind many short ones is found).
    pub fn text_at(&self, seconds: f64) -> Option<String> {
        self.cues.text_at(seconds)
    }

    /// Number of cues.
    pub fn count(&self) -> u64 {
        self.cues.cues().len() as u64
    }
}

/// The end each cue is shown until, one per `(starts[i], ends[i])` in the same order: a gap under the chain limit is
/// bridged so the text swaps at once (one decision for every renderer, see `subtitle_cues::chain_ends`).
#[uniffi::export]
pub fn subtitle_chain_ends(starts: Vec<f64>, ends: Vec<f64>) -> Vec<f64> {
    let spans: Vec<(f64, f64)> = starts.iter().copied().zip(ends.iter().copied()).collect();
    let mut shown = swiftly_playback::subtitle_cues::chain_ends(&spans);
    // A list that is longer on one side keeps its own ends for the unpaired rest.
    shown.extend(ends.iter().skip(spans.len()));
    shown
}

/// The gap (milliseconds) under which two cues chain; from this length on the fade of a pause stays.
#[uniffi::export]
pub fn subtitle_chain_gap_ms() -> u32 {
    swiftly_playback::subtitle_cues::CHAIN_GAP_MS
}

/// Whether an audio track is the title's original language: the stream's own flag wins,
/// otherwise the language is compared with the title's `OriginalLanguage`.
#[uniffi::export]
pub fn audio_is_original(
    language: Option<String>,
    stream_language: Option<String>,
    flagged_original: bool,
    original_language: Option<String>,
) -> bool {
    // `language` is the engine's; when it is missing the stream's own counts, like the old rule.
    let stream = MediaStream {
        is_original: Some(flagged_original),
        language: stream_language,
        ..MediaStream::default()
    };
    original_audio::is_original(
        language.as_deref(),
        Some(&stream),
        original_language.as_deref(),
    )
}

/// `base` plus the suffix (the catalog word "(Original)") when the track is the original.
#[uniffi::export]
pub fn audio_label_with_original(
    base: String,
    language: Option<String>,
    stream_language: Option<String>,
    flagged_original: bool,
    original_language: Option<String>,
    suffix: String,
) -> String {
    if audio_is_original(
        language,
        stream_language,
        flagged_original,
        original_language,
    ) {
        format!("{base} {suffix}")
    } else {
        base
    }
}

/// The version to keep for the next episode: the one named like the previous (trimmed, case-
/// insensitive), else the one with the same resolution. `None` asks the user again. Both are
/// `MediaSource` JSON; the answer is a `MediaSource` JSON.
#[uniffi::export]
pub fn matching_next_version(previous_json: String, next_json: String) -> Option<String> {
    let previous: MediaSource = serde_json::from_str(&previous_json).ok()?;
    let next: Vec<MediaSource> = serde_json::from_str(&next_json).ok()?;
    let found = swiftly_model::MediaVersions::matching(&previous, Some(&next))?;
    serde_json::to_string(&found).ok()
}

/// The audio or subtitle delay (milliseconds) that applies when the player moves to another title:
/// the same title and the same series keep it, anything else starts at zero (`Delay.forNewTitle`).
#[uniffi::export]
pub fn delay_for_new_title(
    current_ms: i64,
    old_title: String,
    old_series: Option<String>,
    new_title: String,
    added_series: Option<String>,
) -> i64 {
    swiftly_rules::delay::Delay::for_new_title(
        swiftly_rules::delay::Delay::from_milliseconds(current_ms),
        &old_title,
        old_series.as_deref(),
        &new_title,
        added_series.as_deref(),
    )
    .milliseconds()
}

/// Automatic subtitles (`utAuto`) are on until the settings turn them off: the default a host passes when it finds no
/// stored value (the start rule and the settings page use the same one).
#[uniffi::export]
pub fn automatic_subtitles_default() -> bool {
    swiftly_playback::track_rule::AUTOMATIC_SUBTITLES_DEFAULT
}

/// The one-time migration of the subtitle language to the "automatic" switch (`utAuto`): a
/// language chosen before the switch existed never took effect, so the switch goes on once.
/// Call at every start; it does its work once. Returns the resulting `utAuto`.
#[uniffi::export]
pub fn migrate_subtitle_auto(store: Arc<dyn SettingsStore>) -> bool {
    migrate_on(Backing::Native(store))
}

/// What the core takes from the stored settings at start (the subtitle migration above and the switches the core reads
/// where no store is at hand: "Leere Serien ausblenden", "Löschen vom Server sperren"). Every host calls it once when the
/// core is created, before the first list is loaded; the settings page is not needed for a saved value to count.
#[uniffi::export]
pub fn apply_stored_settings(store: Arc<dyn SettingsStore>) {
    apply_stored_on(Backing::Native(store));
}

pub(crate) fn apply_stored_on(backing: Backing) {
    swiftly_vm::apply_stored_settings(&Settings::new(backing));
}

pub(crate) fn migrate_on(backing: Backing) -> bool {
    Settings::new(backing)
        .migrate_subtitle_auto()
        .unwrap_or(false)
}

/// Whether a player whose stream delivers no picture stops waiting and shows "Verbindung unterbrochen" with "Erneut versuchen"
/// (`swiftly_rules::stream_wait::gives_up`): `without_picture` seconds since the last picture while the title should play,
/// not reset by attempts to connect again; `data_ago` seconds since the last new bytes, `None` when unknown.
#[uniffi::export]
pub fn player_stream_gives_up(without_picture: f64, data_ago: Option<f64>) -> bool {
    swiftly_rules::stream_wait::gives_up(without_picture, data_ago)
}

/// Seconds a page with "Server ist abgetaucht" waits before it asks again by itself, after `tries` tries in a row that
/// found no server (`swiftly_vm::server_retry_after`). `server`: the whole address of the page's server, whose own word counts
/// while it starts. Only while the page is on screen and the app is in front.
#[uniffi::export(default(server = None))]
pub fn server_retry_after(tries: u32, server: Option<String>) -> f64 {
    swiftly_vm::server_retry_after(tries, server.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingValue;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Mem(Mutex<HashMap<String, SettingValue>>);
    impl SettingsStore for Mem {
        fn get(&self, key: String) -> Option<SettingValue> {
            self.0.lock().unwrap().get(&key).cloned()
        }
        fn set(&self, key: String, value: SettingValue) {
            self.0.lock().unwrap().insert(key, value);
        }
        fn remove(&self, key: String) {
            self.0.lock().unwrap().remove(&key);
        }
        fn keys(&self) -> Vec<String> {
            self.0.lock().unwrap().keys().cloned().collect()
        }
    }

    #[test]
    fn a_language_chosen_before_the_auto_switch_turns_it_on_once() {
        let store = Arc::new(Mem::default());
        store.set(
            "utSprache".into(),
            SettingValue::Text {
                value: "deu".into(),
            },
        );
        assert!(migrate_subtitle_auto(Arc::clone(&store) as _));
        // The user switches it off again: the migration does not run twice.
        store.set("utAuto".into(), SettingValue::Bool { value: false });
        assert!(!migrate_subtitle_auto(store));
    }

    #[test]
    fn the_delete_lock_reaches_the_host_store_and_counts_after_a_restart() {
        use swiftly_model::switches;
        let store = Arc::new(Mem::default());
        let settings = Settings::new(Backing::Native(Arc::clone(&store) as _));
        settings
            .set(&swiftly_settings::keys::LOESCHEN_SPERREN, true)
            .unwrap();
        // The host keeps the plain key as a Bool (Apple: the `UserDefaults` key, Android: the SharedPreferences key).
        assert!(matches!(
            store.get("loeschenSperren".into()),
            Some(SettingValue::Bool { value: true })
        ));
        // A new process starts with the cell at its default; the start fills it from the host store.
        switches::set_server_delete_locked(false);
        apply_stored_on(Backing::Native(store));
        assert!(switches::server_delete_locked());
        switches::set_server_delete_locked(false);
    }

    #[test]
    fn cues_are_found_by_time() {
        let idx = SubtitleCueIndex::parse(
            "1\n00:00:01,000 --> 00:00:03,000\nHello\n\n2\n00:00:05,000 --> 00:00:06,000\nBye\n"
                .into(),
        );
        assert_eq!(idx.count(), 2);
        assert_eq!(idx.text_at(2.0).as_deref(), Some("Hello"));
        assert_eq!(idx.text_at(4.0), None);
    }

    #[test]
    fn the_original_tag_follows_flag_or_language() {
        assert!(audio_is_original(
            Some("ger".into()),
            None,
            false,
            Some("de".into())
        ));
        assert!(!audio_is_original(
            Some("eng".into()),
            None,
            false,
            Some("de".into())
        ));
        assert!(audio_is_original(Some("eng".into()), None, true, None));
        // The engine knows no language: the stream's own counts (old rule `language ?? stream.language`).
        assert!(audio_is_original(
            None,
            Some("jpn".into()),
            false,
            Some("ja".into())
        ));
        assert!(!audio_is_original(None, None, false, Some("ja".into())));
        // An empty engine language is a language of its own and does not fall back.
        assert!(!audio_is_original(
            Some(String::new()),
            Some("jpn".into()),
            false,
            Some("ja".into())
        ));
        assert_eq!(
            audio_label_with_original(
                "Deutsch".into(),
                Some("ger".into()),
                None,
                false,
                Some("de".into()),
                "(Original)".into()
            ),
            "Deutsch (Original)"
        );
    }

    #[test]
    fn the_next_episode_keeps_the_version_by_name_then_resolution() {
        let prev = r#"{"Id":"a","Name":"Director's Cut"}"#;
        let next = r#"[{"Id":"x","Name":"Theatrical"},{"Id":"y","Name":" director's cut "}]"#;
        let found = matching_next_version(prev.into(), next.into()).expect("match");
        assert!(found.contains("\"y\""), "{found}");
        assert!(
            matching_next_version(prev.into(), r#"[{"Id":"x","Name":"Theatrical"}]"#.into())
                .is_none()
        );
    }

    #[test]
    fn host_tracks_map_to_server_indices() {
        let streams = r#"[{"Type":"Audio","Index":1,"Language":"ger","Codec":"ac3","Channels":6},
                          {"Type":"Audio","Index":2,"Language":"eng","Codec":"aac","Channels":2}]"#;
        let t = |id: &str, lang: &str| HostTrack {
            identifier: id.into(),
            name: String::new(),
            language: Some(lang.into()),
            codec: None,
            channels: None,
        };
        let m = map_host_tracks(
            vec![t("audio/1", "ger"), t("audio/2", "eng")],
            vec![],
            streams.into(),
            vec![],
        )
        .unwrap();
        assert_eq!(m.audio, vec![Some(1), Some(2)]);
        assert!(map_host_tracks(vec![], vec![], "nope".into(), vec![]).is_err());
    }
}

/// One decimal in the writing of the app's language ("7,5" in German, "7.5" in English): the one rule
/// every platform shows a community rating through.
#[uniffi::export]
pub fn rating_text(value: f64, language: String) -> String {
    swiftly_vm::rating_text(value, &language)
}

/// A clock time ("22:41" or "10:41 PM") for epoch seconds in a zone `utc_offset` seconds from UTC, in the
/// hour style of the app's language: the one rule every platform writes "ends at" and programme times by.
#[uniffi::export]
pub fn clock_text_in_language(epoch: f64, utc_offset: i64, language: String) -> String {
    swiftly_vm::clock_text_in_language(epoch, utc_offset, &language)
}

// ---- Display rules (swiftly-rules): the shells ask, they do not decide ----

/// The home row a tile sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleHomeRail {
    /// "Weiterschauen".
    ContinueWatching,
    /// "Nächste Folge".
    NextUp,
    /// "Geladen", the titles on this device while the server does not answer.
    Downloaded,
    /// Any other row.
    Other,
}

/// What a tap on a home tile does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleTileTarget {
    /// Start playback.
    Play,
    /// Open the title's page.
    OpenTitle,
    /// Open the page of the title's series (an episode never has a page of its own).
    OpenSeries,
    /// Open the collection page (a BoxSet lists its movies).
    OpenCollection,
}

/// The target of a tap on a home tile (`swiftly_rules::tile_target`).
#[uniffi::export]
pub fn rule_tile_target(
    rail: RuleHomeRail,
    item_type: Option<String>,
    has_series: bool,
    collection_type: Option<String>,
) -> RuleTileTarget {
    use swiftly_rules::tile_target as t;
    let rail = match rail {
        RuleHomeRail::ContinueWatching => t::HomeRail::ContinueWatching,
        RuleHomeRail::NextUp => t::HomeRail::NextUp,
        RuleHomeRail::Downloaded => t::HomeRail::Downloaded,
        RuleHomeRail::Other => t::HomeRail::Other,
    };
    match t::tile_target(
        rail,
        item_type.as_deref(),
        has_series,
        collection_type.as_deref(),
    ) {
        t::TileTarget::Play => RuleTileTarget::Play,
        t::TileTarget::OpenTitle => RuleTileTarget::OpenTitle,
        t::TileTarget::OpenSeries => RuleTileTarget::OpenSeries,
        t::TileTarget::OpenCollection => RuleTileTarget::OpenCollection,
    }
}

/// Whether a stored position counts as begun ("Fortsetzen" instead of "Abspielen").
#[uniffi::export]
pub fn rule_begun(position_ticks: Option<i64>) -> bool {
    swiftly_rules::resume_label::begun(position_ticks)
}

/// The second playback resumes at, or nothing for "from the start" (`ResumePoint.since` on Apple): under a minute in,
/// or within a minute of the end, does not count. The tile menu words "Fortsetzen"/"Abspielen" from it as iOS
/// `TileMenu` does with `item.resumeFrom`.
#[uniffi::export]
pub fn rule_resume_from(
    position_seconds: Option<f64>,
    runtime_seconds: Option<f64>,
) -> Option<f64> {
    swiftly_playback::resume_point::since(position_seconds, runtime_seconds)
}

/// Whether a title that is at the end of its file closes the player (`swiftly_rules::episodes_end::closes_at_end`), for
/// a shell that ticks its own player: `reached` is the last position really played or jumped to, `follows` whether a next
/// episode exists, `kept_open` whether a menu is open or a finger is on the timeline.
#[uniffi::export]
pub fn rule_closes_at_end(reached: f64, length: f64, follows: bool, kept_open: bool) -> bool {
    use swiftly_rules::episodes_end::{TitleEnd, closes_at_end};
    closes_at_end(&TitleEnd {
        reached,
        length,
        live: false,
        follows,
        kept_open,
    })
}

/// Whole hours and minutes left for "noch ...", or nothing without runtime or position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct RuleRemaining {
    /// Whole hours.
    pub hours: i64,
    /// Minutes (1 to 59 when there are no hours).
    pub minutes: i64,
}

/// See [`RuleRemaining`].
#[uniffi::export]
pub fn rule_remaining(
    total_seconds: Option<f64>,
    since_seconds: Option<f64>,
) -> Option<RuleRemaining> {
    swiftly_rules::resume_label::remaining_parts(total_seconds, since_seconds)
        .map(|(hours, minutes)| RuleRemaining { hours, minutes })
}

/// The age rating as a badge text: a plain number reads as `from_age` (the shell words it
/// "ab N"), other text stands as it is.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleAgeBadge {
    /// The rating text or number.
    pub text: String,
    /// A plain number: word it "ab N".
    pub from_age: bool,
}

/// See [`RuleAgeBadge`].
#[uniffi::export]
pub fn rule_age_badge(raw: Option<String>) -> Option<RuleAgeBadge> {
    use swiftly_rules::info_line::{AgeBadge, age_badge};
    age_badge(raw.as_deref()).map(|b| match b {
        AgeBadge::FromAge(text) => RuleAgeBadge {
            text,
            from_age: true,
        },
        AgeBadge::Text(text) => RuleAgeBadge {
            text,
            from_age: false,
        },
    })
}

/// Year, runtime and up to two genres in one line; `runtime_text` is already worded.
#[uniffi::export]
pub fn rule_secondary_line(
    year: Option<i64>,
    runtime_text: Option<String>,
    genres: Vec<String>,
) -> String {
    swiftly_rules::info_line::secondary_line(year, runtime_text.as_deref(), &genres)
}

/// The steps of the landscape picture chain as their log names, first to last.
#[uniffi::export]
pub fn rule_landscape_steps(plex: bool, has_series: bool) -> Vec<String> {
    swiftly_rules::row_image::landscape_steps(plex, has_series)
        .into_iter()
        .map(|s| s.source().to_string())
        .collect()
}

#[cfg(test)]
mod display_rule_tests {
    use super::*;

    #[test]
    fn tap_targets() {
        assert_eq!(
            rule_tile_target(
                RuleHomeRail::ContinueWatching,
                Some("Episode".into()),
                true,
                None
            ),
            RuleTileTarget::Play
        );
        assert_eq!(
            rule_tile_target(RuleHomeRail::NextUp, Some("Episode".into()), true, None),
            RuleTileTarget::OpenSeries
        );
        assert_eq!(
            rule_tile_target(RuleHomeRail::Downloaded, Some("Movie".into()), false, None),
            RuleTileTarget::Play
        );
        assert_eq!(
            rule_tile_target(RuleHomeRail::Other, Some("Movie".into()), false, None),
            RuleTileTarget::OpenTitle
        );
        assert_eq!(
            rule_tile_target(RuleHomeRail::Other, Some("BoxSet".into()), false, None),
            RuleTileTarget::OpenCollection
        );
    }

    #[test]
    fn resume_and_age() {
        assert!(rule_begun(Some(5)) && !rule_begun(None));
        // A 2 min clip stopped at 30 s or at 1:30 plays from the start; 20 min into an hour resumes.
        assert_eq!(rule_resume_from(Some(30.0), Some(120.0)), None);
        assert_eq!(rule_resume_from(Some(90.0), Some(120.0)), None);
        assert_eq!(rule_resume_from(Some(1200.0), Some(3600.0)), Some(1200.0));
        assert_eq!(rule_resume_from(Some(1200.0), None), Some(1200.0));
        assert_eq!(
            rule_remaining(Some(3600.0), Some(3000.0)),
            Some(RuleRemaining {
                hours: 0,
                minutes: 10
            })
        );
        assert_eq!(
            rule_age_badge(Some("12".into())),
            Some(RuleAgeBadge {
                text: "12".into(),
                from_age: true
            })
        );
        assert_eq!(
            rule_age_badge(Some("PG".into())).map(|b| b.from_age),
            Some(false)
        );
        assert_eq!(
            rule_secondary_line(Some(2020), None, vec!["A".into(), "B".into(), "C".into()]),
            "2020 · A, B"
        );
        assert_eq!(rule_landscape_steps(false, false).len(), 4);
    }
}

/// The poster address of one title, by the core's rule (`ImageSelection::portrait`): the tagged poster, the series
/// poster for an episode, the named fallback pictures, then the untagged poster for media types. The host calls this where
/// its own tag lookup found nothing, so a title without a picture tag shows the same poster as on the other platforms.
/// `item_json` is the item in the server's own wire format. `None` for a bad item, a bad base address or no picture.
#[uniffi::export]
pub fn rule_poster_address(
    item_json: String,
    base: String,
    token: String,
    kind: swiftly_jellyfin::ServerKind,
    max_height: i64,
) -> Option<String> {
    let item: swiftly_model::Item = serde_json::from_str(&item_json).ok()?;
    let base = url::Url::parse(&base).ok()?;
    let addresses = swiftly_images::ImageAddress::new(base, Some(token), kind);
    swiftly_images::ImageSelection::portrait(&item, &addresses, max_height).map(|u| u.to_string())
}

#[cfg(test)]
mod poster_address_tests {
    use super::*;

    fn address(json: &str, kind: swiftly_jellyfin::ServerKind) -> Option<String> {
        rule_poster_address(json.into(), "https://s.test/".into(), "T".into(), kind, 480)
    }

    #[test]
    fn a_title_without_a_picture_tag_still_gets_its_poster_address() {
        let url = address(
            r#"{"Id":"m1","Name":"Film","Type":"Movie"}"#,
            swiftly_jellyfin::ServerKind::Jellyfin,
        )
        .expect("untagged poster for a movie");
        assert!(url.contains("/Items/m1/Images/Primary"), "{url}");
        assert!(!url.contains("tag="), "{url}");
    }

    #[test]
    fn a_tagged_poster_keeps_its_tag_and_a_folder_gets_none() {
        let url = address(
            r#"{"Id":"m2","Name":"Film","Type":"Movie","ImageTags":{"Primary":"abc"}}"#,
            swiftly_jellyfin::ServerKind::Jellyfin,
        )
        .unwrap();
        assert!(url.contains("tag=abc"), "{url}");
        assert_eq!(
            address(
                r#"{"Id":"f1","Name":"Ordner","Type":"Folder"}"#,
                swiftly_jellyfin::ServerKind::Jellyfin
            ),
            None
        );
        assert_eq!(
            address("not json", swiftly_jellyfin::ServerKind::Jellyfin),
            None
        );
    }
}

// ---- Quality by network ----

/// The kind of network the device is on. Apple: `NWPath.usesInterfaceType(.cellular)`; Android: no
/// `NET_CAPABILITY_NOT_METERED` or `TRANSPORT_CELLULAR`. Desktop and TV always say `Wifi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleNetworkKind {
    /// Wi-Fi, Ethernet or any unmetered link.
    Wifi,
    /// Mobile data.
    Mobile,
}

/// The bitrate limit a playback request reports on `network` (see `swiftly_rules::playback_levels::max_bitrate`):
/// `mobile_megabit` of -1 means "as on Wi-Fi".
#[uniffi::export]
pub fn max_bitrate(
    network: RuleNetworkKind,
    always_direct_play: bool,
    wifi_megabit: i64,
    mobile_megabit: i64,
) -> i64 {
    use swiftly_rules::playback_levels::NetworkKind;
    swiftly_rules::playback_levels::max_bitrate(
        match network {
            RuleNetworkKind::Wifi => NetworkKind::Wifi,
            RuleNetworkKind::Mobile => NetworkKind::Mobile,
        },
        always_direct_play,
        wifi_megabit,
        mobile_megabit,
    )
}
