//! The host side of the player core's effects on the desktop (`PlayerCalls` in `PlayerModel.swift`,
//! `CorePlaybackBackend.takeCalls`). The screen folds one `take_effects()` look into [`PlayerCalls`] and runs each call
//! exactly once, in one place; the plan request goes through a [`Planner`] and the answer reloads the title at the same
//! position ([`SwitchState`] is the only state of that wait).

use crate::login_screen::Pending;
use std::sync::Arc;
use swiftly_playback::sections::Segment;
use swiftly_playback::trickplay::Trickplay;
use swiftly_rules::chapter::Chapter;
use swiftly_vm::{
    Nudge, PlayerEffect, PlayerSpec, Quality, SubtitleSearchIntent, SubtitleSearchPart,
    SubtitleSearchVm,
};

/// What Jellyfin calls the picture track of a file: a fixed word of the server, no text of the app.
pub const STREAM_VIDEO: &str = "Video"; // l10n:keep (Jellyfin stream type)
/// What Jellyfin calls a sound track of a file.
pub const STREAM_AUDIO: &str = "Audio"; // l10n:keep (Jellyfin stream type)

/// One look at the core's effects, folded (the last one of a kind wins, like the Swift `PlayerCalls.init`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerCalls {
    /// Fetch the plan of this title and load it: the next episode, or the same title again (quality, subtitle).
    pub switch_to: Option<SwitchTo>,
    /// With `switch_to`: the plan is asked with this subtitle (server index, `-1` off).
    pub reload_subtitle: Option<i64>,
    /// File the new quality in the settings.
    pub quality: Option<Quality>,
    /// A prepared plan of the next episode carries the old quality.
    pub forget_prepared: bool,
    /// The live channel was lost: the live session retunes.
    pub live_lost: Option<swiftly_livetv::LiveLostCause>,
    /// Leave the screen.
    pub close: bool,
    /// Warm the plan of this next episode.
    pub prepare_next: Option<String>,
    /// Rating or Discord prompt, due after the close.
    pub nudge: Option<Nudge>,
    /// A wanted subtitle is not in the engine: (server index, why).
    pub hand_over: Option<(i64, String)>,
    /// The stream was reopened: (position, paused, why); log only.
    pub stream_rebuilt: Option<(f64, bool, String)>,
}

/// A title switch the core asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchTo {
    /// Item id.
    pub id: String,
    /// The countdown card started it.
    pub from_card: bool,
    /// Start position in seconds.
    pub since: f64,
}

impl PlayerCalls {
    /// Folds the effects of one look.
    pub fn fold(effects: Vec<PlayerEffect>) -> PlayerCalls {
        let mut c = PlayerCalls::default();
        for e in effects {
            match e {
                PlayerEffect::Close => c.close = true,
                // `paused` is for a host that builds a new model per plan; the desktop calls `load_title` on the model
                // it has, which keeps the transport itself.
                PlayerEffect::StartEpisode {
                    id,
                    from_card,
                    since,
                    ..
                } => {
                    c.switch_to = Some(SwitchTo {
                        id,
                        from_card,
                        since,
                    })
                }
                PlayerEffect::ReloadForSubtitle {
                    id,
                    subtitle,
                    since,
                    ..
                } => {
                    c.switch_to = Some(SwitchTo {
                        id,
                        from_card: false,
                        since,
                    });
                    c.reload_subtitle = Some(subtitle);
                }
                PlayerEffect::QualityChosen(q) => c.quality = Some(q),
                PlayerEffect::ForgetPrepared => c.forget_prepared = true,
                PlayerEffect::LiveLost(cause) => c.live_lost = Some(cause),
                PlayerEffect::Nudge(n) => c.nudge = Some(n),
                PlayerEffect::PrepareNext(id) => c.prepare_next = Some(id),
                PlayerEffect::StreamRebuilt {
                    position,
                    paused,
                    reason,
                } => c.stream_rebuilt = Some((position, paused, reason)),
                PlayerEffect::HandOver { subtitle, reason } => {
                    c.hand_over = Some((subtitle, reason))
                }
            }
        }
        c
    }

    /// Nothing to run.
    pub fn is_empty(&self) -> bool {
        *self == PlayerCalls::default()
    }
}

/// The plan request of a switch: what the server is asked, with the settings of that moment.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanAsk {
    /// The title to plan.
    pub id: String,
    /// Where it starts (the same position for a reload, `0` for the next episode).
    pub since: f64,
    /// The countdown card started it.
    pub from_card: bool,
    /// The same title again: a quality choice or a subtitle on a transcode.
    pub reload: bool,
    /// The subtitle to ask the plan with (server index, `-1` off): a transcode burns it in or drops it.
    pub subtitle: Option<i64>,
    /// The version that plays now (a reload keeps it).
    pub source_id: Option<String>,
    /// The quality the plan is asked with: the choice just made, else the settings.
    pub quality: Quality,
}

/// What a started title still gets: the skip sections, the chapters, the preview pictures, the next episode and what the
/// account says. The picture never waits for it.
pub struct LateParts {
    /// Skip sections.
    pub sections: Vec<Segment>,
    /// Chapters.
    pub chapters: Vec<Chapter>,
    /// The preview pictures and how to fetch a sheet.
    pub trickplay: Option<(Trickplay, crate::trick_preview::SheetSource)>,
    /// Optional scene cast for the selected file.
    pub scene_cast: Option<swiftly_playback::xray::SceneCast>,
    /// The next episode.
    pub next: Option<swiftly_vm::NextEpisode>,
    /// Its picture for the card.
    pub still: Option<crate::player_card::StillSource>,
    /// Its code.
    pub next_code: Option<String>,
    /// The account's own wish for the next episode.
    pub account_next: Option<bool>,
    /// Whether the server may convert for the account.
    pub convert_allowed: Option<bool>,
}

/// Asks once a frame whether [`LateParts`] are here; `None`: they will not come.
pub type LateAsk = Box<dyn FnMut() -> std::task::Poll<Option<LateParts>>>;

/// Everything the screen needs of a title that was planned, ready to load.
pub struct Switched {
    /// The new title.
    pub spec: PlayerSpec,
    /// Title and second line of the header.
    pub head: (String, String),
    /// Skip sections.
    pub sections: Vec<Segment>,
    /// Chapters.
    pub chapters: Vec<Chapter>,
    /// The preview pictures and how to fetch a sheet.
    pub trickplay: Option<(Trickplay, crate::trick_preview::SheetSource)>,
    /// Optional scene cast for the selected file.
    pub scene_cast: Option<swiftly_playback::xray::SceneCast>,
    /// The picture of the next episode for the card.
    pub still: Option<crate::player_card::StillSource>,
    /// The title's poster for the system's media widgets: source, directory, file name.
    pub poster: Option<(crate::player_card::StillSource, std::path::PathBuf, String)>,
    /// What the screen takes from the item and the account (next card code, original language, season).
    pub extra: Option<crate::live_play::ReadyExtra>,
}

impl Switched {
    /// A title with nothing around it (tests, downloads without extras).
    pub fn bare(spec: PlayerSpec, head: (String, String)) -> Switched {
        Switched {
            spec,
            head,
            sections: Vec::new(),
            chapters: Vec::new(),
            trickplay: None,
            scene_cast: None,
            still: None,
            poster: None,
            extra: None,
        }
    }
}

/// What the host does for the screen: plan a title, keep the quality, warm the next plan. Every call returns at once.
pub trait Planner: Send + Sync {
    /// Fetches the plan and the extras of a title (a download needs no server).
    fn plan(&self, ask: PlanAsk) -> Pending<Result<Switched, String>>;
    /// The quality of the settings now (`alwaysDirectPlay`, `bitratesLimit` of this server).
    fn quality(&self) -> Quality;
    /// Files a quality choice in the settings.
    fn save_quality(&self, quality: Quality);
    /// Starts planning the next episode while this one plays (once per title; `plan` takes the result).
    fn prepare_next(&self, _ask: PlanAsk) {}
    /// Drops what `prepare_next` made (it carries the old quality).
    fn forget_prepared(&self) {}
    /// Whether this account's server can search subtitles for the player's menu (Jellyfin and Emby; not Plex).
    fn offers_subtitle_search(&self) -> bool {
        false
    }
    /// The subtitle search of the title `item_id` (the core's `SubtitleSearchVm`); `None` when there is no server to ask.
    fn subtitle_search(&self, _item_id: &str) -> Option<Arc<dyn SubtitleSearch>> {
        None
    }
}

/// The core's subtitle search of one title as the screen drives it, without the transport type. The screen draws
/// [`SubtitleSearchPart`] exactly as the core made it and sends intents; it keeps no search state of its own.
pub trait SubtitleSearch: Send + Sync {
    /// The state to draw.
    fn part(&self) -> Arc<SubtitleSearchPart>;
    /// Search (a language) or download (a row).
    fn send(&self, intent: SubtitleSearchIntent);
}

impl<T: swiftly_net::HttpTransport + 'static> SubtitleSearch for SubtitleSearchVm<T> {
    fn part(&self) -> Arc<SubtitleSearchPart> {
        SubtitleSearchVm::part(self)
    }
    fn send(&self, intent: SubtitleSearchIntent) {
        SubtitleSearchVm::send(self, intent);
    }
}

/// Bits per second as the badge shows them: decimal sign and unit in the language of the app.
fn rate_text(bits: f64) -> String {
    let t = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    swiftly_vm::rate_text(bits, &t).unwrap_or_default()
}

/// What the technical overlay says about the file (`TechBadge`): the plan's delivery and the file's tracks. The lines are
/// built from it every 2 seconds with the tracks that play (`TechBadge.audio`, `.subtitle`).
#[derive(Debug, Clone, Default)]
pub struct TechFacts {
    /// The delivery word ("Direct Play") and whether it is the good kind (accent) or a transcode (warning).
    pub delivery: String,
    /// Direct Play and Direct Stream.
    pub good: bool,
    /// The file's video track.
    pub video: Option<swiftly_model::MediaStream>,
    /// Audio tracks, subtitle tracks.
    pub audios: Vec<swiftly_model::MediaStream>,
    /// Subtitle tracks.
    pub subtitles: Vec<swiftly_model::MediaStream>,
    /// Container name and file size.
    pub container: Option<String>,
    /// Bytes.
    pub size: Option<i64>,
    /// Why the server transcodes, the first reason in words (`plan.reasons.first.text`); `None` unless it transcodes.
    pub reason: Option<String>,
}

impl TechFacts {
    /// From the plan the server gave.
    pub fn from_plan(plan: &swiftly_playback::playback_plan::PlaybackPlan) -> TechFacts {
        use swiftly_playback::tech_details as td;
        let streams = plan
            .source
            .as_ref()
            .and_then(|s| s.media_streams.clone())
            .unwrap_or_default();
        let of = |kind: &str| -> Vec<swiftly_model::MediaStream> {
            streams
                .iter()
                .filter(|m| m.type_.as_deref() == Some(kind))
                .cloned()
                .collect()
        };
        TechFacts {
            delivery: swiftly_l10n::t(&td::delivery(plan.method, &swiftly_model::Source)),
            good: td::weight(plan.method) == td::Weight::Good,
            // The server's own words for the kind of a track, the same in every language: never translated.
            video: of(STREAM_VIDEO).into_iter().next(),
            audios: of(STREAM_AUDIO),
            subtitles: of("Subtitle"),
            container: plan.source.as_ref().and_then(|s| s.container.clone()),
            size: plan.source.as_ref().and_then(|s| s.size),
            reason: (plan.method == swiftly_model::DeliveryMethod::Transcode)
                .then(|| plan.reasons.first())
                .flatten()
                .map(|r| {
                    swiftly_vm::reason_text(
                        r,
                        &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
                    )
                }),
        }
    }

    /// The lines "Bild", "Ton", "Untertitel", "Datei" for the tracks that play now (server indexes).
    pub fn rows(
        &self,
        audio: Option<i64>,
        subtitle: Option<i64>,
        duration: f64,
        words: &dyn swiftly_playback::track_label::LabelText,
    ) -> Vec<(String, String)> {
        use swiftly_playback::tech_details::MeasuredBadge as B;
        let pick = |list: &[swiftly_model::MediaStream], at: Option<i64>| {
            at.and_then(|i| list.iter().find(|m| m.index == Some(i)))
                .cloned()
        };
        // Without a report yet the first audio track stands in (`TechBadge.audio`).
        let audio_t = pick(&self.audios, audio).or_else(|| self.audios.first().cloned());
        let sub_t = pick(&self.subtitles, subtitle);
        let container = self.container.as_deref().map(|c| {
            let name = c.split(',').next().unwrap_or(c).to_uppercase();
            match self.size.filter(|b| *b > 0) {
                Some(b) if b >= 1_000_000_000 => format!("{name} · {:.1} GB", b as f64 / 1e9)
                    .replace(
                        '.',
                        swiftly_vm::decimal_separator(swiftly_l10n::current_locale().language()),
                    ),
                Some(b) => format!("{name} · {} MB", (b as f64 / 1e6).round() as i64),
                None => name,
            }
        });
        B::upper_lines(
            B::image(self.video.as_ref(), false),
            B::audio(audio_t.as_ref(), words),
            B::subtitle(sub_t.as_ref(), words),
            B::file(container.as_deref(), None, Some(duration)).map(|f| {
                match self.size.filter(|b| *b > 0) {
                    Some(b) if duration > 1.0 => {
                        let rate = rate_text(b as f64 * 8.0 / duration);
                        format!("{} · Ø {rate}", container.clone().unwrap_or_default())
                    }
                    _ => f,
                }
            }),
            &swiftly_model::Source,
        )
        .into_iter()
        .map(|l| {
            (
                l.name.map(|n| swiftly_l10n::t(&n)).unwrap_or_default(),
                l.text,
            )
        })
        .collect()
    }
}

/// One season of the episodes layer's picker (`SeasonSelection`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonRow {
    /// The season's item id.
    pub id: String,
    /// The server's own name ("Staffel 2" on a German server); shown only without a number.
    pub name: String,
    /// The season's number: the core names a numbered season by it, in the language of the app.
    pub number: Option<i64>,
}

/// One episode card of the layer (`EpisodeCardMac`): the lines are ready text.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeCardData {
    /// The episode's item id.
    pub id: String,
    /// The title for the next card and the switch.
    pub title: String,
    /// The original server fields for the Catalyst episode strip.
    pub number: Option<i64>,
    /// Optional synopsis shown below the current episode.
    pub overview: Option<String>,
    /// "F3 · Name", or the name alone without a number.
    pub header: String,
    /// Exact seconds for the desktop strip, which follows the player while the episode runs.
    pub runtime_seconds: Option<f64>,
    /// The server's playback position, subject to the usual resume limits.
    pub stored_seconds: Option<f64>,
    /// "52 Min." and, for a started one, "Noch 12 Min.".
    pub sub: Option<String>,
    /// Watched share while not watched.
    pub progress: Option<f32>,
    /// Watched.
    pub watched: bool,
    /// The still's address, chosen like the Mac's card (`imageURL(for: episode, maxHeight: 360)`, else the landscape
    /// picture of the title): `None` when the server has no picture for it (the card keeps its ground).
    pub image: Option<String>,
}

/// Where the episodes layer gets its data (`model.seasons`, `model.episodes`). Every call returns at once.
pub trait EpisodeSource: Send + Sync {
    /// The seasons of a series and the one to open on (`SeasonSelectionRule.choose` for the season the episode is in).
    #[allow(clippy::type_complexity)]
    fn seasons(&self, series: &str, hint: Option<&str>)
    -> Pending<Option<(Vec<SeasonRow>, usize)>>;
    /// The episodes of one season; `None` is a failure (the list stays as it was).
    fn episodes(&self, series: &str, season: &str) -> Pending<Option<Vec<EpisodeCardData>>>;
    /// The picture of an episode card: `address` (the card's still, sized for the device) is fetched; without one nothing is.
    fn still(&self, id: &str, address: Option<&str>) -> crate::player_card::StillSource;
}

/// The subtitle search of the open Audio and subtitles layer: one value, changed only by the screen's actions.
#[derive(Default)]
pub enum SearchState {
    /// The layer shows its columns.
    #[default]
    Closed,
    /// The search panel is up; `reported` is set once the finished download reloaded the title.
    Open {
        /// The core's search of the running title.
        vm: Arc<dyn SubtitleSearch>,
        /// The reload for the finished download was started.
        reported: bool,
    },
}

/// Where the screen stands while a switch runs. One value, one place that changes it ([`SwitchState::step`]).
#[derive(Default)]
pub enum SwitchState {
    /// No switch.
    #[default]
    Idle,
    /// The plan was asked; the answer decides.
    Planning(PlanAsk, Pending<Result<Switched, String>>),
}

impl SwitchState {
    /// Whether a plan is on its way.
    pub fn busy(&self) -> bool {
        matches!(self, SwitchState::Planning(..))
    }

    /// The ask in flight (tests).
    pub fn ask(&self) -> Option<&PlanAsk> {
        match self {
            SwitchState::Planning(a, _) => Some(a),
            SwitchState::Idle => None,
        }
    }

    /// Polls the answer once: back to `Idle` with the answer, or stay.
    pub fn step(&mut self) -> Option<(PlanAsk, Result<Switched, String>)> {
        let SwitchState::Planning(_, p) = self else {
            return None;
        };
        let answer = match p.0.try_recv() {
            Ok(a) => a,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(swiftly_l10n::tr("Der Titel lässt sich gerade nicht abspielen.").to_owned())
            }
        };
        let SwitchState::Planning(ask, _) = std::mem::take(self) else {
            return None;
        };
        Some((ask, answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subtitle_reload_is_a_switch_with_the_track() {
        let c = PlayerCalls::fold(vec![PlayerEffect::ReloadForSubtitle {
            id: "e1".into(),
            subtitle: 4,
            since: 12.0,
            paused: false,
        }]);
        assert_eq!(
            c.switch_to,
            Some(SwitchTo {
                id: "e1".into(),
                from_card: false,
                since: 12.0
            })
        );
        assert_eq!(c.reload_subtitle, Some(4));
        assert!(!c.close);
    }

    #[test]
    fn the_tracks_of_a_file_are_found_in_every_language() {
        let track = |kind: &str, index: i64| swiftly_model::MediaStream {
            type_: Some(kind.to_owned()),
            index: Some(index),
            ..Default::default()
        };
        let plan = swiftly_playback::playback_plan::PlaybackPlan {
            source: Some(swiftly_model::MediaSource {
                media_streams: Some(vec![
                    track("Video", 0),
                    track("Audio", 1),
                    track("Audio", 2),
                    track("Subtitle", 3),
                ]),
                ..Default::default()
            }),
            url: String::new(),
            method: swiftly_model::DeliveryMethod::DirectPlay,
            media_source_id: None,
            play_session_id: None,
            container: None,
            reasons: Vec::new(),
            offline_video_codec: None,
            item_id: None,
        };
        for language in ["de", "en", "ru"] {
            swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(language)));
            let facts = TechFacts::from_plan(&plan);
            swiftly_l10n::set_thread_locale(None);
            assert!(facts.video.is_some(), "{language}: no picture track");
            assert_eq!(facts.audios.len(), 2, "{language}: sound tracks");
            assert_eq!(facts.subtitles.len(), 1, "{language}: subtitles");
        }
    }

    #[test]
    fn a_quality_choice_folds_with_its_reload() {
        let q = Quality {
            direct_play: false,
            limit: 8,
        };
        let c = PlayerCalls::fold(vec![
            PlayerEffect::QualityChosen(q),
            PlayerEffect::ForgetPrepared,
            PlayerEffect::StartEpisode {
                id: "e1".into(),
                from_card: false,
                since: 30.0,
                paused: false,
            },
        ]);
        assert_eq!(c.quality, Some(q));
        assert!(c.forget_prepared);
        assert_eq!(c.switch_to.map(|s| s.since), Some(30.0));
        assert!(PlayerCalls::fold(Vec::new()).is_empty());
    }

    #[test]
    fn a_rate_is_written_in_the_language_of_the_app() {
        for (language, mega, kilo) in [
            ("de", "6,2 Mbit/s", "640 kbit/s"),
            ("en", "6.2 Mbps", "640 kbit/s"),
            ("ru", "6,2 Мбит/с", "640 кбит/с"),
        ] {
            swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(language)));
            let got = (rate_text(6_222_222.0), rate_text(640_000.0));
            swiftly_l10n::set_thread_locale(None);
            assert_eq!(got, (mega.to_owned(), kilo.to_owned()), "{language}");
        }
    }
}
