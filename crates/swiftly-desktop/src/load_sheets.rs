//! The two download sheets of the Mac app, hosted by the Downloads page: the add popover (`LoadPanel`, 320 wide) for a
//! film or a handful of titles and the season sheet (`LoadSelection`, the same menu box) for a series. The rules stay in
//! `swiftly-downloads` (`LoadSelection`, `DownloadRules`); this file holds the sheet state and the drawing.
//!
//! Other screens do not reach into the sheets. Their download button builds a [`LoadRequest`] and hands it to
//! `DownloadsScreen::request_load`.

use crate::browse::wide;
use crate::downloads_screen::{Dyn, widgets::sep};
use crate::forms::{self, Fm, sheet_line};
use crate::home::{ins, rgba};
use crate::load_panel::{
    BOX_BOTTOM, BOX_MARGIN, CLICK_W, LoadSpec, box_at, mac_load_panel, mono, pick_badge, plain,
    sheet_title,
};
use std::collections::HashMap;
use swiftly_design::tokens_generated::{color, touch};
use swiftly_downloads::item::{audio_streams, first_source};
use swiftly_downloads::load_selection::SeasonRight;
use swiftly_downloads::{
    Art, AudioStream, CheckboxState, DownloadAudioChoice, DownloadAudioOption, DownloadItem,
    DownloadManagerState as DownloadManager, DownloadRules, DownloadState, FootSpace,
    LoadSelection,
};
use swiftly_layout::{Align, Alignment, Axis, Rect};
use swiftly_model::Item;
use swiftly_rules::download_audio::{
    AudioTrackRules, language_options, preselected, track_options, wished_language,
};
use swiftly_rules::download_quality::DownloadQuality;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::popover::{MenuEntry, MenuItem};
use swiftly_ui::{Action, Cx, Env, Node, Paint, PressStyle, feel};
use swiftly_vm::{DownloadsIntent, DownloadsVm};

/// Which picture of a title a download saves along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The poster, 600 high (a film's, a series').
    Poster,
    /// The wide header image of a series, for its page in Downloads.
    Header,
    /// The picture of an episode (its landscape still), 220 high.
    Still,
}

/// Where the picture addresses of a download come from: the server's image rules (`AppModel.imageURL`,
/// `headerImageURL`). Without a server (the demo, tests) it knows none and nothing is fetched along.
#[derive(Clone, Default)]
pub struct Pictures(Option<Source>);

/// The lookup behind [`Pictures`].
type Source = std::sync::Arc<dyn Fn(&Item, Look) -> Option<String> + Send + Sync>;

impl Pictures {
    /// Pictures from `f`.
    pub fn new(f: impl Fn(&Item, Look) -> Option<String> + Send + Sync + 'static) -> Pictures {
        Pictures(Some(std::sync::Arc::new(f)))
    }

    /// The address of the `look` picture of `item`, when the server has one.
    pub fn address(&self, item: &Item, look: Look) -> Option<String> {
        self.0.as_ref().and_then(|f| f(item, look))
    }

    /// What the season sheet hands the engine to save along (`SeriesView.loadImages`): the series poster, its wide header
    /// under the header key, and the still of every chosen episode. Offline the rows then show pictures.
    pub fn for_episodes(&self, series: &Item, episodes: &[&Item]) -> HashMap<String, String> {
        let mut out = HashMap::new();
        if let Some(poster) = self.address(series, Look::Poster) {
            out.insert(series.id.clone(), poster);
        }
        if let Some(header) = self.address(series, Look::Header) {
            out.insert(DownloadManager::header_key(&series.id), header);
        }
        for e in episodes {
            if let Some(still) = self.address(e, Look::Still) {
                out.insert(e.id.clone(), still);
            }
        }
        out
    }
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Pictures(server)"
        } else {
            "Pictures(none)"
        })
    }
}

/// What a download button asks the Downloads page for.
#[derive(Clone, Debug)]
pub enum LoadRequest {
    /// The add popover for these titles (a film, or the episodes already chosen). `quality_select` is true when the
    /// server may convert, so the quality can be picked.
    Add {
        /// The bare title; the sheet's header makes "{title} laden".
        title: String,
        /// The titles, in the original quality.
        items: Vec<DownloadItem>,
        /// Image addresses to fetch along (id to address).
        images: HashMap<String, String>,
        /// Offer smaller versions.
        quality_select: bool,
        /// The audio tracks of each title (same order as `items`; empty = no choice of sound).
        streams: Vec<Vec<AudioStream>>,
        /// The button the popover hangs under (window points); `None` centres it.
        anchor: Option<Rect>,
    },
    /// The season sheet of a series. `episodes` holds the seasons that are already read (key: season id); the rest
    /// arrives through `DownloadsScreen::season_loaded`.
    Season {
        /// The account the downloads belong to.
        account: String,
        /// The series.
        series: Box<Item>,
        /// The seasons in display order.
        seasons: Vec<Item>,
        /// Episodes of the seasons read so far.
        episodes: HashMap<String, Vec<Item>>,
        /// Offer smaller versions.
        quality_select: bool,
        /// The button the sheet grows out of (window points); `None` centres it.
        anchor: Option<Rect>,
        /// The picture addresses the chosen episodes save along.
        pictures: Pictures,
    },
}

impl LoadRequest {
    /// The same request on an account the server does not rebuild files for (`downloadQualitySelectable` false): only the
    /// original, and no single sound track of a film.
    #[must_use]
    pub fn original_only(mut self) -> Self {
        match &mut self {
            LoadRequest::Add {
                quality_select,
                streams,
                ..
            } => {
                *quality_select = false;
                streams.clear();
            }
            LoadRequest::Season { quality_select, .. } => *quality_select = false,
        }
        self
    }
}

/// The open sheet.
#[derive(Clone)]
pub(crate) enum Sheet {
    Add(Box<AddSheet>),
    Season(Box<SeasonSheet>),
}

/// The rules of the track names and the preselected track: the shared core ones (what the Mac uses).
pub(crate) type TrackNames = swiftly_vm::TrackNames;

/// The rules with the language of the device, so a download's sound starts on what the player would start on.
fn rules_for(device_language: Option<String>) -> TrackNames {
    TrackNames::german().with_device_language(device_language)
}

/// Where the sound is a choice it starts on what the start rule would play: the audio language of the settings
/// (`tonSprache`, empty for none), then the language of the device; else on all tracks.
fn start_audio(
    rules: &TrackNames,
    streams: &[Vec<AudioStream>],
    options: &[DownloadAudioOption],
    audio_language: &str,
) -> DownloadAudioChoice {
    if options.len() <= 2 {
        return DownloadAudioChoice::All;
    }
    match streams {
        [one] => preselected(rules, options, one, audio_language),
        _ => wished_language(rules, options, audio_language)
            .map_or(DownloadAudioChoice::All, DownloadAudioChoice::Language),
    }
}

fn menu_of<T>(
    list: &[T],
    prefix: &str,
    text: impl Fn(&T) -> String,
    side: impl Fn(&T) -> Option<String>,
    on: impl Fn(&T) -> bool,
) -> Vec<MenuEntry> {
    list.iter()
        .enumerate()
        .map(|(i, t)| {
            let mut item = MenuItem::new(Action::from(format!("{prefix}{i}").as_str()), text(t))
                .checked(on(t));
            item.shortcut = side(t);
            MenuEntry::Item(item)
        })
        .collect()
}

/// What a level costs, behind its name in the list (`QualityPicker`): the size of `files` (bytes and runtime) in it, "≈"
/// before an estimate; nothing where no size is known.
fn level_size(q: DownloadQuality, files: &[(i64, Option<i64>)]) -> Option<String> {
    let bytes: i64 = files.iter().map(|(b, t)| q.estimated_bytes(*b, *t)).sum();
    (bytes > 0).then(|| {
        let about = if q.is_original() { "" } else { "\u{2248} " };
        format!("{about}{}", DownloadRules::size(bytes, sep()))
    })
}

fn sound_label(options: &[DownloadAudioOption], choice: &DownloadAudioChoice) -> String {
    options
        .iter()
        .find(|o| &o.choice == choice)
        .or(options.first())
        .map(|o| o.label.clone())
        .unwrap_or_default()
}

impl Sheet {
    /// Where the sheet hangs (the button that opened it).
    pub fn anchor(&self) -> Option<Rect> {
        match self {
            Sheet::Add(a) => a.anchor,
            Sheet::Season(s) => s.anchor,
        }
    }

    /// The spot the sheet and the list of its choices hang at: the middle of the button.
    pub fn spot(&self) -> Option<(f32, f32)> {
        self.anchor().map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    /// The menu a picker button of the sheet opens (`load.quality`, `load.sound`, `sel.quality`, `sel.sound`).
    pub fn menu(&self, key: &str) -> Option<Vec<MenuEntry>> {
        match (self, key) {
            (Sheet::Add(a), "load.quality") if a.pick => {
                let files: Vec<_> = a.base.iter().map(|i| (i.bytes, i.runtime_ticks)).collect();
                Some(menu_of(
                    &a.offered,
                    "load.q:",
                    |q| label(*q),
                    |q| level_size(*q, &files),
                    |q| *q == a.quality,
                ))
            }
            (Sheet::Add(a), "load.sound") if a.sound_pick() => Some(menu_of(
                &a.audio_opts,
                "load.a:",
                |o| o.label.clone(),
                |_| None,
                |o| o.choice == a.audio,
            )),
            (Sheet::Season(s), "sel.quality") => {
                let offered = s.sel.offered(s.select_quality);
                (offered.len() > 1).then(|| {
                    let chosen = s.sel.selected_episodes();
                    let files: Vec<_> = chosen
                        .iter()
                        .map(|e| (size_of(e), e.run_time_ticks))
                        .collect();
                    menu_of(
                        &offered,
                        "sel.q:",
                        |q| label(*q),
                        |q| level_size(*q, &files),
                        |q| *q == s.sel.quality,
                    )
                })
            }
            (Sheet::Season(s), "sel.sound") => {
                let rules = s.rules();
                let (options, chosen) = (s.sel.audio_options(&rules), s.sound(&rules));
                s.sel.audio_offered(&rules).then(|| {
                    menu_of(
                        &options,
                        "sel.a:",
                        |o| o.label.clone(),
                        |_| None,
                        |o| o.choice == chosen,
                    )
                })
            }
            _ => None,
        }
    }

    /// The keys that open a picker menu.
    pub const TRIGGERS: [&'static str; 4] =
        ["load.quality", "load.sound", "sel.quality", "sel.sound"];

    /// Every key the open sheet can report (the screen matches a tapped action against them).
    pub fn keys(&self) -> Vec<String> {
        match self {
            Sheet::Add(a) => {
                let mut v: Vec<String> = [
                    "load.quality",
                    "load.sound",
                    "load.go",
                    "load.queue",
                    "load.cell",
                    "load.clean",
                ]
                .map(str::to_owned)
                .to_vec();
                v.extend((0..a.offered.len()).map(|i| format!("load.q:{i}")));
                v.extend((0..a.audio_opts.len()).map(|i| format!("load.a:{i}")));
                v
            }
            Sheet::Season(s) => {
                let mut v: Vec<String> = [
                    "sel.all",
                    "sel.onlyun",
                    "sel.quality",
                    "sel.sound",
                    "sel.retry",
                    "sel.go",
                ]
                .map(str::to_owned)
                .to_vec();
                v.extend((0..s.sel.offered(s.select_quality).len()).map(|i| format!("sel.q:{i}")));
                v.extend((0..s.sel.audio_options(&s.rules()).len()).map(|i| format!("sel.a:{i}")));
                for season in &s.seasons {
                    v.push(format!("sel.box:{}", season.id));
                    v.push(format!("sel.open:{}", season.id));
                }
                v.extend(
                    s.sel
                        .all_episodes()
                        .iter()
                        .map(|e| format!("sel.ep:{}", e.id)),
                );
                v
            }
        }
    }
}

/// A level in the list (`QualityPicker.row`): "Original · Direct Play", "720p · 4 Mbit/s".
fn label(q: DownloadQuality) -> String {
    let t = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
    match (q.name(), swiftly_vm::download_rate_text(q, &t)) {
        (Some(n), Some(a)) => format!("{n} \u{00B7} {a}"),
        (Some(n), None) => n.to_owned(),
        _ => format!(
            "{} \u{00B7} {}",
            swiftly_l10n::tr("Original"),
            swiftly_l10n::tr("Direct Play")
        ),
    }
}

/// What the badge says (`DownloadQuality.badge`).
pub(crate) fn badge_label(q: DownloadQuality) -> String {
    if q.name().is_none() {
        swiftly_l10n::tr("Direct Play \u{00B7} Originalqualit\u{00E4}t").to_owned()
    } else {
        label(q)
    }
}

fn size_of(e: &Item) -> i64 {
    e.media_sources
        .as_deref()
        .and_then(<[_]>::first)
        .and_then(|s| s.size)
        .unwrap_or(0)
}

// ---- the add popover -------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct AddSheet {
    base: Vec<DownloadItem>,
    images: HashMap<String, String>,
    quality: DownloadQuality,
    offered: Vec<DownloadQuality>,
    pub pick: bool,
    pub spec: LoadSpec,
    clean: Vec<String>,
    streams: Vec<Vec<AudioStream>>,
    audio_opts: Vec<DownloadAudioOption>,
    audio: DownloadAudioChoice,
    pub anchor: Option<Rect>,
    device_language: Option<String>,
}

impl AddSheet {
    pub fn new(
        title: String,
        items: Vec<DownloadItem>,
        images: HashMap<String, String>,
        select: bool,
        mut streams: Vec<Vec<AudioStream>>,
        anchor: Option<Rect>,
        device_language: Option<String>,
    ) -> AddSheet {
        streams.resize(items.len(), Vec::new());
        // A film chooses one track, several titles choose a language that the files share.
        let rules = rules_for(device_language.clone());
        let audio_opts = match streams.as_slice() {
            [one] => track_options(&rules, one),
            many => language_options(&rules, many),
        };
        let audio = start_audio(&rules, &streams, &audio_opts, "");
        let files: Vec<(i64, Option<i64>)> =
            items.iter().map(|i| (i.bytes, i.runtime_ticks)).collect();
        let offered = DownloadQuality::offered(select, DownloadQuality::source_bitrate_of(&files));
        let pick = select && offered.len() > 1;
        let spec = LoadSpec {
            title,
            bytes: 0,
            converted: false,
            recomputed: false,
            can_clean: false,
            quality: None,
            sound: None,
            free: 0,
            free_after: 0,
            dispensable: 0,
            no_wlan: false,
        };
        AddSheet {
            base: items,
            images,
            quality: DownloadQuality::Original,
            offered,
            pick,
            spec,
            clean: Vec::new(),
            streams,
            audio_opts,
            audio,
            anchor,
            device_language,
        }
    }

    /// The same sheet with the audio language of the settings (`tonSprache`): the sound starts on it before the language of
    /// the device, as the player does.
    #[must_use]
    pub fn with_audio_language(mut self, audio_language: &str) -> Self {
        let rules = rules_for(self.device_language.clone());
        self.audio = start_audio(&rules, &self.streams, &self.audio_opts, audio_language);
        self
    }

    /// Whether the sound is a choice (all tracks and at least two more).
    pub fn sound_pick(&self) -> bool {
        self.audio_opts.len() > 2
    }

    fn version(&self) -> Vec<DownloadItem> {
        let rules = rules_for(self.device_language.clone());
        self.base
            .iter()
            .zip(&self.streams)
            .map(|(i, streams)| {
                let i = if self.pick {
                    i.in_quality(self.quality)
                } else {
                    i.clone()
                };
                i.with_audio(&rules, &self.audio, streams)
            })
            .collect()
    }

    /// Recomputes the numbers from the manager's space rules.
    pub fn refresh(&mut self, vm: &DownloadsVm<Dyn>, no_wlan: bool) {
        let v = self.version();
        let bytes: i64 = v.iter().map(|i| i.bytes).sum();
        let inq = vm.inquiry(bytes);
        let first = v.first();
        let shown = first.and_then(|i| i.quality).filter(|q| !q.is_original());
        let container = first
            .and_then(|i| i.container.as_deref())
            .map(str::to_uppercase);
        let quality = if self.pick {
            Some(badge_label(self.quality))
        } else {
            let parts: Vec<String> = shown.map(label).into_iter().chain(container).collect();
            (!parts.is_empty()).then(|| parts.join(" \u{00B7} "))
        };
        self.spec.bytes = bytes;
        self.spec.converted = v.iter().any(DownloadItem::streamed);
        self.spec.recomputed = v.iter().any(DownloadItem::converted);
        self.spec.can_clean = inq.suffices_to_clean_up() && !inq.dispensable.is_empty();
        self.spec.quality = quality;
        self.spec.sound = if self.sound_pick() {
            Some(sound_label(&self.audio_opts, &self.audio))
        } else {
            // A series brings the language along from its selection (`LoadFlow.audioName`).
            first.filter(|i| i.audio_index.is_some()).and_then(|i| {
                let key = i.audio_language.clone()?;
                let rules = rules_for(self.device_language.clone());
                Some(rules.language_label(&key).unwrap_or(key))
            })
        };
        self.spec.free = vm.free();
        self.spec.free_after = inq.free_after;
        self.spec.dispensable = inq.dispensable_bytes;
        self.spec.no_wlan = no_wlan;
        self.clean = inq.dispensable.iter().map(|d| d.id.clone()).collect();
    }

    /// A key of the sheet. `Some(true)` closes the sheet.
    pub fn act(&mut self, key: &str, vm: &DownloadsVm<Dyn>) -> Option<bool> {
        match key {
            "load.go" | "load.queue" | "load.cell" => {
                if key == "load.cell" {
                    let _ = vm.send(DownloadsIntent::OnlyOverWlan(false));
                }
                self.start(vm);
                Some(true)
            }
            _ if key.starts_with("load.q:") => {
                let i = key.trim_start_matches("load.q:").parse::<usize>().ok()?;
                self.quality = *self.offered.get(i)?;
                Some(false)
            }
            _ if key.starts_with("load.a:") => {
                let i = key.trim_start_matches("load.a:").parse::<usize>().ok()?;
                self.audio = self.audio_opts.get(i)?.choice.clone();
                Some(false)
            }
            "load.clean" => {
                let _ = vm.send(DownloadsIntent::Delete(self.clean.clone()));
                self.start(vm);
                Some(true)
            }
            _ => None,
        }
    }

    fn start(&self, vm: &DownloadsVm<Dyn>) {
        let items = self.version();
        // Only what newly joins: a title that had failed before would count as failed at once.
        let new = items
            .iter()
            .map(|i| i.id.clone())
            .filter(|id| vm.item(id).is_none())
            .collect();
        watch_start(vm, new);
        let _ = vm.send(DownloadsIntent::Start {
            items,
            images: self.images.clone(),
            // The sheet has judged the space, as on the Mac (`trigger`, `checkSpace: false`). A second judgement refused the
            // batch without a word while the space of the removed titles was not measured yet.
            check_space: false,
        });
    }
}

// ---- a start that fails at once ---------------------------------------------------------------------------------------

/// How long a start is watched (`DownloadManager.immediateFailed`).
const WATCH_MS: f64 = 4000.0;

/// Titles a sheet just started. The sheet is gone by the time one fails, so the watch does not live in it.
struct Started {
    vm: DownloadsVm<Dyn>,
    ids: Vec<String>,
    until: Option<f64>,
}

thread_local! {
    static STARTED: std::cell::RefCell<Vec<Started>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn watch_start(vm: &DownloadsVm<Dyn>, ids: Vec<String>) {
    if !ids.is_empty() {
        let vm = vm.clone();
        STARTED.with(|s| {
            s.borrow_mut().push(Started {
                vm,
                ids,
                until: None,
            });
        });
    }
}

/// Posts one hint per start of which a title failed within four seconds, as the Mac does. True while a start is watched.
pub fn report_failed_starts(now: f64) -> bool {
    STARTED.with(|s| {
        let mut started = s.borrow_mut();
        started.retain_mut(|w| {
            if now >= *w.until.get_or_insert(now + WATCH_MS) {
                return false;
            }
            let failed =
                w.vm.entries()
                    .into_iter()
                    .find(|i| i.state == DownloadState::Error && w.ids.contains(&i.id));
            if let Some(item) = failed {
                crate::desk::post_hint(item.reason.as_deref().map_or_else(
                    || swiftly_l10n::tr("Der Download ist gescheitert.").to_owned(),
                    |r| {
                        let reason = swiftly_l10n::t(r);
                        swiftly_l10n::t_args(
                            "Der Download ist gescheitert. %@",
                            &[reason.as_str().into()],
                        )
                    },
                ));
                return false;
            }
            true
        });
        !started.is_empty()
    })
}

// ---- the season sheet ------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct SeasonSheet {
    pub sel: LoadSelection,
    series: Item,
    seasons: Vec<Item>,
    account: String,
    open: Option<String>,
    free: i64,
    stored: HashMap<String, DownloadState>,
    select_quality: bool,
    pub anchor: Option<Rect>,
    pictures: Pictures,
    device_language: Option<String>,
    /// `tonSprache`: the audio language of the settings, empty for none.
    audio_language: String,
}

impl SeasonSheet {
    pub fn new(
        account: String,
        series: Item,
        seasons: Vec<Item>,
        episodes: HashMap<String, Vec<Item>>,
        select_quality: bool,
        anchor: Option<Rect>,
        pictures: Pictures,
    ) -> SeasonSheet {
        let ids = seasons.iter().map(|s| s.id.clone()).collect();
        let mut sel = LoadSelection::new(ids, episodes);
        if sel.batches().is_empty() {
            sel.finish_load();
        }
        SeasonSheet {
            sel,
            series,
            seasons,
            account,
            open: None,
            free: 0,
            stored: HashMap::new(),
            select_quality,
            anchor,
            pictures,
            device_language: None,
            audio_language: String::new(),
        }
    }

    /// The same sheet with the audio language of the settings (`tonSprache`): the sound starts on it before the language of
    /// the device, as the player does.
    #[must_use]
    pub fn with_audio_language(mut self, audio_language: &str) -> Self {
        audio_language.clone_into(&mut self.audio_language);
        self
    }

    /// The sound the sheet starts on (the choice made in it, else the start rule's).
    fn sound(&self, rules: &TrackNames) -> DownloadAudioChoice {
        self.sel.audio(rules, &self.audio_language)
    }

    /// The same sheet with the language of the device (`None` when the host does not know it).
    #[must_use]
    pub fn with_device_language(mut self, tag: Option<String>) -> Self {
        self.device_language = tag;
        self
    }

    /// The track rules of this sheet (with the language of the device).
    fn rules(&self) -> TrackNames {
        rules_for(self.device_language.clone())
    }

    /// Reads which episodes are already in the list and the free space.
    pub fn refresh(&mut self, vm: &DownloadsVm<Dyn>) {
        self.stored = vm.entries().into_iter().map(|d| (d.id, d.state)).collect();
        self.sel.set_present(self.stored.keys().cloned());
        self.free = vm.free();
    }

    fn episodes_of(&self, season: &str) -> Vec<Item> {
        self.sel.episodes.get(season).cloned().unwrap_or_default()
    }

    /// The titles the selection yields, in the chosen quality.
    pub fn items(&self, now: f64) -> Vec<DownloadItem> {
        let rules = self.rules();
        let choice = self.sound(&rules);
        self.sel
            .selected_episodes()
            .iter()
            .map(|e| {
                let src = e.media_sources.as_deref().and_then(<[_]>::first);
                let mut d = DownloadItem::new(
                    e.id.clone(),
                    self.account.clone(),
                    Art::Episode,
                    e.name.clone(),
                    size_of(e),
                    now,
                );
                d.series = Some(self.series.name.clone());
                d.series_identifier = Some(self.series.id.clone());
                d.season = e.parent_index_number;
                d.episode = e.index_number;
                d.runtime_ticks = e.run_time_ticks;
                d.container = src.and_then(|s| s.container.clone());
                d.source = src.and_then(|s| s.id.clone());
                d.in_quality(self.sel.quality).with_audio(
                    &rules,
                    &choice,
                    &audio_streams(first_source(e)),
                )
            })
            .collect()
    }

    /// What "Laden" leads to (`sheetShow(newOne, title: current.name)`): the download sheet of the chosen episodes, which
    /// asks for space and Wi-Fi and starts them. `None` while nothing is chosen.
    pub fn confirmation(&self, now: f64) -> Option<AddSheet> {
        let items = self.items(now);
        if items.is_empty() {
            return None;
        }
        let images = self
            .pictures
            .for_episodes(&self.series, &self.sel.selected_episodes());
        Some(AddSheet::new(
            self.series.name.clone(),
            items,
            images,
            false,
            Vec::new(),
            self.anchor,
            self.device_language.clone(),
        ))
    }

    /// A key of the sheet, all but "Laden" ([`Self::confirmation`]). `Some(true)` closes the sheet.
    pub fn act(&mut self, key: &str) -> Option<bool> {
        let k = key.strip_prefix("sel.")?;
        if k == "all" {
            let all: Vec<Item> = self.sel.all_episodes().into_iter().cloned().collect();
            let refs: Vec<&Item> = all.iter().collect();
            self.sel.toggle(&refs);
        } else if k == "onlyun" {
            self.sel.only_unwatched = !self.sel.only_unwatched;
            self.sel.new_compute();
        } else if let Some(id) = k.strip_prefix("box:") {
            let list = self.episodes_of(id);
            let refs: Vec<&Item> = list.iter().collect();
            let vis = self.sel.visible(&refs);
            self.sel.toggle(&vis);
        } else if let Some(id) = k.strip_prefix("open:") {
            self.open = if self.open.as_deref() == Some(id) {
                None
            } else {
                Some(id.to_owned())
            };
        } else if let Some(id) = k.strip_prefix("ep:") {
            let all: Vec<Item> = self.sel.all_episodes().into_iter().cloned().collect();
            let one: Vec<&Item> = all.iter().filter(|e| e.id == id).collect();
            self.sel.toggle(&one);
        } else if let Some(i) = k.strip_prefix("q:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(q) = self.sel.offered(self.select_quality).get(i) {
                self.sel.quality = *q;
            }
        } else if let Some(i) = k.strip_prefix("a:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(o) = self.sel.audio_options(&self.rules()).get(i) {
                self.sel.audio_chosen = Some(o.choice.clone());
            }
        } else if k == "retry" {
            self.sel.begin_load();
        } else {
            return None;
        }
        self.sel.reset_quality_if_gone(self.select_quality);
        Some(false)
    }
}

/// The least and the most height of the rows' scroll view.
const LIST_H: (f32, f32) = (58.0, 440.0);

fn numbers(count: usize, bytes: i64) -> String {
    format!(
        "{} \u{00B7} {}",
        count_label(count),
        DownloadRules::size(bytes, sep())
    )
}

fn count_label(count: usize) -> String {
    if count == 1 {
        swiftly_l10n::tr("1 Folge").to_owned()
    } else {
        swiftly_l10n::plural("%lld Folgen", count as i64, &[])
    }
}

/// The 22 pt box of a row: empty ring, accent disc with a minus (some) or a check (all), or the quiet check (already there).
fn box_image(icons: &Icons, k: CheckboxState) -> Node {
    let disc = |glyph: &str, pt: f32, outlined: bool| {
        Node::rect(color(crate::look_glow::accent()), 11.0)
            .frame(Some(22.0), Some(22.0), Alignment::CENTER)
            .overlay(
                icons.node(glyph, pt, outlined, color(crate::look_glow::on_accent())),
                Alignment::CENTER,
            )
    };
    let n = match k {
        CheckboxState::Empty => {
            Node::rect(rgba(color::TEXT_PRIMARY, 0.0), 11.0).paint(Paint::Stroke {
                color: color(color::TEXT_TERTIARY),
                width: 1.6,
                radius: 11.0,
            })
        }
        CheckboxState::Part => disc("minus", 13.0, true),
        CheckboxState::Full => disc("check", 11.0, false),
        CheckboxState::Present => icons.node("check", 15.0, false, color(color::TEXT_PRIMARY)),
    };
    n.frame(Some(22.0), Some(22.0), Alignment::CENTER)
        .opacity(1.0, feel::toggle())
}

#[allow(clippy::too_many_arguments)]
fn row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    box_key: &str,
    open_key: &str,
    k: CheckboxState,
    title: &str,
    right: &str,
    small: bool,
    inset: f32,
    expanded: Option<bool>,
    quiet: bool,
) -> Node {
    let hit = box_image(icons, k);
    let value = match k {
        CheckboxState::Part => swiftly_l10n::tr("teilweise"),
        CheckboxState::Present => swiftly_l10n::tr("geladen"),
        _ => "",
    };
    let bx = if k == CheckboxState::Present {
        hit.a11y(A11yNode::new("", Role::Button, title).with_value(value))
    } else {
        forms::tappable(hit, f, box_key, 18.0)
            .press_style(PressStyle::Button)
            .hover_grow()
            .a11y(
                A11yNode::new("", Role::Button, title)
                    .with_value(value)
                    .with_selected(k == CheckboxState::Full),
            )
    };
    // Without an arrow the row does the same as the circle, so a screen reader reads it once.
    let bx = if expanded.is_none() {
        bx.a11y_hidden()
    } else {
        bx
    };
    let c = if k == CheckboxState::Present || quiet {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_PRIMARY
    };
    let mut parts = vec![
        plain(
            cx,
            title,
            if small { 13.0 } else { 15.0 },
            if small { 500 } else { 600 },
            c,
        ),
        Node::rest(),
        mono(cx, right, 13.0, color::TEXT_TERTIARY),
    ];
    if let Some(open) = expanded {
        parts.push(
            icons
                .node(
                    if open { "caret-down" } else { "caret-right" },
                    13.0,
                    true,
                    color(color::TEXT_PRIMARY),
                )
                .a11y_hidden(),
        );
    }
    let main = forms::tappable(
        wide(
            Node::hstack(Align::Center, Some(8.0), parts),
            Alignment::LEADING,
        ),
        f,
        open_key,
        10.0,
    )
    .press_style(PressStyle::Row)
    .a11y(
        A11yNode::new("", Role::Button, title)
            .with_value(right.to_owned())
            .with_selected(expanded.is_none() && k == CheckboxState::Full),
    );
    // The episode row is 52 high, the season row one step above with 58. The circle's hit area of 44 ends 11 beside it.
    Node::hstack(Align::Center, Some(11.0), vec![bx, main])
        .padding(ins(0.0, inset, 0.0, 16.0))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(if small { 52.0 } else { 58.0 }),
            align: Some(Alignment::LEADING),
            ..swiftly_layout::FlexFrame::default()
        })
}

fn series_right(s: &SeasonSheet) -> String {
    let all: Vec<&Item> = s.sel.all_episodes();
    if s.sel.loads {
        return swiftly_l10n::tr("wird gelesen \u{2026}").to_owned();
    }
    if s.sel.state_all() == CheckboxState::Present {
        return swiftly_l10n::tr("alles da").to_owned();
    }
    if !all.is_empty() && s.sel.visible(&all).is_empty() {
        return swiftly_l10n::tr("alles gesehen").to_owned();
    }
    numbers(s.sel.takeable(&all).len(), s.sel.bytes_from(&all))
}

fn series_card(cx: &Cx, icons: &Icons, f: &Fm, s: &SeasonSheet) -> Node {
    let all: Vec<&Item> = s.sel.all_episodes();
    let k = s.sel.checkbox_state(&all, !s.sel.loads);
    let first = row(
        cx,
        icons,
        f,
        "sel.all",
        "sel.all",
        k,
        swiftly_l10n::tr("Ganze Serie"),
        &series_right(s),
        false,
        16.0,
        None,
        false,
    );
    let on = s.sel.only_unwatched;
    let switch = Node::hstack(
        Align::Center,
        Some(touch::SPACE_MD),
        vec![
            plain(
                cx,
                swiftly_l10n::tr("Nur ungesehene"),
                15.0,
                600,
                color::TEXT_PRIMARY,
            ),
            Node::rest(),
            forms::toggle_switch_mac(on, true),
        ],
    );
    let switch = forms::tappable(wide(switch, Alignment::LEADING), f, "sel.onlyun", 10.0)
        .press_style(PressStyle::Row)
        .a11y(
            A11yNode::new("", Role::Switch, swiftly_l10n::tr("Nur ungesehene")).with_selected(on),
        );
    let note = note(
        cx,
        swiftly_l10n::tr("Entscheidet, was ein Haken ausw\u{00E4}hlt."),
    );
    let toggle = Node::vstack(
        Align::Start,
        Some(4.0),
        vec![switch, wide(note, Alignment::LEADING)],
    )
    .padding(ins(
        touch::SPACE_MD,
        touch::SPACE_LG,
        touch::SPACE_MD,
        touch::SPACE_LG,
    ));
    cardify(vec![first, sheet_line(), wide(toggle, Alignment::LEADING)])
}

/// `Theme.cornerCard`.
const CARD_RADIUS: f32 = swiftly_ui::corner::CARD;

fn cardify(rows: Vec<Node>) -> Node {
    wide(
        Node::vstack(Align::Start, Some(0.0), rows),
        Alignment::LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_RAISED), CARD_RADIUS),
        Alignment::CENTER,
    )
    .padding(ins(0.0, touch::SPACE_LG, 0.0, touch::SPACE_LG))
}

fn season_card(cx: &Cx, icons: &Icons, f: &Fm, s: &SeasonSheet) -> Node {
    let mut rows = Vec::new();
    for (nr, season) in s.seasons.iter().enumerate() {
        let list = s.episodes_of(&season.id);
        let refs: Vec<&Item> = list.iter().collect();
        let own = s.sel.visible(&refs);
        let k = s.sel.checkbox_state(&refs, true);
        let right =
            match s
                .sel
                .season_right(s.sel.episodes.get(&season.id).map(Vec::as_slice), &own, k)
            {
                SeasonRight::Reading => swiftly_l10n::tr("wird gelesen \u{2026}").to_owned(),
                SeasonRight::Dash => "\u{2014}".to_owned(),
                SeasonRight::NoEpisodes => swiftly_l10n::tr("Keine Folgen").to_owned(),
                SeasonRight::AllWatched => swiftly_l10n::tr("alles gesehen").to_owned(),
                SeasonRight::AllThere => swiftly_l10n::tr("alles da").to_owned(),
                SeasonRight::Count(n) => count_label(n),
            };
        let open = s.open.as_deref() == Some(season.id.as_str());
        rows.push(row(
            cx,
            icons,
            f,
            &format!("sel.box:{}", season.id),
            &format!("sel.open:{}", season.id),
            k,
            &season.name,
            &right,
            false,
            16.0,
            Some(open),
            false,
        ));
        if open {
            for e in &own {
                let stored = s.stored.get(&e.id);
                let state = if stored.is_some() {
                    CheckboxState::Present
                } else if s.sel.selected.contains(&e.id) {
                    CheckboxState::Full
                } else {
                    CheckboxState::Empty
                };
                let watched = e.user_data.as_ref().and_then(|d| d.played).unwrap_or(false);
                // A size the server does not name is a dash.
                let size = match size_of(e) {
                    b if b > 0 => DownloadRules::size(b, sep()),
                    _ => "\u{2014}".to_owned(),
                };
                let right = match stored {
                    Some(DownloadState::Done) => swiftly_l10n::tr("geladen").to_owned(),
                    Some(DownloadState::Loads) => swiftly_l10n::tr("l\u{00E4}dt").to_owned(),
                    Some(_) => swiftly_l10n::tr("wartet").to_owned(),
                    None if watched => format!("{} \u{00B7} {size}", swiftly_l10n::tr("gesehen")),
                    None => size,
                };
                let key = format!("sel.ep:{}", e.id);
                rows.push(sheet_line());
                // The episode rows come in on the curve the card grows with.
                rows.push(
                    row(
                        cx, icons, f, &key, &key, state, &e.name, &right, true, 38.0, None, watched,
                    )
                    .appear_from(1.0, 0.0)
                    .opacity(1.0, feel::sheet()),
                );
            }
        }
        if nr + 1 < s.seasons.len() {
            rows.push(sheet_line());
        }
    }
    cardify(rows)
}

fn footer(cx: &Cx, icons: &Icons, f: &Fm, s: &SeasonSheet) -> Node {
    let n = s.sel.selected.len();
    let bytes = s.sel.bytes();
    let left = if n == 0 {
        swiftly_l10n::tr("Nichts gew\u{00E4}hlt").to_owned()
    } else {
        numbers(n, bytes)
    };
    let space = match s.sel.foot_space(s.free) {
        FootSpace::Free(rest) => mono(
            cx,
            &swiftly_l10n::t_args("Danach %@ frei", &[DownloadRules::size(rest, sep()).into()]),
            13.0,
            color::TEXT_TERTIARY,
        ),
        FootSpace::Few(missing) => Node::hstack(
            Align::Center,
            Some(4.0),
            vec![
                icons
                    .node("info", 13.0, true, color(crate::look_glow::warning()))
                    .a11y_hidden(),
                mono(
                    cx,
                    &swiftly_l10n::t_args(
                        "%@ zu wenig",
                        &[DownloadRules::size(missing, sep()).into()],
                    ),
                    13.0,
                    crate::look_glow::warning(),
                ),
            ],
        ),
    };
    let head = Node::hstack(
        Align::Center,
        Some(touch::SPACE_SM),
        vec![
            plain(cx, &left, 13.0, 500, color::TEXT_PRIMARY),
            Node::rest(),
            space,
        ],
    )
    .padding(ins(0.0, touch::SPACE_LG, 0.0, touch::SPACE_LG));
    let offered = s.sel.offered(s.select_quality);
    let choice = offered.len() > 1;
    let mut quality = vec![pick_badge(
        cx,
        icons,
        if s.sel.quality.name().is_none() {
            "check"
        } else {
            "arrows-in-simple"
        },
        swiftly_l10n::tr("Qualit\u{00E4}t"),
        &badge_label(s.sel.quality),
        choice.then_some("sel.quality"),
    )];
    if !s.select_quality {
        quality.push(note(
            cx,
            swiftly_l10n::tr(
                "Kleinere Fassungen gibt der Server f\u{00FC}r dieses Konto nicht frei.",
            ),
        ));
    }
    let quality = wide(
        Node::vstack(Align::Start, Some(4.0), quality),
        Alignment::LEADING,
    )
    .padding(ins(0.0, touch::SPACE_LG, 0.0, touch::SPACE_LG));
    let rules = s.rules();
    let sound = s.sel.audio_offered(&rules).then(|| {
        wide(
            pick_badge(
                cx,
                icons,
                "speaker-high",
                swiftly_l10n::tr("Ton"),
                &sound_label(&s.sel.audio_options(&rules), &s.sound(&rules)),
                Some("sel.sound"),
            ),
            Alignment::LEADING,
        )
        .padding(ins(0.0, touch::SPACE_LG, 0.0, touch::SPACE_LG))
    });
    let go = if n == 0 {
        swiftly_l10n::tr("Laden").to_owned()
    } else {
        swiftly_l10n::plural("%lld Folgen laden", n as i64, &[(n as i64).into()])
    };
    let button = load_button(cx, icons, f, "sel.go", &go, n > 0).padding(ins(
        0.0,
        touch::SPACE_LG,
        0.0,
        touch::SPACE_LG,
    ));
    let mut col = vec![sheet_line(), head, quality];
    col.extend(sound);
    col.push(button);
    Node::vstack(Align::Start, Some(8.0), col).padding(ins(4.0, 0.0, 8.0, 0.0))
}

/// The quiet sentence of a sheet, under what it explains.
fn note(cx: &Cx, s: &str) -> Node {
    crate::home::text(
        cx,
        s,
        forms::mac::style(forms::mac::SHEET_NOTE),
        color::TEXT_TERTIARY,
        None,
        swiftly_text::Align::Start,
    )
}

/// The footer's button (`.primary(lockedArea: raised)`): the white one with the arrow; while nothing is chosen the raised
/// surface with quiet words, for the sheet itself has the grey of a locked button.
fn load_button(cx: &Cx, icons: &Icons, f: &Fm, key: &str, label: &str, enabled: bool) -> Node {
    let a11y = A11yNode::new("", Role::Button, label);
    if enabled {
        return forms::button(
            cx,
            icons,
            f,
            key,
            label,
            Some("arrow-down"),
            true,
            false,
            true,
        )
        .a11y(a11y);
    }
    let ink = color::TEXT_TERTIARY;
    let (glyph, gap) = forms::mac::BUTTON_GLYPH;
    let (h, corner) = forms::mac::PRIMARY;
    let words = Node::hstack(
        Align::Center,
        Some(gap),
        vec![
            icons
                .node("arrow-down", glyph, true, color(ink))
                .a11y_hidden(),
            crate::home::text(
                cx,
                label,
                forms::mac::style(forms::mac::BUTTON_PRIMARY),
                ink,
                Some(1),
                swiftly_text::Align::Center,
            ),
        ],
    );
    wide(words, Alignment::CENTER)
        .frame(None, Some(h), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_RAISED), corner),
            Alignment::CENTER,
        )
        .key(key)
        .disabled(true)
        .a11y(a11y)
}

fn season_content(cx: &Cx, icons: &Icons, env: &Env, s: &SeasonSheet) -> Node {
    let f = forms::fm(env);
    let title = sheet_title(cx, &s.series.name);
    let title_h = title.fitted_height(CLICK_W);
    let mut col = vec![title];
    if s.sel.disrupted && s.sel.all_episodes().is_empty() {
        // `DisturbHint(spacingTop: 10)`: the pages' own words for a server that is silent.
        let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
            "%@ antwortet nicht. L\u{00E4}uft er noch, oder h\u{00E4}ngt das WLAN?",
        ));
        let hint =
            crate::home::status_inline(cx, icons, "hard-drive-x", &title, &text, "sel.retry");
        col.push(wide(hint, Alignment::CENTER).padding(ins(10.0, 0.0, touch::SPACE_LG, 0.0)));
    } else {
        let body = Node::vstack(
            Align::Start,
            Some(12.0),
            vec![series_card(cx, icons, &f, s), season_card(cx, icons, &f, s)],
        )
        .padding(ins(0.0, 0.0, 12.0, 0.0));
        let foot = footer(cx, icons, &f, s);
        // As tall as the cards, at most 440, and never so tall that the footer leaves the window.
        let taken = title_h + foot.fitted_height(CLICK_W) + BOX_BOTTOM;
        let room = env.size.h - 2.0 * BOX_MARGIN - taken;
        let h = body
            .fitted_height(CLICK_W)
            .clamp(LIST_H.0, LIST_H.1)
            .min(room.max(LIST_H.0));
        // The card grows and shrinks with the rows (`withAnimation(Theme.sheetMotion) { contentHeight = new }`).
        col.push(
            Node::scroll(Axis::Vertical, None, body)
                .key("season-scroll")
                .animated_frame(None, Some(h), Alignment::TOP_LEADING, feel::sheet()),
        );
        col.push(foot);
    }
    col.push(Node::fixed(0.0, BOX_BOTTOM));
    Node::vstack(Align::Start, Some(0.0), col)
}

/// The node of an open sheet (`MenuAtPointer`): a menu box without a dim. It grows out of its top left corner, 18 under the
/// click (a button without a known click: under its middle), pushed back 12 inside the window; without a spot it stands in
/// the middle. A click beside it closes it.
pub(crate) fn sheet_node(cx: &Cx, icons: &Icons, env: &Env, s: &Sheet) -> Node {
    match s {
        Sheet::Add(a) => mac_load_panel(cx, icons, env, &a.spec, a.pick, a.sound_pick(), s.spot()),
        Sheet::Season(x) => box_at(
            season_content(cx, icons, env, x),
            &x.series.name,
            "season-box",
            s.spot(),
            env,
            "load.close",
        ),
    }
}

#[cfg(test)]
mod device_language_tests {
    use super::*;
    use swiftly_downloads::{Art, DownloadItem};

    fn track(index: i64, language: &str, is_default: bool) -> AudioStream {
        AudioStream {
            codec: Some("eac3".into()),
            kind: "Audio".into(),
            language: Some(language.into()),
            display_title: None,
            channels: Some(6),
            is_default: Some(is_default),
            index: Some(index),
        }
    }

    fn sheet(device_language: Option<&str>) -> AddSheet {
        let film = DownloadItem::new("film", "acct", Art::Film, "Film", 1_000_000, 0.0);
        // An English file with a German dub; the file's default is the English track.
        let streams = vec![vec![track(1, "eng", true), track(2, "ger", false)]];
        AddSheet::new(
            "Film".into(),
            vec![film],
            HashMap::new(),
            false,
            streams,
            None,
            device_language.map(str::to_owned),
        )
    }

    #[test]
    fn the_sound_of_a_download_starts_on_the_device_language_like_the_player() {
        assert_eq!(sheet(Some("de-DE")).audio, DownloadAudioChoice::Track(2));
        assert_eq!(
            sheet(Some("en_US.UTF-8")).audio,
            DownloadAudioChoice::Track(1)
        );
    }

    /// The sheets started on the language of the device alone, so a German device with "English" in the settings still
    /// started on the German dub; the settings come first, as in the player.
    #[test]
    fn the_audio_language_of_the_settings_comes_before_the_device_language_in_the_sheets() {
        assert_eq!(
            sheet(Some("de-DE")).with_audio_language("English").audio,
            DownloadAudioChoice::Track(1)
        );
        assert_eq!(
            sheet(Some("en-US")).with_audio_language("Deutsch").audio,
            DownloadAudioChoice::Track(2)
        );
        // A setting the file does not hold falls back to the device language.
        assert_eq!(
            sheet(Some("de-DE")).with_audio_language("Français").audio,
            DownloadAudioChoice::Track(2)
        );
        // Several titles choose a language.
        let titles = || {
            let film = |id: &str| DownloadItem::new(id, "acct", Art::Film, id, 1_000_000, 0.0);
            let streams = vec![
                vec![track(1, "eng", true), track(2, "ger", false)],
                vec![track(1, "eng", true), track(2, "ger", false)],
            ];
            AddSheet::new(
                "Two".into(),
                vec![film("a"), film("b")],
                HashMap::new(),
                false,
                streams,
                None,
                Some("de-DE".into()),
            )
        };
        let english = DownloadAudioChoice::Language("English".into());
        assert_eq!(titles().with_audio_language("English").audio, english);
        assert_eq!(
            titles().audio,
            DownloadAudioChoice::Language("Deutsch".into())
        );
    }

    #[test]
    fn the_season_sheet_starts_on_the_audio_language_of_the_settings_then_the_device_language() {
        let episodes: Vec<Item> = serde_json::from_str(
            r#"[{"Id":"e1","Name":"One","IndexNumber":1,"ParentIndexNumber":1,"MediaSources":[{"Id":"m","Size":1000,"MediaStreams":[
                {"Type":"Audio","Index":1,"Language":"eng","IsDefault":true,"Codec":"eac3","Channels":6},
                {"Type":"Audio","Index":2,"Language":"ger","Codec":"eac3","Channels":6}]}]}]"#,
        )
        .expect("episodes");
        let season = Item {
            id: "s1".into(),
            ..Item::default()
        };
        let sheet = |setting: &str| {
            let mut s = SeasonSheet::new(
                "acct".into(),
                Item::default(),
                vec![season.clone()],
                HashMap::from([("s1".to_owned(), episodes.clone())]),
                false,
                None,
                Pictures::default(),
            )
            .with_device_language(Some("de-DE".into()))
            .with_audio_language(setting);
            let all: Vec<&Item> = episodes.iter().collect();
            s.sel.toggle(&all);
            s
        };
        let start = |s: &SeasonSheet| s.sound(&s.rules());
        assert_eq!(
            start(&sheet("")),
            DownloadAudioChoice::Language("Deutsch".into())
        );
        assert_eq!(
            start(&sheet("English")),
            DownloadAudioChoice::Language("English".into())
        );
    }

    #[test]
    fn without_a_device_language_or_a_matching_track_all_tracks_stay_the_start() {
        assert_eq!(sheet(None).audio, DownloadAudioChoice::All);
        assert_eq!(sheet(Some("fr-FR")).audio, DownloadAudioChoice::All);
    }
}
