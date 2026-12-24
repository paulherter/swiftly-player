#![allow(missing_docs)]
//! The playback state of the old Android facade (`Kern`'s `Playback`): the plan of the open title with its tracks,
//! chapters and trickplay, answered as the finished JSON the Compose player parses (`playbackOpen`, `tracksSelect`,
//! `trackNames`, `audioFromHand`, `subtitleFromHand`, `subtitleFiles`, `chapter*`, `trickplay*`). The plan comes from
//! the same `play_start` the new player uses; the decisions are the track rules and chapter rules of the packages.
//! Jellyfin and Emby accounts; Plex stays on the Swift path.
// l10n:key-fns row*

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::json;
use swiftly_images::{ImageKind as Art, ImageMetric};
use swiftly_jellyfin::TrackIndices;
use swiftly_l10n::Translator;
use swiftly_model::{DeliveryMethod, MediaSource, MediaStream};
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_playback::device_profile::Flavour;
use swiftly_playback::original_audio;
use swiftly_playback::track_label::{self, LabelText, codec_name_value, codec_name_value_vlc_id};
use swiftly_playback::track_mapping::{PlayerTrack, SubtitleFile, TrackImprint, TrackMapping};
use swiftly_playback::track_rule::{
    self, Choice, LanguageWishes, OriginalStep, Subtitle, SubtitleInput,
};
use swiftly_playback::video_decoders::VideoDecoders;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_rules::chapter::{Chapter, ChapterBar};
use swiftly_rules::playback_levels::bitrate_limit_of;

use crate::account::AccountRef;
use crate::home::{Client, Source, build_source};
use crate::host::Host;
use crate::language_names::LabelWords;
use crate::play_display::{PlayDisplay, play_display};
use crate::player_start::{
    NextSource, ReadyStart, StartAnswer, StartRequest, StartSettings, play_start,
};
use crate::plex::ImageAddresses;

/// One track as the engine reports it (`TrackInput`).
#[derive(Deserialize)]
struct TrackInput {
    id: i64,
    #[serde(rename = "kennung", default)]
    identifier: String,
    #[serde(default)]
    name: String,
    #[serde(rename = "sprache")]
    language: Option<String>,
    fourcc: Option<i64>,
    #[serde(rename = "kanaele")]
    channels: Option<i64>,
}

impl TrackInput {
    /// libVLC 3 names tracks "Track 1 - [English]"; the language is in the brackets.
    fn bracket_language(name: &str) -> Option<String> {
        let inner = name.strip_suffix(']')?;
        let (_, inner) = inner.rsplit_once('[')?;
        (!inner.is_empty()).then(|| inner.to_owned())
    }

    fn track(&self) -> PlayerTrack {
        let language = self
            .language
            .clone()
            .filter(|l| !l.is_empty())
            .or_else(|| Self::bracket_language(&self.name));
        let codec = self
            .fourcc
            .filter(|f| *f != 0)
            .and_then(|f| codec_name_value_vlc_id(f as u32));
        PlayerTrack {
            identifier: self.identifier.clone(),
            name: self.name.clone(),
            language,
            codec,
            channels: self.channels.filter(|c| *c > 0),
        }
    }
}

fn tracks(json: &str) -> Vec<TrackInput> {
    serde_json::from_str(json).unwrap_or_default()
}

fn memory(store: &str) -> HashMap<String, String> {
    serde_json::from_str(store).unwrap_or_default()
}

/// What `tracksSelect` and the hand choices keep for the reports and later calls.
#[derive(Default, Clone)]
pub(crate) struct Chosen {
    pub(crate) audio: Option<i64>,
    pub(crate) subtitle: Option<i64>,
    /// A subtitle file chosen but not yet reported by the engine.
    pub(crate) opened: Option<i64>,
}

pub(crate) struct State {
    pub(crate) always_direct_play: bool,
    pub(crate) megabit: i64,
    pub(crate) server_extracts_text: bool,
    pub(crate) no_dolby_vision_decoder: bool,
    /// What `MediaCodecList` says the device decodes (default: not reported).
    pub(crate) video_decoders: VideoDecoders,
    /// The title whose start the device's decoder refused: its plan is a server transcode (once per title).
    pub(crate) decoder_refused: Option<String>,
    pub(crate) downloads: String,
    pub(crate) without_network: bool,
    pub(crate) ready: Option<ReadyStart>,
    pub(crate) display: Option<PlayDisplay>,
    pub(crate) files: Vec<SubtitleFile>,
    pub(crate) chapters: Vec<Chapter>,
    pub(crate) chosen: Chosen,
    pub(crate) ordered: Option<(String, TrackIndices)>,
    /// An audio track the next plan must ask the server for (`AudioStreamIndex`): the player cannot switch to it by itself.
    pub(crate) reload_audio: Option<i64>,
    /// The sound formats the device decodes (core codec keys, see [`audio_codec_key`]); `None`: not reported, nothing is asked for.
    pub(crate) audio_decoders: Option<Vec<String>>,
    /// What the host's start choice rests on: the language setting, the language of the device and the remembered tracks.
    pub(crate) audio_start: AudioStart,
    pub(crate) live: crate::legacy_playback_run::Live,
    pub(crate) without_next: bool,
    /// The last tech-badge measurement (`Kern._counter`); `tech_fixed` clears it.
    pub(crate) counter: Option<swiftly_rules::counter::Counter>,
    /// What the engine reports about a stored file it plays (`file_tracks_set`): a file on the device has no server
    /// description, so the tech badge describes these real tracks. Cleared when another title opens.
    pub(crate) stored_file: Option<StoredFile>,
}

/// The real tracks of a stored file as its engine reads them (`LegacyPlayback::file_tracks_set`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredFile {
    /// The picture track: codec in the server's spelling (`h264`), size, frame rate.
    pub video: MediaStream,
    /// The sound track that plays; `None` without one.
    pub audio: Option<MediaStream>,
    /// The file's size in bytes.
    pub size: Option<i64>,
}

/// The open title of one account.
pub struct LegacyPlayback<T: HttpTransport + 'static> {
    pub(crate) transport: Arc<T>,
    pub(crate) host: Host,
    pub(crate) account: AccountRef,
    /// The Jellyfin client; `None` for Plex (no trickplay sheets there).
    pub(crate) client: Option<Arc<Client<T>>>,
    pub(crate) addresses: ImageAddresses,
    pub(crate) words: LabelWords,
    pub(crate) state: Mutex<State>,
    pub(crate) run: Arc<crate::legacy_playback_run::Run>,
}

#[derive(Serialize)]
struct NextOut {
    id: String,
    name: String,
    #[serde(rename = "kuerzel")]
    abbreviation: String,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
}

#[derive(Serialize)]
struct PlanOut {
    url: String,
    lossless: bool,
    #[serde(rename = "methode")]
    method: String,
    #[serde(rename = "titel")]
    title: String,
    #[serde(rename = "untertitel")]
    subtitle: String,
    #[serde(rename = "naechste")]
    next: bool,
    #[serde(rename = "dateizeile", skip_serializing_if = "Option::is_none")]
    file_row: Option<String>,
    #[serde(rename = "serie", skip_serializing_if = "Option::is_none")]
    series: Option<String>,
    #[serde(rename = "kuerzel", skip_serializing_if = "Option::is_none")]
    abbreviation: Option<String>,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    #[serde(rename = "itemId")]
    item_id: String,
    episode: bool,
    #[serde(rename = "serieId", skip_serializing_if = "Option::is_none")]
    series_id: Option<String>,
    #[serde(rename = "staffelId", skip_serializing_if = "Option::is_none")]
    season_id: Option<String>,
    #[serde(rename = "kopfzeile")]
    header_line: String,
    #[serde(rename = "staffelNr", skip_serializing_if = "Option::is_none")]
    season_number: Option<i64>,
    #[serde(rename = "folgeNr", skip_serializing_if = "Option::is_none")]
    episode_number: Option<i64>,
    #[serde(rename = "nebenzeile", skip_serializing_if = "Option::is_none")]
    secondary_line: Option<String>,
    #[serde(rename = "marken")]
    marks: Vec<f64>,
    #[serde(rename = "softwareDekoder")]
    software_decoder: bool,
    #[serde(rename = "naechsteFolge", skip_serializing_if = "Option::is_none")]
    next_episode: Option<NextOut>,
    #[serde(rename = "kartenbild", skip_serializing_if = "Option::is_none")]
    card_image: Option<String>,
    #[serde(rename = "dolbyVision", skip_serializing_if = "Option::is_none")]
    dolby_vision: Option<i64>,
    #[serde(rename = "audioCodec", skip_serializing_if = "Option::is_none")]
    audio_codec: Option<String>,
}

fn json<V: Serialize>(v: &V) -> Result<String, ErrorKind> {
    serde_json::to_string(v).map_err(|e| ErrorKind::Decoding(e.to_string()))
}

fn stream_of<'a>(streams: &'a [MediaStream], kind: &str, index: i64) -> Option<&'a MediaStream> {
    streams
        .iter()
        .find(|s| s.type_.as_deref() == Some(kind) && s.index == Some(index))
}

/// The inputs of the start's audio choice that live in the host (settings, device, memory per title).
#[derive(Default, Clone)]
pub(crate) struct AudioStart {
    pub(crate) wish: String,
    pub(crate) device: String,
    pub(crate) memory: String,
}

/// A sound format as the decoder list names it: lower case, the aliases of one format joined.
pub(crate) fn audio_codec_key(codec: &str) -> String {
    let c = codec.to_lowercase();
    match c.as_str() {
        "aac_latm" => "aac".to_owned(),
        "dca" => "dts".to_owned(),
        _ if c.starts_with("pcm_") => "pcm".to_owned(),
        _ => c,
    }
}

/// The track the viewer wants at the start (remembered pick, language, order, server default; the player's tracks do not
/// narrow it) when the device cannot decode it, else `None`. The first stream is then asked for with that track
/// (`AudioStreamIndex`) instead of the player quietly taking another one. Without a decoder list nothing is asked for.
pub(crate) fn audio_start_reload(
    streams: &[MediaStream],
    remembered: Option<&TrackImprint>,
    wishes: &LanguageWishes<'_>,
    server_default: Option<i64>,
    ordered: Option<i64>,
    decoders: Option<&[String]>,
) -> Option<i64> {
    let decoders = decoders?;
    let want = track_rule::audio_pick(
        streams,
        remembered,
        wishes,
        server_default,
        ordered,
        &|_| true,
    )?
    .index?;
    // l10n:keep (Jellyfin stream type)
    let stream = stream_of(streams, "Audio", want)?;
    let key = audio_codec_key(stream.codec.as_deref()?);
    (!decoders.contains(&key)).then_some(want)
}

/// One row of the server's audio list.
#[derive(Serialize, Debug, PartialEq, Eq)]
struct ServerAudio {
    index: i64,
    text: String,
    current: bool,
}

/// The server's audio tracks of a version, named like the track menu names them (language, codec, channels, "original").
/// The one that plays is `current`; with none known, the server's default is not guessed here.
fn server_audio(
    streams: &[MediaStream],
    current: Option<i64>,
    original: Option<&str>,
    words: &LabelWords,
) -> Vec<ServerAudio> {
    streams
        .iter()
        // l10n:keep (Jellyfin stream type)
        .filter(|f| f.type_.as_deref() == Some("Audio"))
        .filter_map(|f| {
            let index = f.index?;
            let own = track_label::audio(
                f.language.as_deref(),
                codec_name_value(f.codec.as_deref()).as_deref(),
                f.channels,
                words,
            );
            let name = own.unwrap_or_else(|| f.title.clone().unwrap_or_default());
            let text = original_audio::label(
                &name,
                f.language.as_deref(),
                Some(f),
                original,
                &words.original_suffix(),
            );
            Some(ServerAudio {
                index,
                text,
                current: current == Some(index),
            })
        })
        .collect()
}

impl<T: HttpTransport + 'static> LegacyPlayback<T> {
    pub fn new(
        transport: &Arc<T>,
        host: &Host,
        account: &AccountRef,
        desk: Arc<crate::ReportDesk>,
    ) -> Result<Self, ErrorKind> {
        let source = build_source(transport, host, account)?;
        let addresses = source
            .image_addresses()
            .ok_or(ErrorKind::NotAuthenticated)?;
        let client = match source {
            Source::Jellyfin(client) | Source::Engine(client, _) => Some(client),
            _ => None,
        };
        Ok(Self {
            transport: Arc::clone(transport),
            host: host.clone(),
            account: account.clone(),
            client,
            addresses,
            words: LabelWords::new(host.locale.clone()),
            state: Mutex::new(State {
                always_direct_play: true,
                megabit: 0,
                server_extracts_text: false,
                no_dolby_vision_decoder: false,
                video_decoders: VideoDecoders::default(),
                decoder_refused: None,
                downloads: "[]".into(),
                without_network: false,
                ready: None,
                display: None,
                files: Vec::new(),
                chapters: Vec::new(),
                chosen: Chosen::default(),
                ordered: None,
                reload_audio: None,
                audio_decoders: None,
                audio_start: AudioStart::default(),
                live: crate::legacy_playback_run::Live::new(),
                without_next: false,
                counter: None,
                stored_file: None,
            }),
            run: Arc::new(crate::legacy_playback_run::Run::new(desk)),
        })
    }

    /// Moves the core's own clock on by `ms` without waiting (for tests that must pass the five-second ramp after opening).
    #[doc(hidden)]
    pub fn advance_clock(&self, ms: u64) {
        self.run.advance(ms);
    }

    pub(crate) fn locked<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The speed and subtitle-offset rows of the player menu, built by the same function as [`crate::PlayerVm::menu`]
    /// ([`crate::player_menu::build`]): every platform lists the same speeds and steps. `tempo` is the speed the host plays at,
    /// `offset_ms` the subtitle offset it applies (positive: the text comes later).
    pub fn menu(&self, tempo: f32, offset_ms: i64) -> crate::PlayerMenu {
        crate::player_menu::build(tempo, offset_ms, self.host.locale.language())
    }

    /// The offset after one step button (`step_ms` from the menu's rows): clamped and rounded like the player view model.
    pub fn menu_offset_step(&self, offset_ms: i64, step_ms: i32) -> i64 {
        crate::player_menu::stepped(offset_ms, step_ms).milliseconds()
    }

    /// The offset remembered for a title (`title` is the item id); `memory_json` is the host's stored dictionary
    /// (title to milliseconds).
    pub fn menu_offset_remembered(&self, memory_json: &str, title: &str) -> Option<i64> {
        crate::player_menu::remembered(&offset_memory(memory_json), title).map(|d| d.milliseconds())
    }

    /// The memory dictionary after the title's offset changed; zero removes the entry.
    pub fn menu_offset_remember(&self, memory_json: &str, title: &str, offset_ms: i64) -> String {
        let mut all = offset_memory(memory_json);
        crate::player_menu::write(
            &mut all,
            title,
            swiftly_rules::delay::Delay::from_milliseconds(offset_ms),
        );
        serde_json::to_string(&all).unwrap_or_default()
    }

    /// `Kern.playbackSelection`.
    pub fn playback_selection(&self, always_direct_play: bool, megabit: i64) {
        self.locked(|s| {
            s.always_direct_play = always_direct_play;
            s.megabit = megabit;
        });
    }

    /// The downloads list (`liste.json`) and whether there is no network: where "next episode" comes from.
    pub fn set_downloads(&self, list: &str, without_network: bool) {
        self.locked(|s| {
            s.downloads = list.to_owned();
            s.without_network = without_network;
        });
    }

    /// `Kern.subtitleLookReport`: with "keep the file's style" off the server hands ASS out as SRT.
    pub fn set_server_extracts_text(&self, on: bool) {
        self.locked(|s| s.server_extracts_text = on);
    }

    /// The device has no Dolby Vision decoder (`MediaCodecList`): profile 5 is then planned as a server transcode.
    pub fn set_no_dolby_vision_decoder(&self, on: bool) {
        self.locked(|s| s.no_dolby_vision_decoder = on);
    }

    /// The video decoders of the device (`MediaCodecList`, asked once by the host): a title none of them decodes is planned as a
    /// server transcode ([`swiftly_playback::video_decoders`]). `entries` are `(codec, ten_bit, max width, max height)`; an
    /// empty list means the device decodes no video of the codecs the core knows.
    pub fn set_video_decoders(&self, entries: &[(String, bool, u32, u32)]) {
        let decoders = entries
            .iter()
            .fold(VideoDecoders::probed(), |all, (codec, ten_bit, w, h)| {
                all.with(codec, *ten_bit, *w, *h)
            });
        self.locked(|s| s.video_decoders = decoders);
    }

    /// The sound formats the device decodes (core codec names such as `aac`, `eac3`, `truehd`), asked once. A title whose wanted
    /// audio track is none of them is planned with that track from the start (`AudioStreamIndex`).
    pub fn set_audio_decoders(&self, codecs: &[String]) {
        self.locked(|s| {
            s.audio_decoders = Some(codecs.iter().map(|c| audio_codec_key(c)).collect())
        });
    }

    /// What the start's audio choice rests on, set before each open: the language setting, the language of the device and the
    /// remembered tracks per title (JSON).
    pub fn set_audio_start(&self, wish: &str, device: &str, memory: &str) {
        self.locked(|s| {
            s.audio_start = AudioStart {
                wish: wish.to_owned(),
                device: device.to_owned(),
                memory: memory.to_owned(),
            }
        });
    }

    /// A group plays without a next episode (`_withoutNext`).
    pub fn set_without_next(&self, on: bool) {
        self.locked(|s| s.without_next = on);
    }

    /// The running title as an order for another device (`playHandOver`): item, version, the audio and
    /// subtitle track (Jellyfin indices, `-1` off) that play now. `None` when nothing is open.
    pub fn hand_over_order(&self) -> Option<(String, Option<String>, Option<i64>, i64)> {
        self.locked(|s| {
            let r = s.ready.as_ref()?;
            Some((
                r.item.id.clone(),
                r.plan.media_source_id.clone(),
                s.chosen.audio.or(r.audio),
                s.chosen.subtitle.unwrap_or(r.subtitle),
            ))
        })
    }

    /// Tracks sent with the title from another client (`playArrived`); other titles ignore them.
    pub fn set_ordered(&self, item_id: &str, audio: Option<i64>, subtitle: Option<i64>) {
        self.locked(|s| s.ordered = Some((item_id.to_owned(), TrackIndices { audio, subtitle })));
    }

    /// The subtitle a host switches on at the next load of this title, by the server's stream index (the track the subtitle
    /// search added; `None` takes the order back). The audio of an earlier order stays. The same order as one from
    /// another client: the plan carries it and `tracks_select` maps it to the player's track, whatever the track is called.
    pub fn order_subtitle(&self, item_id: &str, subtitle: Option<i64>) {
        self.locked(|s| s.ordered = Some(order_with_subtitle(s.ordered.take(), item_id, subtitle)));
    }

    /// The plan of a title without setting anything (`playbackFetch`): the old playback stays until a new one is installed.
    pub(crate) async fn fetch(
        &self,
        id: &str,
        source_id: &str,
    ) -> Result<(ReadyStart, PlayDisplay), ErrorKind> {
        let (
            always,
            megabit,
            extracts,
            no_dv,
            decoders,
            refused,
            downloads,
            without_network,
            ordered,
        ) = self.locked(|s| {
            (
                s.always_direct_play,
                s.megabit,
                s.server_extracts_text,
                s.no_dolby_vision_decoder,
                s.video_decoders,
                s.decoder_refused.as_deref() == Some(id),
                s.downloads.clone(),
                s.without_network,
                s.ordered
                    .clone()
                    .filter(|(item, _)| item == id)
                    .map(|(_, t)| t),
            )
        });
        let request = StartRequest {
            item_id: id.to_owned(),
            source_id: (!source_id.is_empty()).then(|| source_id.to_owned()),
            since: None,
            flavour: Flavour::Media3,
            hardware_av1: false,
            no_dolby_vision_decoder: no_dv,
            video_decoders: decoders,
            decoder_refused: refused,
            ask_versions: false,
            downloaded: None,
            ordered,
            account_key: Some(self.account.storage_key()),
            settings: StartSettings {
                audio_language: String::new(),
                subtitle_language: String::new(),
                automatic_subtitles: false,
                device_language: None,
                max_bitrate: bitrate_limit_of(always, megabit),
                buffer_level: BufferLevel::Normal,
                frame_rate_match: false,
                server_extracts_text: extracts,
            },
            next: NextSource::Rule {
                downloads: serde_json::from_str(&downloads).unwrap_or_default(),
                without_network,
            },
        };
        let answer = play_start(
            Arc::clone(&self.transport),
            &self.host,
            &self.account,
            &request,
            None,
        )
        .await?;
        let mut ready = match answer {
            StartAnswer::Ready(r) => *r,
            StartAnswer::Failed(kind) => return Err(kind),
            _ => return Err(ErrorKind::Decoding("the server names no source".into())),
        };
        if self.locked(|s| s.without_next) {
            ready.next = None;
        }
        // The viewer picked an audio track the player cannot switch to itself, or the track he wants from the start is one the
        // device cannot decode: the server delivers that very track, so the first stream carries it.
        let start_audio = self.locked(|s| {
            let picked = s.reload_audio.take();
            let ordered_audio = s
                .ordered
                .as_ref()
                .filter(|(item, _)| item == id)
                .and_then(|(_, t)| t.audio);
            picked.or_else(|| {
                let streams = ready
                    .plan
                    .source
                    .as_ref()
                    .and_then(|m| m.media_streams.clone())
                    .unwrap_or_default();
                let all = memory(&s.audio_start.memory);
                let title = self.title_key(&ready);
                let device = Some(s.audio_start.device.as_str()).filter(|d| !d.is_empty());
                audio_start_reload(
                    &streams,
                    track_rule::read_audio(&all, &title).as_ref(),
                    &LanguageWishes {
                        setting: &s.audio_start.wish,
                        device,
                        original: OriginalStep::On(ready.item.original_language.as_deref()),
                    },
                    ready
                        .plan
                        .source
                        .as_ref()
                        .and_then(|m| m.default_audio_stream_index),
                    ordered_audio,
                    s.audio_decoders.as_deref(),
                )
            })
        });
        if let Some(audio) = start_audio
            && let Some(again) = crate::player_start::play_replan_audio(
                Arc::clone(&self.transport),
                &self.host,
                &self.account,
                id,
                Flavour::Media3,
                bitrate_limit_of(always, megabit),
                &ready.plan,
                &ready.streams,
                audio,
                ready.subtitle,
            )
            .await
        {
            if again.source.is_some() {
                ready.source = again.source.clone();
            }
            ready.plan = again;
        }
        let display = play_display(
            &ready.item,
            ready.plan.method,
            ready.plan.source.as_ref(),
            ready.next.as_ref(),
            Some(&self.addresses.now()),
            self.host.locale.clone(),
        );
        Ok((ready, display))
    }

    /// Makes `ready` the open title (`_playback = w`), tracks and subtitle files new.
    pub(crate) fn install(&self, ready: ReadyStart, display: PlayDisplay) {
        // The sleep timer is the user's: it outlives the next episode, but "end of the episode" ends with its episode.
        let new_title = self.locked(|s| {
            s.ready
                .as_ref()
                .is_none_or(|old| old.item.id != ready.item.id)
        });
        if new_title {
            self.run.with(|r| {
                if r.sleep_end {
                    r.sleep = None;
                }
                r.sleep_end = false;
            });
        }
        self.locked(|s| {
            s.files = ready.subtitle_files.clone();
            s.chapters = ChapterBar::usable(&ready.chapters);
            s.chosen = Chosen::default();
            s.live = crate::legacy_playback_run::Live::new();
            s.display = Some(display);
            s.ready = Some(ready);
            s.stored_file = None;
        });
    }

    /// `Kern.playbackOpen`: the plan of a title, as the old `PlayPlanResponse`.
    pub async fn open(&self, id: &str, source_id: &str) -> Result<String, ErrorKind> {
        let (ready, display) = self.fetch(id, source_id).await?;
        let text = self.plan_json(&ready, &display)?;
        self.run.reset_switch();
        self.install(ready, display);
        Ok(text)
    }

    /// `Kern.playbackFromTheSlab`: a stored file plays **before any server**, so no timeout waits on a plane. `entries` is the
    /// download's list entry (JSON), `path` the file, `image` the stored picture for the media controls (empty: none). Sections
    /// and the next episode are there as far as they are known without a server; `look_up` brings the rest.
    pub fn open_slab(&self, entries: &str, path: &str, image: &str) -> Result<String, ErrorKind> {
        let p: swiftly_downloads::DownloadItem =
            serde_json::from_str(entries).map_err(|e| ErrorKind::Decoding(e.to_string()))?;
        let list: Vec<swiftly_downloads::DownloadItem> =
            self.locked(|s| serde_json::from_str(&s.downloads).unwrap_or_default());
        let next = crate::offline_spec::offline_next(&p.id, &list)
            .map(swiftly_downloads::DownloadItem::as_item);
        let item = p.as_item();
        let plan = swiftly_playback::playback_plan::PlaybackPlan::from_slab(
            &file_url(path),
            p.container.as_deref(),
            p.source.as_deref(),
            p.video_codec.as_deref(),
        );
        let ready = ReadyStart {
            track_title: track_rule::title_key(
                item.series_id.as_deref(),
                &item.id,
                Some(&self.account.storage_key()),
            ),
            plan,
            item,
            start_at: 0.0,
            source: None,
            streams: crate::subtitle_sidecar::streams(&std::path::PathBuf::from(
                [path, ".untertitel"].concat(),
            )),
            audio: None,
            subtitle: -1,
            subtitle_files: slab_subtitle_files(path),
            sections: p.sections.clone().unwrap_or_default(),
            chapters: Vec::new(),
            trickplay: None,
            server: String::new(),
            next,
            display: PlayDisplay::default(),
        };
        let mut display = self.display_of(&ready);
        if !image.is_empty() {
            display.image = Some(image.to_owned());
        }
        let text = self.plan_json(&ready, &display)?;
        self.run.reset_switch();
        self.install(ready, display);
        Ok(text)
    }

    fn display_of(&self, ready: &ReadyStart) -> PlayDisplay {
        play_display(
            &ready.item,
            ready.plan.method,
            ready.source.as_ref(),
            ready.next.as_ref(),
            Some(&self.addresses.now()),
            self.host.locale.clone(),
        )
    }

    /// `Kern.playbackLookUp`: next episode and sections of a title that opened from disk, from the server. Answer: the new plan
    /// (as `open`), empty when nothing changed, the title is not a stored file, or another title opened meanwhile.
    pub async fn look_up(&self) -> String {
        let (item, key, downloads, without_network, no_next, stored) = self
            .locked(|s| {
                let r = s
                    .ready
                    .as_ref()
                    .filter(|r| r.plan.url.starts_with("file:"))?;
                let list: Vec<swiftly_downloads::DownloadItem> =
                    serde_json::from_str(&s.downloads).unwrap_or_default();
                let stored = list
                    .iter()
                    .find(|d| d.id == r.item.id)
                    .and_then(|d| d.sections.clone());
                Some((
                    r.item.clone(),
                    r.item.id.clone(),
                    list,
                    s.without_network,
                    s.without_next,
                    stored,
                ))
            })
            .map_or(
                (None, String::new(), Vec::new(), false, false, None),
                |(a, b, c, d, e, f)| (Some(a), b, c, d, e, f),
            );
        let Some(item) = item else {
            return String::new();
        };
        let next = if no_next || item.kind() != swiftly_model::ItemKind::Episode {
            None
        } else {
            let rule = NextSource::Rule {
                downloads,
                without_network,
            };
            crate::player_start::play_next(
                Arc::clone(&self.transport),
                &self.host,
                &self.account,
                &item,
                &rule,
            )
            .await
            .ok()
            .flatten()
        };
        let sections = swiftly_downloads::DownloadRules::sections(stored, || async {
            crate::player_start::play_sections(
                Arc::clone(&self.transport),
                &self.host,
                &self.account,
                &key,
            )
            .await
            .unwrap_or_default()
        })
        .await;
        let changed = self.locked(|s| {
            let Some(r) = s.ready.as_mut().filter(|r| r.item.id == key) else {
                return false;
            };
            let mut changed = false;
            if no_next || r.item.kind() != swiftly_model::ItemKind::Episode {
            } else if r.next.as_ref().map(|n| &n.id) != next.as_ref().map(|n| &n.id) {
                r.next = next;
                changed = true;
            }
            if r.sections != sections {
                r.sections = sections;
                changed = true;
            }
            changed
        });
        if !changed {
            return String::new();
        }
        let Some((ready, old)) = self.locked(|s| s.ready.clone().zip(s.display.clone())) else {
            return String::new();
        };
        let mut display = self.display_of(&ready);
        display.image = old.image;
        let text = self.plan_json(&ready, &display).unwrap_or_default();
        self.locked(|s| s.display = Some(display));
        text
    }

    pub(crate) fn plan_json(
        &self,
        ready: &ReadyStart,
        d: &PlayDisplay,
    ) -> Result<String, ErrorKind> {
        let item = &ready.item;
        json(&PlanOut {
            url: ready.plan.url.clone(),
            lossless: ready.plan.is_lossless(),
            method: ready.plan.method.raw_value().to_owned(),
            title: item.name.clone(),
            subtitle: d.context_line.clone(),
            next: ready.next.is_some(),
            file_row: d.file_row.clone(),
            series: d.series.clone(),
            abbreviation: d.abbreviation.clone(),
            image: d.image.clone(),
            item_id: item.id.clone(),
            episode: d.episode,
            series_id: item.series_id.clone(),
            season_id: d.season_id.clone(),
            header_line: d.header_line.clone(),
            season_number: d.season_number,
            episode_number: d.episode_number,
            secondary_line: d.secondary_line.clone(),
            marks: ready
                .sections
                .iter()
                .flat_map(|s| [s.from, s.until])
                .collect(),
            software_decoder: ready.plan.software_decoder(),
            next_episode: d.next.as_ref().map(|n| NextOut {
                id: n.id.clone(),
                name: n.name.clone(),
                abbreviation: n.abbreviation.clone(),
                image: n.image.clone(),
            }),
            card_image: d.card_image.clone(),
            dolby_vision: d.dolby_vision,
            audio_codec: d.audio_codec.clone(),
        })
    }

    fn source_streams(s: &State) -> Vec<MediaStream> {
        let from_plan = s
            .ready
            .as_ref()
            .and_then(|r| r.plan.source.as_ref())
            .and_then(|m| m.media_streams.clone());
        // A stored file has no plan from the server: its downloaded subtitle files bring their own stream rows.
        from_plan
            .or_else(|| s.ready.as_ref().map(|r| r.streams.clone()))
            .unwrap_or_default()
    }

    /// `Kern.subtitleFiles`: `[{"index","adresse"}]`, plus `"format"` (`srt`/`ass`/`vtt`) where the address does not name
    /// the format itself (Plex: `/library/streams/<id>`), so the host can tell its engine what the file is.
    pub fn subtitle_files(&self) -> String {
        let rows: Vec<_> = self.locked(|s| {
            let streams = Self::source_streams(s);
            s.files
                .iter()
                .map(|f| {
                    let codec = streams
                        .iter()
                        .find(|m| m.index == Some(f.index))
                        .and_then(|m| m.codec.as_deref());
                    let mut row = json!({"index": f.index, "adresse": f.address});
                    if let Some(format) = subtitle_format_hint(&f.address, codec) {
                        row["format"] = json!(format);
                    }
                    row
                })
                .collect()
        });
        serde_json::Value::Array(rows).to_string()
    }

    /// `Kern.subtitleAttributeSet`.
    pub fn subtitle_attribute_set(&self, index: i64, attribute: &str) {
        self.locked(|s| {
            if let Some(f) = s.files.iter_mut().find(|f| f.index == index) {
                f.attribute = Some(attribute.to_owned());
            }
        });
    }

    /// The key the remembered tracks of this title are filed under: the one shared rule
    /// (`account|series`), the same on every platform.
    fn title_key(&self, ready: &ReadyStart) -> String {
        track_rule::title_key(
            ready.item.series_id.as_deref(),
            &ready.item.id,
            Some(&self.account.storage_key()),
        )
    }

    /// `Kern.tracksSelect`: `{"ton"?,"untertitel"}`, the VLC ids; `ton` is left out to keep the file's track.
    #[allow(clippy::too_many_arguments)]
    pub fn tracks_select(
        &self,
        audio: &str,
        subtitle: &str,
        audio_now: i64,
        audio_wish: &str,
        subtitle_preference: &str,
        automatic: bool,
        audio_memory: &str,
        subtitle_memory: &str,
        device_language: &str,
    ) -> String {
        let audio_tracks = tracks(audio);
        let sub_tracks = tracks(subtitle);
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else { return "{}".to_owned() };
            let source = ready.plan.source.as_ref();
            let streams = Self::source_streams(s);
            let ap: Vec<PlayerTrack> = audio_tracks.iter().map(TrackInput::track).collect();
            let sp: Vec<PlayerTrack> = sub_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&ap, &sp, &streams, &s.files);
            let title = self.title_key(ready);
            let audio_all = memory(audio_memory);
            let remembered_audio = track_rule::read_audio(&audio_all, &title);
            let ordered = s.ordered.as_ref().filter(|(item, _)| *item == ready.item.id).map(|(_, t)| *t);
            let device = Some(device_language).filter(|d| !d.is_empty());
            let pick = track_rule::audio_pick(
                &streams,
                remembered_audio.as_ref(),
                &LanguageWishes {
                    setting: audio_wish,
                    device,
                    original: OriginalStep::On(ready.item.original_language.as_deref()),
                },
                source.and_then(|m| m.default_audio_stream_index),
                ordered.and_then(|o| o.audio),
                &|_| true,
            );
            let mut audio_index = pick.and_then(|p| p.index);
            // A stream asked for with one audio track carries only that track: it is the viewer's pick, whatever its name.
            let asked = ordered
                .and_then(|o| o.audio)
                .filter(|i| ready.plan.url.contains(&format!("AudioStreamIndex={i}")))
                .filter(|_| audio_tracks.len() == 1);
            if let Some(i) = asked {
                audio_index = Some(i);
            }
            // Whether the language of the device chose the audio (a forced track of another language then stays off).
            let mut audio_by_device = pick.is_some_and(|p| p.by == track_rule::AudioBy::Device);
            let mut audio_id: Option<i64> = None;
            if asked.is_some() {
                audio_id = Some(audio_tracks[0].id);
            } else if let Some(position) = audio_index.and_then(|i| z.audio_position(i)) {
                audio_id = Some(audio_tracks[position].id);
            } else {
                // The tracks could not be matched to the server's: the name of the player's track stands in
                // for the language of the setting, else of the device.
                audio_by_device = false;
                let wanted = if audio_wish.is_empty() {
                    device.and_then(track_rule::device_language_key).unwrap_or_default()
                } else {
                    audio_wish.to_owned()
                };
                if !wanted.is_empty()
                    && let Some(hit) = audio_tracks.iter().find(|t| swiftly_rules::language::fits(&t.name, &wanted))
                {
                    audio_id = Some(hit.id);
                    audio_by_device = audio_wish.is_empty();
                }
                let ongoing = audio_id.unwrap_or(audio_now);
                audio_index = audio_tracks.iter().position(|t| t.id == ongoing).and_then(|p| z.audio.get(p).copied().flatten());
            }
            let choice = track_rule::subtitle(
                &streams,
                &SubtitleInput {
                    remembered: track_rule::read_choice(&memory(subtitle_memory), &title),
                    server_default: source.and_then(|m| m.default_subtitle_stream_index),
                    automatic,
                    audio_index,
                    audio_by_device,
                    audio_wish,
                    preferred_language: subtitle_preference,
                    device_language: device,
                    ordered: ordered.and_then(|o| o.subtitle),
                },
            );
            let mut ut_id = -1;
            let mut opened = None;
            let mut ut_index = -1;
            if let Subtitle::Feed(index) = choice {
                ut_index = index;
                if let Some(position) = z.subtitle_position(index) {
                    ut_id = sub_tracks[position].id;
                } else if s.files.iter().any(|f| f.index == index) {
                    opened = Some(index);
                }
            }
            if opened.is_some() {
                self.run.row(format!("Spuren: subtitle file {} is not there yet, waiting", opened.unwrap_or(-1)));
            } else if let Subtitle::Feed(index) = choice
                && ut_id == -1
            {
                self.run.row(format!("Spuren: subtitle {index} has no match, stays off"));
            }
            let optional = |list: &[Option<i64>]| {
                format!("[{}]", list.iter().map(|o| o.map_or("nil".to_owned(), |n| format!("Optional({n})"))).collect::<Vec<_>>().join(", "))
            };
            let dash = |v: Option<i64>| v.map_or("\u{2014}".to_owned(), |n| n.to_string());
            self.run.row(format!(
                "Spuren: audio {} \u{b7} subtitle {} \u{b7} defaults {}/{} \u{b7} matched audio {} subtitle {} \u{b7} ids [{}]",
                // l10n:keep (debug trace row, not shown to the user)
                audio_index.map_or("Datei".to_owned(), |n| n.to_string()),
                match choice { Subtitle::Off => "off".to_owned(), Subtitle::Feed(i) => format!("feed({i})") },
                dash(source.and_then(|m| m.default_audio_stream_index)),
                dash(source.and_then(|m| m.default_subtitle_stream_index)),
                optional(&z.audio),
                optional(&z.subtitle),
                sub_tracks.iter().map(|t| format!("\"{}\"", t.identifier)).collect::<Vec<_>>().join(", ")
            ));
            s.chosen = Chosen { audio: audio_index, subtitle: Some(ut_index), opened };
            let mut out = serde_json::Map::new();
            if let Some(id) = audio_id {
                out.insert("ton".into(), json!(id));
            }
            out.insert("untertitel".into(), json!(ut_id));
            serde_json::Value::Object(out).to_string()
        })
    }

    /// `Kern.openSubtitle`: the engine reports a new subtitle track, maybe the chosen file; its id or -1.
    pub fn open_subtitle(&self, subtitle: &str) -> i64 {
        let sub_tracks = tracks(subtitle);
        self.locked(|s| {
            let Some(index) = s.chosen.opened else {
                return -1;
            };
            let sp: Vec<PlayerTrack> = sub_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&[], &sp, &Self::source_streams(s), &s.files);
            let Some(position) = z.subtitle_position(index) else {
                return -1;
            };
            s.chosen.opened = None;
            s.chosen.subtitle = Some(index);
            self.run
                .row(format!("Spuren: Untertiteldatei {index} nachgereicht"));
            sub_tracks[position].id
        })
    }

    /// `Kern.audioFromHand`: the new memory after a hand choice (also for the whole series).
    pub fn audio_from_hand(&self, audio: &str, id: i64, memory_json: &str) -> String {
        let audio_tracks = tracks(audio);
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return memory_json.to_owned();
            };
            let Some(position) = audio_tracks.iter().position(|t| t.id == id) else {
                return memory_json.to_owned();
            };
            let streams = Self::source_streams(s);
            let ap: Vec<PlayerTrack> = audio_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&ap, &[], &streams, &[]);
            let index = Self::transcoded_audio(s).or(z.audio[position]);
            let imprint = index
                // l10n:keep (Jellyfin stream type)
                .and_then(|i| stream_of(&streams, "Audio", i))
                .map(|f| TrackImprint::from_feed(f, &streams, Some(&audio_tracks[position].name)))
                .unwrap_or_else(|| TrackImprint::from_track(&ap[position]));
            s.chosen.audio = index;
            let mut all = memory(memory_json);
            track_rule::write_choice(&mut all, &self.title_key(ready), &Choice::Track(imprint));
            serde_json::to_string(&all).unwrap_or_default()
        })
    }

    /// `Kern.audioServerList`: the audio tracks the server knows for the open title, `[{"index","text","current"}]`
    /// (Jellyfin stream index, readable name, whether it plays now). Empty when the title has no server streams (a copy
    /// on the device): the host then lists what its player reports.
    pub fn audio_server_list(&self) -> String {
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return "[]".to_owned();
            };
            if ready
                .plan
                .source
                .as_ref()
                .and_then(|m| m.media_streams.as_ref())
                .is_none()
            {
                return "[]".to_owned();
            }
            let streams = Self::source_streams(s);
            let current = s.chosen.audio.or(ready.audio);
            let original = ready.item.original_language.as_deref();
            let rows = server_audio(&streams, current, original, &self.words);
            serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned())
        })
    }

    /// `Kern.audioPlayerTrack`: the player's own track (its id from `audio`) that is the server's track `index`, or -1
    /// when the player has none for it (it cannot decode it, or the stream carries only another track).
    pub fn audio_player_track(&self, audio: &str, index: i64) -> i64 {
        let audio_tracks = tracks(audio);
        self.locked(|s| {
            if let Some(carried) = Self::transcoded_audio(s) {
                // Its language and codec say nothing about which of the file's tracks it was made from.
                return match audio_tracks.first() {
                    Some(only) if carried == index => only.id,
                    _ => -1,
                };
            }
            let streams = Self::source_streams(s);
            let ap: Vec<PlayerTrack> = audio_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&ap, &[], &streams, &[]);
            z.audio_position(index).map_or(-1, |p| audio_tracks[p].id)
        })
    }

    /// The server's track the open transcode carries: a converted stream holds the one sound track it was asked for.
    /// `None` when the file itself plays.
    fn transcoded_audio(s: &State) -> Option<i64> {
        let ready = s.ready.as_ref()?;
        if ready.plan.method != DeliveryMethod::Transcode {
            return None;
        }
        s.chosen.audio.or(ready.audio)
    }

    /// `Kern.audioReloadOrder`: the viewer picked the server's track `index` and the player cannot switch to it. The
    /// next plan asks the server for that track (`AudioStreamIndex`); the host reloads the title at the position (the
    /// quality path). Returns the new memory like `audio_from_hand` (the choice holds for the whole series).
    pub fn audio_reload_order(&self, index: i64, memory_json: &str) -> String {
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return memory_json.to_owned();
            };
            let streams = Self::source_streams(s);
            // l10n:keep (Jellyfin stream type)
            let Some(feed) = stream_of(&streams, "Audio", index) else {
                return memory_json.to_owned();
            };
            let imprint = TrackImprint::from_feed(feed, &streams, None);
            let item = ready.item.id.clone();
            let title = self.title_key(ready);
            s.chosen.audio = Some(index);
            s.reload_audio = Some(index);
            s.ordered = Some((
                item,
                TrackIndices {
                    audio: Some(index),
                    subtitle: None,
                },
            ));
            let mut all = memory(memory_json);
            track_rule::write_choice(&mut all, &title, &Choice::Track(imprint));
            serde_json::to_string(&all).unwrap_or_default()
        })
    }

    /// `Kern.subtitleFromHand`: `id` -1 means off.
    pub fn subtitle_from_hand(&self, subtitle: &str, id: i64, memory_json: &str) -> String {
        let sub_tracks = tracks(subtitle);
        self.locked(|s| {
            let Some(ready) = s.ready.as_ref() else {
                return memory_json.to_owned();
            };
            let title = self.title_key(ready);
            let mut all = memory(memory_json);
            let position = (id >= 0)
                .then(|| sub_tracks.iter().position(|t| t.id == id))
                .flatten();
            let Some(position) = position else {
                s.chosen.opened = None;
                s.chosen.subtitle = Some(-1);
                track_rule::write_choice(&mut all, &title, &Choice::Off);
                return serde_json::to_string(&all).unwrap_or_default();
            };
            let streams = Self::source_streams(s);
            let sp: Vec<PlayerTrack> = sub_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&[], &sp, &streams, &s.files);
            let index = z.subtitle[position];
            let imprint = index
                .and_then(|i| stream_of(&streams, "Subtitle", i))
                .map(|f| TrackImprint::from_feed(f, &streams, Some(&sub_tracks[position].name)))
                .unwrap_or_else(|| TrackImprint::from_track(&sp[position]));
            s.chosen.opened = None;
            s.chosen.subtitle = index;
            track_rule::write_choice(&mut all, &title, &Choice::Track(imprint));
            serde_json::to_string(&all).unwrap_or_default()
        })
    }

    /// `Kern.trackNames`: readable names for the two lists, `{"ton":[..],"untertitel":[..]}`.
    pub fn track_names(&self, audio: &str, subtitle: &str) -> String {
        let audio_tracks = tracks(audio);
        let sub_tracks = tracks(subtitle);
        self.locked(|s| {
            let streams = Self::source_streams(s);
            let files: &[SubtitleFile] = &s.files;
            let ap: Vec<PlayerTrack> = audio_tracks.iter().map(TrackInput::track).collect();
            let sp: Vec<PlayerTrack> = sub_tracks.iter().map(TrackInput::track).collect();
            let z = TrackMapping::compose(&ap, &sp, &streams, files);
            let original = s.ready.as_ref().and_then(|r| r.item.original_language.clone());
            let words = &self.words;
            let audio_names: Vec<_> = audio_tracks
                .iter()
                .enumerate()
                .map(|(position, input)| {
                    let track = &ap[position];
                    // l10n:keep (Jellyfin stream type)
                    let feed = z.audio[position].and_then(|i| stream_of(&streams, "Audio", i));
                    let own = track_label::audio(track.language.as_deref(), track.codec.as_deref(), track.channels, words);
                    let from_server = feed.and_then(|f| {
                        track_label::audio(f.language.as_deref(), codec_name_value(f.codec.as_deref()).as_deref(), f.channels, words)
                    });
                    let text = if track.codec.is_none() { from_server.or(own) } else { own.or(from_server) };
                    let name = text.unwrap_or_else(|| input.name.clone());
                    let labelled = original_audio::label(
                        &name,
                        track.language.as_deref().or(feed.and_then(|f| f.language.as_deref())),
                        feed,
                        original.as_deref(),
                        &words.original_suffix(),
                    );
                    json!({"id": input.id, "text": labelled, "erzwungen": false, "datei": false, "hoergeschaedigt": false})
                })
                .collect();
            let ut_streams: Vec<Option<&MediaStream>> =
                (0..sp.len()).map(|p| z.subtitle[p].and_then(|i| stream_of(&streams, "Subtitle", i))).collect();
            let sub_names: Vec<_> = sub_tracks
                .iter()
                .enumerate()
                .map(|(position, input)| match ut_streams[position] {
                    None => {
                        let language = sp[position].language.as_deref().and_then(|l| track_label::language(Some(l), words));
                        json!({"id": input.id, "text": language.unwrap_or_else(|| input.name.clone()),
                               "erzwungen": false, "datei": sp[position].addition_id().is_some(), "hoergeschaedigt": false})
                    }
                    Some(feed) => {
                        let language = track_label::language(feed.language.as_deref(), words).unwrap_or_else(|| input.name.clone());
                        let own_name = track_label::language(feed.language.as_deref(), words);
                        let double = ut_streams
                            .iter()
                            .filter(|o| o.and_then(|f| track_label::language(f.language.as_deref(), words)) == own_name)
                            .count()
                            > 1;
                        let mut parts = vec![language];
                        if double || feed.is_external == Some(true) {
                            parts.extend(codec_name_value(feed.codec.as_deref()));
                        }
                        json!({"id": input.id, "text": parts.join(" · "), "erzwungen": feed.is_forced == Some(true),
                               "datei": feed.is_external == Some(true), "hoergeschaedigt": feed.is_hearing_impaired == Some(true)})
                    }
                })
                .collect();
            let hidden = TrackMapping::replaced_positions(&sp, &streams, files);
            let shown: Vec<_> = sub_names.into_iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, v)| v).collect();
            json!({"ton": audio_names, "untertitel": shown}).to_string()
        })
    }

    /// `Kern.chapterLoad`: how many chapters the open title has.
    pub fn chapter_load(&self) -> i64 {
        self.locked(|s| s.chapters.len() as i64)
    }

    fn pieces(
        &self,
        duration: f64,
        width: f64,
        min_width: f64,
    ) -> Vec<swiftly_rules::chapter::Piece> {
        let chapters = self.locked(|s| s.chapters.clone());
        ChapterBar::pieces(
            &ChapterBar::limits(&chapters, duration),
            duration,
            width,
            min_width,
        )
    }

    /// `Kern.chapterBar`: `{"stuecke":[[from,until,x,width]],"fang":[seconds]}`.
    pub fn chapter_bar(&self, duration: f64, width: f64, min_width: f64, gap: f64) -> String {
        let pieces = self.pieces(duration, width, min_width);
        let rows: Vec<Vec<f64>> = pieces
            .iter()
            .map(|p| {
                let (x, w) = p.frame_rect(width, gap);
                vec![p.from, p.until, x, w]
            })
            .collect();
        json!({"stuecke": rows, "fang": ChapterBar::snap_cuts(&pieces, duration, width)})
            .to_string()
    }

    /// `Kern.chapterName`: empty without chapters.
    pub fn chapter_name(&self, at: f64) -> String {
        self.locked(|s| {
            ChapterBar::chapter_at(at, &s.chapters)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        })
    }

    /// `Kern.chapterList`: the chapter panel's rows as `{"titel","nummerTitel","kapitel":[{"index","name","nummer","start","jetzt"}]}`
    /// (`name` is `null` when the file names none: the host shows `nummerTitel` with `nummer`). `at` is the playing
    /// position, which marks the running chapter. Empty `kapitel` without chapters (no chapter tab then).
    pub fn chapter_list(&self, at: f64) -> String {
        let chapters = self.locked(|s| s.chapters.clone());
        let now = ChapterBar::chapter_at(at, &chapters).map(|c| c.from);
        let rows: Vec<_> = chapters
            .iter()
            .enumerate()
            .map(|(i, c)| {
                json!({"index": i, "name": Some(c.name.clone()).filter(|n| !n.is_empty()), "nummer": i + 1,
                       "start": c.from, "jetzt": now == Some(c.from)})
            })
            .collect();
        // l10n:keep (keys: the host translates `titel` and `nummerTitel`)
        json!({"titel": "Kapitel", "nummerTitel": "Kapitel %lld", "kapitel": rows}).to_string()
    }

    /// `Kern.chapterPiece`: the piece of the bar containing a fraction, -1 without one.
    pub fn chapter_piece(&self, share: f64, duration: f64, width: f64, min_width: f64) -> i64 {
        let pieces = self.pieces(duration, width, min_width);
        ChapterBar::piece_at(share, &pieces).map_or(-1, |p| p as i64)
    }

    /// `Kern.trickplayDetail`: `{"breite","hoehe","kachelnBreit","kachelnHoch","anzahl","intervall"}`, `{}` without.
    pub fn trickplay_detail(&self) -> String {
        self.locked(|s| match s.ready.as_ref().and_then(|r| r.trickplay) {
            Some(t) => json!({"breite": t.width, "hoehe": t.height, "kachelnBreit": t.tiles_wide, "kachelnHoch": t.tiles_up,
                              "anzahl": t.count, "intervall": t.interval})
            .to_string(),
            None => "{}".to_owned(),
        })
    }

    /// `Kern.trickplayAddress`: the address of a sheet, empty without a title.
    pub fn trickplay_address(&self, width: i64, sheet: i64) -> String {
        let (item, source) = self.locked(|s| {
            s.ready
                .as_ref()
                .map(|r| (r.item.id.clone(), r.plan.media_source_id.clone()))
                .unzip()
        });
        let Some(item): Option<String> = item else {
            return String::new();
        };
        let Some(client) = self.client.as_ref() else {
            return String::new();
        };
        client
            .trickplay_url(&item, source.flatten().as_deref(), width, sheet)
            .map(|u| u.to_string())
            .unwrap_or_default()
    }

    /// `Kern.firstFrameVideoCodec`: the server's codec of the video track, empty without one.
    pub fn first_frame_video_codec(&self) -> String {
        self.locked(|s| {
            let source: Option<&MediaSource> =
                s.ready.as_ref().and_then(|r| r.plan.source.as_ref());
            source
                .and_then(MediaSource::video_track)
                .map(|v| v.codec.clone().unwrap_or_else(|| "?".to_owned()))
                .unwrap_or_default()
        })
    }

    #[allow(dead_code)]
    fn picture(&self, id: &str, mark: Option<&str>) -> Option<String> {
        self.addresses
            .now()
            .construct(id, Art::Poster, mark, ImageMetric::AtMostHigh(600))
            .map(|u| u.to_string())
    }

    /// `Kern.techFixed`: the fixed lines of the tech badge, `[{"text","art","schluessel"?,"kopf"}]`. The reason line of a
    /// transcode is not in yet (the plan's reason texts are not in the core).
    pub fn tech_fixed(&self, measure: bool) -> String {
        use swiftly_playback::tech_details as tech;
        let words = &self.words;
        let localizer = crate::tile::Words::new(self.host.locale.clone());
        let sep = crate::decimal_separator(self.host.locale.language());
        let translator = Translator::new(self.host.locale.clone());
        self.locked(|s| {
            s.counter = None;
            let Some(ready) = s.ready.as_ref() else { return "[]".to_owned() };
            let plan = &ready.plan;
            let mut rows = vec![json!({
                "text": tech::delivery(plan.method, &localizer),
                "art": crate::core_words::info_art::of(tech::weight(plan.method) == tech::Weight::Good),
                "kopf": true,
            })];
            let duration = ready.item.runtime_seconds();
            if let Some(q) = plan.source.as_ref() {
                let streams = q.media_streams.clone().unwrap_or_default();
                let of = |kind: &str| streams.iter().find(|x| x.type_.as_deref() == Some(kind));
                // l10n:keep (Jellyfin stream types)
                let (video, audio, subtitle) = (of("Video"), of("Audio"), of("Subtitle"));
                Self::badge_rows(&mut rows, (video, audio, subtitle), (q.container.as_deref(), q.size), duration, measure, (words, sep, &translator));
            } else if let Some(file) = s.stored_file.as_ref() {
                // A stored file has no server description: its own engine's tracks say what plays.
                Self::badge_rows(&mut rows, (Some(&file.video), file.audio.as_ref(), None), (plan.container.as_deref(), file.size), duration, measure, (words, sep, &translator));
            }
            serde_json::Value::Array(rows).to_string()
        })
    }

    /// The picture, sound, subtitle and file rows of the tech badge for the tracks that play (the same text for a server source and a stored file).
    fn badge_rows(
        rows: &mut Vec<serde_json::Value>,
        (video, audio, subtitle): (
            Option<&MediaStream>,
            Option<&MediaStream>,
            Option<&MediaStream>,
        ),
        (container, size): (Option<&str>, Option<i64>),
        duration: Option<f64>,
        measure: bool,
        (words, sep, translator): (
            &dyn swiftly_playback::track_label::LabelText,
            &str,
            &Translator,
        ),
    ) {
        use swiftly_playback::tech_details as tech;
        let join = |values: Vec<Option<String>>| {
            let present: Vec<String> = values.into_iter().flatten().collect();
            (!present.is_empty()).then(|| present.join(" \u{b7} "))
        };
        let row = |text: String, key: &str| json!({"text": text, "art": "", "schluessel": key, "kopf": false});
        if let Some(image) = join(vec![
            codec_name_value(video.and_then(|v| v.codec.as_deref())),
            tech::image_row(
                video.and_then(|v| v.width),
                video.and_then(|v| v.height),
                None,
                None,
            ),
            tech::dynamics(video),
            if measure {
                tech::frame_rate(video.and_then(MediaStream::frame_rate))
                    .map(|f| format!("{f} fps"))
            } else {
                None
            },
        ]) {
            rows.push(row(image, "Bild"));
        }
        let audio_codec = codec_name_value(audio.and_then(|a| a.codec.as_deref()));
        if audio_codec.is_some()
            && let Some(t) = join(vec![
                audio_codec,
                track_label::channel_word(audio.and_then(|a| a.channels)),
                track_label::language(audio.and_then(|a| a.language.as_deref()), words),
            ])
        {
            rows.push(row(t, "Ton"));
        }
        let sub_codec = codec_name_value(subtitle.and_then(|a| a.codec.as_deref()));
        if sub_codec.is_some()
            && let Some(u) = join(vec![
                sub_codec,
                track_label::language(subtitle.and_then(|a| a.language.as_deref()), words),
            ])
        {
            rows.push(row(u, "Untertitel"));
        }
        if let Some(container) = container {
            let mut text = match size {
                Some(bytes) => format!(
                    "{} \u{b7} {}",
                    container.to_uppercase(),
                    crate::downloads_vm::size_text(bytes, sep)
                ),
                None => container.to_uppercase(),
            };
            if let (Some(size), Some(d)) = (size.filter(|b| *b > 0), duration.filter(|d| *d > 1.0))
                && let Some(rate) = crate::rate_text(size as f64 * 8.0 / d, translator)
            {
                text.push_str(&format!(" \u{b7} \u{d8} {rate}"));
            }
            rows.push(row(text, "Datei"));
        }
    }

    /// `Kern.fileTracksSet`: the real tracks of the stored file that plays now, as its engine reads them (Android: Media3's
    /// formats). The tech badge then describes the file itself, so a converted download no longer reads like the original.
    /// `video_codec` is the server's spelling (`h264`, `hevc`); sizes and rates that are not known are 0 or less.
    #[allow(clippy::too_many_arguments)]
    pub fn file_tracks_set(
        &self,
        video_codec: &str,
        width: i64,
        height: i64,
        frame_rate: f64,
        audio_codec: &str,
        channels: i64,
        language: &str,
        size: i64,
    ) {
        let positive = |v: i64| (v > 0).then_some(v);
        let mut video = MediaStream {
            codec: Some(video_codec.to_owned()).filter(|c| !c.is_empty()),
            type_: Some("Video".to_owned()), // l10n:keep (Jellyfin stream type)
            width: positive(width),
            height: positive(height),
            ..MediaStream::default()
        };
        let rate = (frame_rate > 1.0 && frame_rate < 250.0).then_some(frame_rate);
        video = video.with_frame_rates(rate, rate);
        let audio = (!audio_codec.is_empty()).then(|| MediaStream {
            codec: Some(audio_codec.to_owned()),
            type_: Some("Audio".to_owned()), // l10n:keep (Jellyfin stream type)
            channels: positive(channels),
            language: Some(language.to_owned()).filter(|l| !l.is_empty()),
            ..MediaStream::default()
        });
        self.locked(|s| {
            // Only a title that came from disk (no server source) takes it; a streamed plan keeps the server's description.
            if s.ready.as_ref().is_some_and(|r| r.plan.source.is_none()) {
                s.stored_file = Some(StoredFile {
                    video,
                    audio,
                    size: positive(size),
                });
            }
        });
    }

    /// `Kern.techTick`: a measurement point from VLC's counters (negative values count as 0) against the previous one;
    /// `{}` when a field looks like garbage. Keys as the old `TechResponse` (`eingang`, `zeigt`, `vorratKiB` ...), unset ones left out.
    #[allow(clippy::too_many_arguments)]
    pub fn tech_tick(&self, values: [i64; 10], spot: f64, running: bool) -> String {
        use swiftly_rules::counter::{Counter, RawValues};
        let u = |x: i64| x.max(0) as u64;
        let raw = RawValues {
            has_read: u(values[0]),
            unpacked: u(values[1]),
            shown: u(values[2]),
            discarded: u(values[3]),
            too_late: 0,
            video_blocks: u(values[4]),
            audio_blocks: u(values[5]),
            audio_play: u(values[6]),
            audio_lost: u(values[7]),
            damaged: u(values[8]),
            jumps: u(values[9]),
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let (should, per_second) = self.tech_source();
        let translator = Translator::new(self.host.locale.clone());
        self.locked(|s| {
            let Some(c) = Counter::new(raw, spot, running, s.counter.as_ref(), now) else {
                return "{}".to_owned();
            };
            s.counter = Some(c);
            let mut o = serde_json::Map::new();
            let mut put = |k: &str, v: Option<serde_json::Value>| {
                if let Some(v) = v {
                    o.insert(k.to_owned(), v);
                }
            };
            let num = |x: f64| serde_json::Number::from_f64(x).map(serde_json::Value::Number);
            put(
                "eingang",
                c.input
                    .and_then(|b| crate::rate_text(b, &translator))
                    .map(Into::into),
            );
            put(
                "demuxer",
                c.demuxer
                    .and_then(|b| crate::rate_text(b, &translator))
                    .map(Into::into),
            );
            put("zeigt", c.shows_per_second.and_then(num));
            put("gezeigt", Some(raw.shown.into()));
            put("soll", (should > 0.0).then_some(should).and_then(num));
            put("lauf", c.run_share.and_then(num));
            put("dekodiert", c.decoded_per_second.and_then(num));
            put(
                "vorratSekunden",
                (per_second > 0.0)
                    .then(|| c.reserve_seconds(per_second))
                    .flatten()
                    .and_then(num),
            );
            put("vorratKiB", Some((c.pre_advice_bytes() / 1024).into()));
            put("verworfen", Some(raw.discarded.into()));
            put("tonVerloren", Some(raw.audio_lost.into()));
            put("beschaedigt", Some(raw.damaged.into()));
            put("spruenge", Some(raw.jumps.into()));
            serde_json::Value::Object(o).to_string()
        })
    }

    /// What the tech badge's measurement needs from the plan: the file's frame rate and its average bytes per second.
    pub fn tech_source(&self) -> (f64, f64) {
        self.locked(|s| {
            let Some(r) = s.ready.as_ref() else {
                return (-1.0, -1.0);
            };
            let q = r.plan.source.as_ref();
            // A stored file has no server source: the tracks its engine reported stand in.
            let file = s.stored_file.as_ref().filter(|_| q.is_none());
            let should = q
                .and_then(MediaSource::video_track)
                .and_then(MediaStream::frame_rate)
                .or_else(|| file.and_then(|f| f.video.frame_rate()))
                .unwrap_or(-1.0);
            let size = q.and_then(|m| m.size).or_else(|| file.and_then(|f| f.size));
            let per_second = match (size, r.item.runtime_seconds()) {
                (Some(size), Some(d)) if d > 0.0 => size as f64 / d,
                _ => -1.0,
            };
            (should, per_second)
        })
    }
}

/// `URL(fileURLWithPath:).absoluteString`: the path as a `file://` address, percent-encoded as far as an address needs.
pub(crate) fn file_url(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'/'
            | b':'
            | b'@'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'=' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The stored offset dictionary (title to milliseconds as text); anything unreadable is empty.
fn offset_memory(json: &str) -> std::collections::HashMap<String, String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// An order for `item_id` with `subtitle` set and the audio of an earlier order for the same title kept.
fn order_with_subtitle(
    earlier: Option<(String, TrackIndices)>,
    item_id: &str,
    subtitle: Option<i64>,
) -> (String, TrackIndices) {
    let audio = earlier
        .filter(|(item, _)| item == item_id)
        .and_then(|(_, t)| t.audio);
    (item_id.to_owned(), TrackIndices { audio, subtitle })
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn a_subtitle_order_keeps_the_audio_of_the_same_title_only() {
        let earlier = Some((
            "a".to_owned(),
            TrackIndices {
                audio: Some(2),
                subtitle: Some(7),
            },
        ));
        let (item, t) = order_with_subtitle(earlier.clone(), "a", Some(5));
        assert_eq!(
            (item.as_str(), t.audio, t.subtitle),
            ("a", Some(2), Some(5))
        );
        let (_, t) = order_with_subtitle(earlier.clone(), "a", None);
        assert_eq!((t.audio, t.subtitle), (Some(2), None));
        let (item, t) = order_with_subtitle(earlier, "b", Some(5));
        assert_eq!((item.as_str(), t.audio, t.subtitle), ("b", None, Some(5)));
        let (_, t) = order_with_subtitle(None, "a", Some(5));
        assert_eq!((t.audio, t.subtitle), (None, Some(5)));
    }
}

#[cfg(test)]
mod slab_tests {
    #[test]
    fn the_offset_memory_reads_a_stored_dictionary_and_survives_garbage() {
        let all = super::offset_memory(r#"{"film-1":"1000"}"#);
        assert_eq!(all.get("film-1").map(String::as_str), Some("1000"));
        assert!(super::offset_memory("not json").is_empty());
        assert!(super::offset_memory("{}").is_empty());
    }

    #[test]
    fn file_url_encodes_like_the_old_url() {
        assert_eq!(
            super::file_url("/data/a b/x.mkv"),
            "file:///data/a%20b/x.mkv"
        );
    }
}

/// The subtitle files that came with a download: `<file>.untertitel/<index>.<ending>` (a folder of its own, so the player
/// does not load them twice). Sorted by index; empty when there is none.
pub(crate) fn slab_subtitle_files(path: &str) -> Vec<SubtitleFile> {
    let folder = std::path::PathBuf::from([path, ".untertitel"].concat());
    let mut found: Vec<SubtitleFile> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let index: i64 = name.split('.').next()?.parse().ok()?;
            Some(SubtitleFile {
                index,
                address: file_url(&folder.join(&name).to_string_lossy()),
                attribute: None,
            })
        })
        .collect();
    found.sort_by_key(|f| f.index);
    found
}

#[cfg(test)]
mod slab_subtitle_tests {
    #[test]
    fn a_stored_file_hands_its_downloaded_subtitles_to_the_player() {
        let base = std::env::temp_dir().join(format!("slab-subs-{}", std::process::id()));
        let folder = base.join("u1-x.mp4.untertitel");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("3.ass"), "a").unwrap();
        std::fs::write(folder.join("2.srt"), "a").unwrap();
        let files = super::slab_subtitle_files(&base.join("u1-x.mp4").to_string_lossy());
        std::fs::remove_dir_all(&base).ok();
        assert_eq!(
            files.iter().map(|f| f.index).collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert!(files[0].address.starts_with("file://") && files[0].address.ends_with("/2.srt"));
        assert!(super::slab_subtitle_files("/nonexistent/none.mp4").is_empty());
    }
}

/// The subtitle format of a file whose address has no ending (`None` when the address names it already).
fn subtitle_format_hint(address: &str, codec: Option<&str>) -> Option<&'static str> {
    let path = address.split(['?', '#']).next().unwrap_or("");
    if path
        .rsplit('/')
        .next()
        .is_some_and(|name| name.contains('.'))
    {
        return None;
    }
    Some(match codec.map(str::to_lowercase).as_deref() {
        Some("ass" | "ssa") => "ass",
        Some("vtt" | "webvtt") => "vtt",
        _ => "srt",
    })
}

#[cfg(test)]
mod subtitle_format_tests {
    use super::subtitle_format_hint;

    #[test]
    fn a_plex_file_without_an_ending_gets_its_format_from_the_codec() {
        assert_eq!(
            subtitle_format_hint("http://h/library/streams/42?X-Plex-Token=t", Some("ass")),
            Some("ass")
        );
        assert_eq!(
            subtitle_format_hint("http://h/library/streams/42?X-Plex-Token=t", Some("srt")),
            Some("srt")
        );
        assert_eq!(
            subtitle_format_hint("http://h/Videos/1/Subtitles/2/0/Stream.vtt", Some("vtt")),
            None
        );
    }
}

#[cfg(test)]
mod server_audio_tests {
    use super::*;
    use swiftly_l10n::Locale;

    fn streams() -> Vec<MediaStream> {
        serde_json::from_str(
            r#"[
            {"Type":"Video","Index":0,"Codec":"h264"},
            {"Type":"Audio","Index":1,"Codec":"truehd","Language":"eng","Channels":8},
            {"Type":"Audio","Index":2,"Codec":"eac3","Language":"ger","Channels":6},
            {"Type":"Audio","Index":3,"Codec":"aac","Language":"jpn","Channels":2},
            {"Type":"Subtitle","Index":4,"Codec":"subrip","Language":"eng"}]"#,
        )
        .unwrap()
    }

    fn player(name: &str, language: &str, codec: &str, channels: i64) -> PlayerTrack {
        PlayerTrack {
            identifier: String::new(),
            name: name.into(),
            language: Some(language.into()),
            // The player names a codec as the core's list does.
            codec: codec_name_value(Some(codec)),
            channels: Some(channels),
        }
    }

    #[test]
    fn the_server_list_has_every_audio_track_even_those_the_player_cannot_decode() {
        let words = LabelWords::new(Locale::parse("en"));
        let rows = server_audio(&streams(), Some(2), None, &words);
        assert_eq!(
            rows.iter().map(|r| r.index).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(
            rows.iter().map(|r| r.current).collect::<Vec<_>>(),
            vec![false, true, false]
        );
        assert!(rows.iter().all(|r| !r.text.is_empty()));
    }

    #[test]
    fn a_server_track_maps_to_the_players_track_that_is_the_same_or_to_none() {
        // The device decodes only German and Japanese: two player tracks against three server tracks.
        let ap = vec![
            player("Deutsch", "ger", "eac3", 6),
            player("Japanese", "jpn", "aac", 2),
        ];
        let z = TrackMapping::compose(&ap, &[], &streams(), &[]);
        assert_eq!(
            z.audio_position(2),
            Some(0),
            "German is the first player track"
        );
        assert_eq!(z.audio_position(3), Some(1), "Japanese is the second");
        assert_eq!(
            z.audio_position(1),
            None,
            "TrueHD is not decodable: the stream is reloaded for it"
        );
    }

    fn wishes(setting: &str) -> LanguageWishes<'_> {
        LanguageWishes {
            setting,
            device: None,
            original: OriginalStep::Off,
        }
    }

    fn decoders(list: &[&str]) -> Vec<String> {
        list.iter().map(|c| audio_codec_key(c)).collect()
    }

    #[test]
    fn a_wanted_track_the_device_cannot_decode_is_asked_of_the_server_at_the_start() {
        // English is wanted (TrueHD); the device decodes E-AC-3 and AAC only.
        let d = decoders(&["eac3", "aac"]);
        assert_eq!(
            audio_start_reload(
                &streams(),
                None,
                &wishes("English"),
                Some(2),
                None,
                Some(&d)
            ),
            Some(1)
        );
    }

    #[test]
    fn a_decodable_wanted_track_or_an_unknown_device_asks_for_nothing() {
        let d = decoders(&["eac3", "aac"]);
        assert_eq!(
            audio_start_reload(
                &streams(),
                None,
                &wishes("Deutsch"),
                Some(1),
                None,
                Some(&d)
            ),
            None
        );
        assert_eq!(
            audio_start_reload(&streams(), None, &wishes("English"), Some(2), None, None),
            None
        );
        assert_eq!(
            audio_start_reload(&streams(), None, &wishes(""), Some(2), None, Some(&d)),
            None,
            "the default is decodable"
        );
    }

    #[test]
    fn the_viewers_order_counts_even_when_the_device_cannot_decode_it() {
        let d = decoders(&["eac3", "aac"]);
        assert_eq!(
            audio_start_reload(
                &streams(),
                None,
                &wishes("Deutsch"),
                Some(2),
                Some(1),
                Some(&d)
            ),
            Some(1)
        );
    }

    #[test]
    fn codec_aliases_are_one_format() {
        assert_eq!(audio_codec_key("AAC_LATM"), "aac");
        assert_eq!(audio_codec_key("dca"), "dts");
        assert_eq!(audio_codec_key("pcm_s16le"), "pcm");
    }

    #[test]
    fn a_player_with_all_tracks_maps_them_in_order() {
        let ap = vec![
            player("English", "eng", "truehd", 8),
            player("Deutsch", "ger", "eac3", 6),
            player("Japanese", "jpn", "aac", 2),
        ];
        let z = TrackMapping::compose(&ap, &[], &streams(), &[]);
        assert_eq!(
            (1..=3).map(|i| z.audio_position(i)).collect::<Vec<_>>(),
            vec![Some(0), Some(1), Some(2)]
        );
    }
}
