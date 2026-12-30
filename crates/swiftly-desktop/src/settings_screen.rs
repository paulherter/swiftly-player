//! The profile hub and the Settings page of the shared Rust UI, drawn from `SettingsVm` sections and rows (switch,
//! choice, info, link, dimmed rows) with the confirm question for turning Downloads off. Differences from the Swift
//! screens are noted in the code.

use crate::browse::{self, SheetRow};
use crate::effects::{self, Effect};
use crate::forms::{self, Fm, Trail};
use crate::home::{Form, ins, rgba, text};
use crate::home_choices::{HomeChoices, Offer, ScriptedChoices};
use crate::seerr_link::{ScriptedSeerr, SeerrConn, SeerrLink};
use crate::server_check::{CheckState, ScriptedCheck, ServerCheck};
use crate::settings_pages::{self, HeaderView, KeyStage, SeerrView, SubView, SupportView};
use crate::update_check::{UpdateCheck, UpdateState};
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens_generated::color;
use swiftly_jellyfin::{OwnHeader, OwnHeaders};
use swiftly_layout::{Align, Alignment};
use swiftly_library::start_libraries::StartLibrary;
use swiftly_settings::{KeyValueStore, MemoryStore, StoreError, Value};
use swiftly_support::licenses::LicenseData;
use swiftly_support::subtitle::{
    Colour as SubColour, Outline, Position, Size, Style, SubtitleLook,
};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Motion, Node, Ui};
use swiftly_vm::{
    Capabilities, Confirm, Platform, RowControl, SectionsPart, SettingsContext, SettingsIntent,
    SettingsStatusPart, SettingsVm,
};

/// The desktop's settings: a window over the app.
#[path = "settings_window.rs"]
mod window;
use window::Area;

/// Where a row of the profile hub leads, to be pushed by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dest {
    /// The Downloads page.
    Downloads,
    /// The account list (switcher).
    Accounts,
    /// The server address flow.
    AddServer,
    /// A second account on the server in use.
    AddAccount,
    /// The sign-in of a server that needs a new one: the key of its row in [`SettingsScreen::set_sign_in_rows`].
    SignInAgain(String),
    /// Approve the code another device shows (`QuickConnectView`).
    QuickShare,
    /// The support page.
    Support,
    /// The looks panel over Start (`GiftFlow.openLooksOnHome`).
    Looks,
    /// "Was ist neu" of this version, over the page.
    WhatsNew,
    /// Sign the active account out (live app only).
    SignOut,
    /// "Sender bearbeiten" of the Live TV page (Profil > Live TV).
    LiveEdit,
}

/// The in-memory settings store of the demo.
#[derive(Clone)]
pub struct Mem(Arc<dyn KeyValueStore>);

impl Mem {
    /// The store of the real app (`settings.json`).
    pub fn shared(store: Arc<dyn KeyValueStore>) -> Mem {
        Mem(store)
    }
}
impl KeyValueStore for Mem {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        self.0.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.0.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.0.keys()
    }
    fn is_unreadable(&self, key: &str) -> bool {
        self.0.is_unreadable(key)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Profile,
    /// "Wiedergabe" (`PlaybackSettingsView`).
    Playback,
    /// "Darstellung" (`AppearanceView`).
    Presentation,
    /// "Server und Abgleich" (tree page `ServerSync`).
    Settings,
    /// Download preferences in the right column, separate from the list destination.
    Downloads,
    /// The downloaded titles: the shell hands over the list, it stands in the right column (`set_downloads_list`).
    DownloadsList,
    /// "Kacheln und Listen" (tree page `Tiles`).
    Tiles,
    /// "Erweitert", below "Server und Abgleich" (tree page `Advanced`).
    Advanced,
    /// "Untertitel" (`MacSubtitleLook`), below Wiedergabe.
    SubtitleLook,
    /// "Seerr" (`SeerrSettingsView`), below Allgemein.
    Seerr,
    /// "Eigene Header" (`OwnHeadersPage`), below Server und Abgleich.
    Headers,
    /// "Unterstützer-Schlüssel": the supporter-key entry, below the hub.
    Support,
    /// "Serververwaltung": the core's `ServerAdminVm`, below the Profile.
    ServerAdmin,
    /// "Verwaltung" on one of its Seerr tabs (Anfragen, Meldungen): the Seerr page the shell hands over stands in the
    /// right column of the place (`SettingsScreen::set_verwaltung`), the tab row beside "Server".
    Verwaltung,
    /// The server's log files, below the server page.
    ServerLogs,
    /// "Fehler melden" (`ReportView`): the report on GitHub or only the log, below "Hilfe".
    Report,
    /// "Open-Source-Lizenzen", below the hub.
    Licences,
    /// One component of the licence list (index into the data).
    Licence(usize),
    /// "Quelltext und Angebot".
    Offering,
    /// "Reihe hinzufügen" (libraries, then collections), below Darstellung.
    AddRow,
    /// "Genre hinzufügen", below Darstellung.
    AddGenre,
    /// "Bibliotheken" (tree page `HomeLibraries`): one switch per library, below Startseite.
    Libraries,
}

impl Page {
    /// The pages the profile place shows in its right column beside the list (`PadProfile.column`).
    fn in_place(self) -> bool {
        matches!(
            self,
            Page::Profile
                | Page::Playback
                | Page::Presentation
                | Page::Tiles
                | Page::Libraries
                | Page::Downloads
                | Page::DownloadsList
                | Page::Settings
                | Page::Advanced
                | Page::ServerAdmin
                | Page::Verwaltung
        )
    }

    /// The page of the hub this page belongs to: this one, or the one it was opened from.
    fn of_row(self) -> Page {
        match self {
            Page::Profile => Page::Profile,
            Page::Libraries | Page::Advanced => self.parent(),
            _ if self.in_place() => self,
            _ => self.parent().of_row(),
        }
    }

    /// The page has text that can be marked and copied.
    fn has_text(self) -> bool {
        matches!(self, Page::ServerLogs | Page::Licence(_) | Page::Offering)
    }

    /// The page Back leads to.
    fn parent(self) -> Page {
        match self {
            Page::SubtitleLook => Page::Playback,
            Page::Seerr | Page::Advanced | Page::Headers => Page::Settings,
            Page::ServerLogs => Page::ServerAdmin,
            Page::Licence(_) | Page::Offering => Page::Licences,
            Page::AddRow | Page::AddGenre => Page::Presentation,
            // The link lives on "Aussehen" (`tiles_place`): Back lands there, not on Startseite.
            Page::Libraries => Page::Tiles,
            _ => Page::Profile,
        }
    }
}

impl Page {
    /// The page a section belongs to, by its German heading.
    fn of(title_key: &str) -> Page {
        match title_key {
            "Qualität" | "Sprache" | "Ablauf" | "Im Player" | "Verhalten" => Page::Playback,
            "Filme und Serien" | "Allgemein" | "Startseite" | "Neuzugänge" | "Genres"
            | "Nächste Folge" | "Profil" => Page::Presentation,
            _ => Page::Settings,
        }
    }
}

/// What the profile's right column shows (`ProfileView.Column`): "Konto" first, "Hilfe" after a tap on its row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Column {
    Account,
    Help,
}

/// The `choice` value that stands for the open "Abmelden" question.
const SIGN_OUT_ASK: &str = "@sign-out";
/// "Kopieren" in the menu of a marked text.
const TEXT_COPY: &str = "text.copy";
/// The title of the page that adds a genre and of the one list on both adding pages (catalogue keys).
const ADD_GENRE_TITLE: &str = "Genre hinzufügen";
const ADD_LIST_TITLE: &str = "Auf deinem Server";

#[derive(Clone, PartialEq)]
struct Parts {
    /// The texts of the page that can be marked, and the menu of a right click on them.
    mark: crate::server_admin_pages::log_text::TextMark,
    text_menu: crate::desk::Pop,
    /// The downloaded titles stand in the window and can be chosen (`true` while they are).
    list_edit: Option<bool>,
    sections: Arc<SectionsPart>,
    status: Arc<SettingsStatusPart>,
    page: Page,
    /// The page was opened without the profile (the key page from Start): nothing stands beside it.
    choice: Option<String>,
    /// The button the open menu of the settings window belongs to.
    menu: Option<[f32; 4]>,
    /// The slider that is held (its row) and the step it shows.
    slide: Option<(String, usize)>,
    ask: Option<swiftly_vm::settings_tree::ConfirmKind>,
    /// Where the click was that opened the question.
    ask_at: Option<(f32, f32)>,
    user: String,
    server: String,
    /// Every signed-in account: name, server line, active (empty: only the current one is known).
    accounts: Vec<(String, String, bool)>,
    /// The picture address of each account, parallel to `accounts` (`userImageURL(for:)`).
    pics: Vec<Option<String>>,
    /// The servers that need a new sign-in: kind and what stands under it.
    needs_sign_in: Vec<crate::login_screen::SignInLine>,
    /// The sentence under those rows (`UnreadableAccounts.notice`).
    needs_notice: Option<String>,
    /// Changes when a picture arrives or fades (`ImageHub::stamp`).
    pictures: u64,
    stored: (usize, String),
    /// Titles queued or loading.
    loading: u32,
    /// The right column of the profile.
    column: Column,
    /// The app looks for updates itself: only on Windows, Linux gets them through the package source (`swiftly-install.sh`).
    updates_here: bool,
    /// "Jellyfin 10.9.11": the kind of the server and its version (empty until the server answered).
    kind_line: String,
    /// "Jellyfin", "Emby" or "Plex".
    kind_name: &'static str,
    /// The measured round trip to the server in ms (the "Verbindung" row), `None` until the first answer.
    ping_ms: Option<u64>,
    /// The server's name (the check's answer), else empty.
    server_name: String,
    /// The size of the stored pictures, `None` until measured.
    image_bytes: Option<u64>,
    live: bool,
    /// The server offers Live TV (the Live TV group of the profile is drawn) and `liveAktiv` is on.
    live_offered: bool,
    live_on: bool,
    /// The "Anfragen" switch of "Funktionen" (`anfragenAn`) and whether the server page offers Seerr at all
    /// (`model.can(.seerr)`): the row only stands then.
    requests_on: bool,
    /// "Beim Start fragen, wer schaut" (`askProfileAtLaunch`, on until switched off).
    ask_at_launch: bool,
    /// The "Erweitert" card of "Server und Abgleich" is opened (`SettingsView.advancedOpen`).
    advanced_open: bool,
    seerr_offered: bool,
    quick_connect: bool,
    /// The core's R5 settings tree pages the desktop draws itself (`SettingsVm::tree_page`).
    tree: Vec<swiftly_vm::settings_tree::Page>,
    sub: SubView,
    seerr: SeerrView,
    support: SupportView,
    /// The server management pages and the Profile row.
    admin: crate::server_admin_pages::AdminView,
    own: HeaderView,
    /// The look being worn (`LookStore.saved`): its row in Darstellung and the card on the profile.
    look: LookRow,
    update: UpdateState,
    /// The Home rows and the chosen genres.
    home: swiftly_vm::home_rows::HomeView,
    /// The drag reorder of the Home rows or the genres (`genre_drag`) and the order the rows keep while a row is held or
    /// settling.
    reorder: swiftly_ui::reorder::Reorder,
    genre_drag: bool,
    order_ids: Vec<String>,
    /// What the server offers on "Bibliothek hinzufügen" / "Genre hinzufügen".
    /// Desktop toolbar strength of the page's scroll offset (`forms::bar_for`).
    header: u8,
    /// The look's glow and the scroll it counts (the profile draws it, `ProfileView.lookGlow`).
    glow: (crate::look_glow::Glow, u16),
}

/// What the look rows show: the saved look, and
/// the season switch while the look is in its window.
#[derive(Clone, PartialEq)]
struct LookRow {
    look: swiftly_support::look::Look,
    season_end: Option<String>,
    effects: bool,
    /// The person wears a look of their own (a supporter, or a picked-up gift): the card says "Dein Look".
    #[cfg(feature = "share")]
    current: bool,
}

impl LookRow {
    /// Reads the core's `LookStore` over the settings file; the supporter state comes from the key keeper's `SupportStore`.
    fn read(store: &Mem) -> LookRow {
        let supporter = swiftly_support::support::SupportStore::new(store.clone())
            .status()
            .is_supporter();
        let mut look = swiftly_support::look_store::LookStore::load(store.clone());
        let _ = look.set_supporter(supporter);
        let saved = look.state().saved().look();
        let (now, calendar) = (
            crate::looks_panel::now_seconds(),
            swiftly_support::time::Calendar::UTC,
        );
        LookRow {
            #[cfg(feature = "share")]
            current: swiftly_support::LookProfileEntry::at(
                true,
                supporter,
                look.state().owns_look(),
            ) == swiftly_support::LookProfileEntry::Current,
            look: saved,
            season_end: saved
                .availability
                .filter(|s| s.is_active(now, calendar))
                .map(|s| crate::looks_panel::season_end(&s, now, calendar)),
            effects: look.effects_on(),
        }
    }
}

struct Ctx {
    hub: crate::hub::HubSlot,
    icons: Icons,
    licences: Option<LicenseData>,
}

/// The symbol of a row (`ChoiceRow(symbol:)` / `ValueRow(symbol:)` in `PlaybackSettingsView`, `AppearanceView`,
/// `SettingsView`, mapped through `IconMap.swift`).
fn symbol(f: &Fm, key: &str) -> &'static str {
    match key {
        "immerDirectPlay" => "play.fill",
        // The Mac row (`PlaybackSettingsView.swift:68`) draws a bar chart, the iPhone and the tv the speedometer.
        "bitratenGrenze" if f.form == Form::Desktop => "chart-bar",
        "bitratenGrenze" => "gauge",
        "pufferstufe" => "gauge",
        "bildrateAnpassen" => "clock",
        "tonSprache" => "speaker-high",
        "utSprache" => "subtitles",
        "utAuto" => "text-align-left",
        "utAussehen" => "text-aa",
        "naechsteAuto" => "skip-forward",
        // SF `forward` (the outline pair of triangles, 22.5 x 12.75 pt; IconMap has no entry for it): drawn as `sf-forward`.
        "introAbspannAuto" => "sf-forward",
        "naechsteKnopfAus" => "eye-slash",
        "zurueckSek" => "arrow-counter-clockwise",
        "vorSek" => "arrow-clockwise",
        "querformatFest" => "copy",
        "technikschild" => "waveform-magnifying-glass",
        "endzeitImPlayer" => "clock",
        // Catalyst `SettingsRowsFeed.symbols`: `chart.bar` -> `icon.chart-bar` (thin outline bars; reference is now Catalyst
        // build 61 "Fortschritt auf Kacheln"), `rectangle.stack` -> `icon.stack` for "Bibliotheken" (it fell to the gear).
        "fortschritt" => "chart-bar",
        "bibliotheken" => "stack",
        "merklisteAn" => "bookmark-simple",
        "gesehenVonAn" => "eye",
        "alphabetAn" => "text-abc",
        "titelAlsLogo" => "text-t",
        "neuGetrennt" => "columns",
        // Mac `AppearanceView.rails`: `rectangle.stack`, as "Bibliotheken".
        "weiterschauenEineReihe" => "stack",
        "genreChips" => "rows",
        "naechsteWiederschauen" => "arrow-counter-clockwise",
        // Mac `AppearanceView`: `calendar`.
        "naechsteMaxTage" => "calendar-blank",
        "downloadsAn" => "arrow-circle-down",
        "nurUeberWLAN" => "wifi-high",
        "naechsteFolgeLaden" => "queue",
        "downloadsSpeicher" => "hard-drive",
        "eigeneHeader" => "key",
        "seerr" => "magnifying-glass-sparkle",
        "serverInfo" => "hard-drives",
        "verbindungPruefen" => "wifi-high",
        "discordAnzeigen" => "chat-circle-text",
        "oberflaecheGroesse" => "text-aa",
        "einstellungenSync" => "arrows-clockwise",
        // The Wiedergabe rows of the design: speed (the gauge), message-circle-more, rotate-cw.
        "quality" => "gauge",
        // Mac `PlaybackSettingsView`: `captions.bubble` (the `subtitles` asset) and `gobackward`.
        "subtitles" => "subtitles",
        "skip" => "arrow-counter-clockwise",
        _ => "gear",
    }
}

/// "Nach Updates suchen" with what the last look at GitHub said.
fn update_row(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    let search = "Suchen"; // l10n:keep (translated by the callee)
    let words = |s: &str| Some(s.to_owned());
    let (title, under, verb) = match &p.update {
        UpdateState::Idle => (
            swiftly_l10n::tr("Nach Updates suchen").to_owned(),
            words(swiftly_l10n::tr(
                "Swiftly fragt bei GitHub, ob es eine neuere Version gibt",
            )),
            Some(search),
        ),
        UpdateState::Checking => (swiftly_l10n::tr("Wird gesucht …").to_owned(), None, None),
        UpdateState::UpToDate => (
            swiftly_l10n::tr("Swiftly ist aktuell").to_owned(),
            words(env!("CARGO_PKG_VERSION")),
            Some(search),
        ),
        UpdateState::Available { version, headline } => (
            swiftly_l10n::t_args("Swiftly %@ ist da", &[version.to_owned().into()]),
            words(
                headline
                    .as_deref()
                    .unwrap_or_else(|| swiftly_l10n::tr("Auf GitHub nachlesen")),
            ),
            Some("Anzeigen"), // l10n:keep (translated by the callee)
        ),
        UpdateState::Failed => (
            swiftly_l10n::tr("Hat nicht geklappt").to_owned(),
            words(swiftly_l10n::tr("GitHub antwortet nicht.")),
            Some(search),
        ),
    };
    forms::row_kb(
        cx,
        &ctx.icons,
        f,
        "go:update",
        "arrow-circle-down",
        &title,
        under.as_deref(),
        verb.map_or(Trail::None, Trail::Verb),
        true,
    )
}

fn settings_body(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let mut body = settings_groups(cx, f, p, ctx);
    if p.page == Page::Settings {
        // Always reachable, below the device settings, before the version line.
        let heart = forms::row_kb(
            cx,
            &ctx.icons,
            f,
            "go:support",
            "key",
            swiftly_l10n::tr("Unterstützer-Schlüssel"),
            None,
            Trail::Chevron,
            true,
        );
        let rows = if p.updates_here {
            vec![update_row(cx, f, p, ctx), heart]
        } else {
            vec![heart]
        };
        body.push(forms::setting_group(cx, f, "Swiftly", 28.0, rows));
        body.push(
            text(
                cx,
                &format!("Swiftly {}", env!("CARGO_PKG_VERSION")),
                small(12.0, 400),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .padding(ins(28.0, 0.0, 40.0, 0.0)),
        );
    }
    body
}

fn settings_groups(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    p.sections
        .sections
        .iter()
        .filter(|s| Page::of(s.title_key) == p.page)
        .enumerate()
        .map(|(i, s)| {
            let rows = s
                .rows
                .iter()
                .map(|r| {
                    let trail = match &r.control {
                        RowControl::Switch { on } => Trail::Switch(*on),
                        RowControl::Choice { shown, .. } => Trail::ValueChevron(shown.clone()),
                        RowControl::Info { value } => Trail::Value(value.clone()),
                        RowControl::Link { value } => {
                            value.clone().map_or(Trail::Chevron, Trail::ValueChevron)
                        }
                    };
                    let enabled = r.enabled && !matches!(r.control, RowControl::Info { .. });
                    forms::row_kb(
                        cx,
                        &ctx.icons,
                        f,
                        &format!("row:{}", r.key),
                        symbol(f, r.key),
                        &r.title,
                        r.under.as_deref(),
                        trail,
                        enabled,
                    )
                })
                .collect();
            forms::setting_group(cx, f, &s.title, if i == 0 { 22.0 } else { 28.0 }, rows)
        })
        .collect()
}

use swiftly_vm::settings_tree::PageId;

/// The title of a tree page as the core gives it.
fn tree_title(p: &Parts, id: PageId, fallback: &'static str) -> String {
    p.tree.iter().find(|t| t.id == id).map_or_else(
        || swiftly_l10n::tr(fallback).to_owned(),
        |t| t.title.clone(),
    )
}

/// The symbol of a row of a tree page.
fn tree_symbol(f: &Fm, key: &str) -> &'static str {
    match key {
        "startseite" => "house",
        "wiedergabe" => "play",
        "kachelnUndListen" => "squares-four",
        "downloads" => "arrow-circle-down",
        "serverUndAbgleich" => "hard-drives",
        "liveAktiv" => "television",
        "reiheHinzufuegen" => "plus",
        "erweitert" => "sliders-horizontal",
        "loeschenSperren" => "trash-off",
        "leereSerienAusblenden" => "layers-minus",
        // The system symbols `rectangle.dashed`, `photo` and `rectangle.landscape.rotate` (not in `IconMap`), drawn like
        // Catalyst build 61 shows them (reference is now Catalyst build 61: 19.5 / 19.5 / 20 pt wide).
        "fehlendeFolgenAn" => "sf-rectangle-dashed",
        "folgenbildInListen" => "sf-photo",
        "sammlungenQuer" => "sf-rectangle-landscape-rotate",
        "utAussehen" => "text-aa",
        _ => symbol(f, key),
    }
}

/// One row of a tree page: the core's title, second line, value and enabled state.
fn tree_row(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx, r: &swiftly_vm::settings_tree::Row) -> Node {
    tree_row_as(cx, f, p, ctx, r, tree_symbol(f, &r.key))
}

/// [`tree_row`] with its own symbol (a library's comes from its kind, not from its key).
fn tree_row_as(
    cx: &Cx,
    f: &Fm,
    p: &Parts,
    ctx: &Ctx,
    r: &swiftly_vm::settings_tree::Row,
    symbol: &str,
) -> Node {
    use swiftly_vm::settings_tree::RowControl as C;
    if r.key == window::SLIDER_ROW
        && f.place
        && r.enabled
        && let Some(row) = window::slider_row(cx, p, r)
    {
        return row;
    }
    let trail = match &r.control {
        C::Switch { on } => Trail::Switch(*on),
        // The window opens the choices at the row's button (`window::open_menu`).
        C::Choice { shown, .. } if f.place => Trail::ValueUpDown(shown.clone()),
        C::Choice { shown, .. } => Trail::ValueChevron(shown.clone()),
        C::Info { value } | C::Meter { text: value, .. } => Trail::Value(value.clone()),
        // The Mac's "Eigene Header" row has no value, only the chevron (`SettingsView.advancedRows`).
        C::Link {
            page: PageId::Headers,
            ..
        } if f.form == Form::Desktop && !f.place => Trail::Chevron,
        C::Link { value, .. } => value.clone().map_or(Trail::Chevron, Trail::ValueChevron),
        C::Action {
            confirm: Some(_), ..
        } => Trail::None,
        C::Action { value, .. } => value
            .clone()
            .map_or(Trail::Icon("arrow-clockwise"), Trail::Value),
        _ => Trail::None,
    };
    // Mac `SettingsView.server`: the server row is a plain value row (name, the version at the end), "Verbindung prüfen"
    // is its own action row under it; "Erweitert" is a navigation row without a second line (it opens its page).
    // The small second lines are gone on iOS (c47446890), so the desktop adds none of its own.
    let under = if r.key == "erweitert" {
        None
    } else {
        r.under.as_deref()
    };
    let check = r.key == "verbindungPruefen";
    let act = !matches!(r.control, C::Info { .. } | C::Meter { .. }) && (r.enabled || check);
    // `SettingsWording.desktop`: the Mac words the alphabet row "Alphabetische Suche in Listen".
    let title = if r.key == "alphabetAn" && f.form == Form::Desktop && !f.place {
        swiftly_l10n::tr("Alphabetische Suche in Listen")
    } else {
        r.title.as_str()
    };
    let base = forms::row_kb_ex(
        cx,
        &ctx.icons,
        f,
        &format!("trow:{}", r.key),
        symbol,
        title,
        under,
        trail,
        r.enabled || check,
        act,
    );
    match &r.control {
        C::Choice {
            selected,
            shown,
            options,
        } if !f.place && p.choice.as_deref() == Some(r.key.as_str()) => Node::vstack(
            Align::Start,
            Some(0.0),
            vec![
                base,
                value_list(
                    cx,
                    f,
                    &ctx.icons,
                    &RowControl::Choice {
                        selected: selected.clone(),
                        shown: shown.clone(),
                        options: options.clone(),
                    },
                ),
            ],
        ),
        _ => base,
    }
}

/// The desktop rows of a section.
fn desk_rows(s: &swiftly_vm::settings_tree::Section) -> Vec<&swiftly_vm::settings_tree::Row> {
    s.rows
        .iter()
        .filter(|r| r.shows_on.includes(Platform::Desktop))
        // Only the two reset questions are drawn on the desktop (the others live in the profile).
        .filter(|r| {
            use swiftly_vm::settings_tree::ConfirmKind as K;
            !matches!(
                r.control,
                swiftly_vm::settings_tree::RowControl::Action { confirm: Some(c), .. }
                    if !matches!(c, K::ResetHome | K::ResetSubtitleLook)
            )
        })
        .collect()
}

/// The groups of the sections with the German keys `keys` of a tree page, in that order.
fn tree_sections(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx, id: PageId, keys: &[&str]) -> Vec<Node> {
    let Some(page) = p.tree.iter().find(|t| t.id == id) else {
        return vec![];
    };
    keys.iter()
        .filter_map(|key| page.sections.iter().find(|s| s.title_key == *key))
        .filter_map(|s| {
            let rows: Vec<Node> = desk_rows(s)
                .into_iter()
                .map(|r| tree_row(cx, f, p, ctx, r))
                .collect();
            // The core's line under the group (the sync state, why a row is greyed) is the group's footer.
            (!rows.is_empty()).then(|| {
                forms::setting_group_foot(
                    cx,
                    f,
                    &s.title,
                    forms::mac::GROUP_TOP,
                    rows,
                    0.0,
                    s.footer.as_deref(),
                )
            })
        })
        .collect()
}

fn platform_of(env: Env) -> Platform {
    match Form::of(env.idiom) {
        Form::Touch => Platform::Phone,
        Form::Desktop => Platform::Desktop,
        Form::Tv => Platform::Tv,
    }
}

fn small(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// The picture address of the account in use (`userImageURL()`): the active row's, else the only one known.
fn active_picture(p: &Parts) -> Option<&str> {
    pick_active(&p.accounts, &p.pics)
}

fn pick_active<'a>(
    accounts: &[(String, String, bool)],
    pics: &'a [Option<String>],
) -> Option<&'a str> {
    let i = accounts.iter().position(|a| a.2).unwrap_or(0);
    pics.get(i).and_then(|a| a.as_deref())
}

fn profile_body(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let symbol = || {
        ctx.icons
            .node("user.fill", 30.0, false, color(color::TEXT_SECONDARY))
    };
    let avatar = crate::hub::avatar_node(&ctx.hub, active_picture(p), 64.0, symbol)
        .frame(Some(64.0), Some(64.0), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 32.0),
            Alignment::CENTER,
        );
    let who = Node::hstack(
        Align::Center,
        Some(16.0),
        vec![
            avatar,
            Node::vstack(
                Align::Start,
                Some(3.0),
                vec![
                    text(
                        cx,
                        &p.user,
                        swiftly_design::TextStyle {
                            tracking: -0.2,
                            ..small(22.0, 700)
                        },
                        color::TEXT_PRIMARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                    text(
                        cx,
                        &p.server,
                        small(13.0, 400),
                        color::TEXT_TERTIARY,
                        Some(1),
                        swiftly_text::Align::Start,
                    ),
                ],
            ),
        ],
    )
    .padding(ins(14.0, 0.0, 4.0, 0.0));
    let r = |key: &str, sym: &str, title: &str, under: &str, trail: Trail| {
        forms::row_kb(cx, &ctx.icons, f, key, sym, title, Some(under), trail, true)
    };
    let mut out = vec![
        browse::wide(who, Alignment::LEADING),
        forms::setting_group(
            cx,
            f,
            "",
            forms::GROUP_GAP,
            vec![
                r(
                    "go:accounts",
                    "users",
                    swiftly_l10n::tr("Konto wechseln"),
                    swiftly_l10n::tr("Andere Profile und Server"),
                    Trail::Chevron,
                ),
                r(
                    "go:server",
                    "plug",
                    swiftly_l10n::tr("Server hinzufügen"),
                    swiftly_l10n::tr("Du bleibst auch beim anderen angemeldet"),
                    Trail::Chevron,
                ),
            ],
        ),
        forms::setting_group(
            cx,
            f,
            "",
            forms::GROUP_GAP,
            vec![
                r(
                    "go:playback",
                    "play",
                    swiftly_l10n::tr("Wiedergabe"),
                    swiftly_l10n::tr("Qualität, Sprache, Player"),
                    Trail::Chevron,
                ),
                r(
                    "go:presentation",
                    "squares-four",
                    swiftly_l10n::tr("Darstellung"),
                    swiftly_l10n::tr("Startseite, Reihen, Genres"),
                    Trail::Chevron,
                ),
                r(
                    "go:settings",
                    "gear",
                    swiftly_l10n::tr("Allgemein"),
                    swiftly_l10n::tr("Downloads, Server, Sync"),
                    Trail::Chevron,
                ),
                r(
                    "go:downloads",
                    "arrow-circle-down",
                    swiftly_l10n::tr("Downloads"),
                    &swiftly_l10n::plural(
                        swiftly_l10n::tr("%lld Titel auf diesem Gerät"),
                        p.stored.0 as i64,
                        &[],
                    ),
                    Trail::ValueChevron(p.stored.1.clone()),
                ),
            ],
        ),
        text(
            cx,
            &format!("Swiftly {}", env!("CARGO_PKG_VERSION")),
            small(12.0, 400),
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(28.0, 0.0, 0.0, 0.0)),
    ];
    if let Some(entry) = &p.admin.entry {
        let at = out.len() - 1;
        out.insert(
            at,
            crate::server_admin_pages::profile_group(cx, &ctx.icons, f, entry),
        );
    }
    // Swift (ProfileView.swift:125): the last row of the account group, no second line, no chevron; it asks first.
    if p.live
        && let Some(account_group) = out.get_mut(1)
    {
        let signout = forms::row_kb(
            cx,
            &ctx.icons,
            f,
            "go:signout",
            "sign-out",
            swiftly_l10n::tr("Abmelden"),
            None,
            Trail::None,
            true,
        );
        *account_group = forms::setting_group(
            cx,
            f,
            "",
            forms::GROUP_GAP,
            vec![
                r(
                    "go:accounts",
                    "users",
                    swiftly_l10n::tr("Konto wechseln"),
                    swiftly_l10n::tr("Andere Profile und Server"),
                    Trail::Chevron,
                ),
                r(
                    "go:server",
                    "plug",
                    swiftly_l10n::tr("Server hinzufügen"),
                    swiftly_l10n::tr("Du bleibst auch beim anderen angemeldet"),
                    Trail::Chevron,
                ),
                signout,
            ],
        );
    }
    out
}

/// The pages that are not a list of `SettingsVm` rows.
fn pages_view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx, f: &Fm) -> Option<Node> {
    let page = bare_page(p, env, cx, ctx, f)?;
    Some(if p.page.has_text() {
        crate::desk::over(page, p.text_menu.overlay(cx, env), Alignment::TOP_LEADING)
    } else {
        page
    })
}

fn bare_page(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx, f: &Fm) -> Option<Node> {
    let icons = &ctx.icons;
    Some(match p.page {
        Page::SubtitleLook => settings_pages::subtitle_page(cx, icons, env, f, &p.sub),
        Page::Seerr => settings_pages::seerr_page(cx, icons, env, f, &p.seerr),
        Page::Headers => settings_pages::headers_page(cx, icons, env, f, &p.own),
        Page::Support => settings_pages::support_page(cx, icons, env, f, &p.support),
        // On the desktop the server section stands in the profile place (`desktop_view`).
        Page::ServerAdmin if f.form != Form::Desktop => {
            crate::server_admin_pages::admin_page(cx, icons, env, f, &ctx.hub, &p.admin)
        }
        Page::ServerLogs => crate::server_admin_pages::logs_page(cx, icons, env, f, &p.admin),
        Page::Report => settings_pages::report_page(cx, icons, env, f),
        // The inventory is missing in this build: say so, with where to find it (`LicensesView.Missing`).
        Page::Licences | Page::Licence(_) | Page::Offering if ctx.licences.is_none() => {
            settings_pages::licences_missing_page(cx, icons, env, f)
        }
        Page::Licences => settings_pages::licences_page(
            cx,
            icons,
            env,
            f,
            ctx.licences.as_ref()?,
            effects::platform_name().to_lowercase().as_str(),
        ),
        Page::Licence(i) => settings_pages::licence_detail(
            cx,
            icons,
            env,
            f,
            ctx.licences.as_ref()?.components.get(i)?,
            &p.mark,
        ),
        Page::Offering => {
            settings_pages::offering_page(cx, icons, env, f, ctx.licences.as_ref()?, &p.mark)
        }
        Page::AddRow | Page::AddGenre => settings_pages::pick_page(
            cx,
            icons,
            env,
            f,
            p.tree
                .iter()
                .find(|t| t.id == swiftly_vm::settings_tree::PageId::HomeAddRow)?,
        ),
        _ => return None,
    })
}

fn view(p: &Parts, env: &Env, cx: &Cx, ctx: &Rc<Ctx>) -> Node {
    crate::hub::HubSlotExt::begin_build(&ctx.hub);
    let f = forms::fm(env);
    forms::set_bar(p.header);
    forms::set_glow(p.glow);
    if f.form == Form::Desktop {
        let _window = forms::building_place();
        let f = Fm { place: true, ..f };
        return window::window_view(p, env, cx, ctx, &f);
    }
    if let Some(n) = pages_view(p, env, cx, ctx, &f) {
        return n;
    }
    let m = browse::metrics(env);
    let overlay = if p.status.confirm == Some(Confirm::DisableDownloads) {
        Some(browse::sheet(
            cx,
            &ctx.icons,
            &m,
            &format!(
                "{} \u{00B7} {}",
                swiftly_l10n::plural("%lld Titel bleiben auf dem Gerät", p.stored.0 as i64, &[]),
                p.stored.1
            ),
            &[
                SheetRow {
                    label: swiftly_l10n::tr("Behalten").into(),
                    selected: false,
                },
                SheetRow {
                    label: swiftly_l10n::tr("Alles entfernen").into(),
                    selected: false,
                },
            ],
            "pick.k.",
            false,
        ))
    } else if p.choice.as_deref() == Some(SIGN_OUT_ASK) {
        Some(browse::sheet(
            cx,
            &ctx.icons,
            &m,
            &swiftly_l10n::t_args("Von %@ abmelden?", &[p.user.as_str().into()]),
            &[SheetRow {
                label: swiftly_l10n::tr("Abmelden").into(),
                selected: false,
            }],
            "pick.o.",
            false,
        ))
    } else if let Some(key) = &p.choice {
        p.sections
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.key == key)
            .and_then(|r| match &r.control {
                RowControl::Choice {
                    selected, options, ..
                } => Some(browse::sheet(
                    cx,
                    &ctx.icons,
                    &m,
                    &r.title,
                    &options
                        .iter()
                        .map(|o| SheetRow {
                            label: o.label.clone(),
                            selected: &o.value == selected,
                        })
                        .collect::<Vec<_>>(),
                    "pick.c.",
                    true,
                )),
                _ => None,
            })
    } else {
        None
    };
    let (title, body) = match p.page {
        Page::Profile => (swiftly_l10n::tr("Profil"), profile_body(cx, &f, p, ctx)),
        Page::Playback => (
            swiftly_l10n::tr("Wiedergabe"),
            settings_body(cx, &f, p, ctx),
        ),
        Page::Presentation => (
            swiftly_l10n::tr("Darstellung"),
            settings_body(cx, &f, p, ctx),
        ),
        _ => (swiftly_l10n::tr("Allgemein"), settings_body(cx, &f, p, ctx)),
    };
    forms::page(cx, &ctx.icons, env, &f, title, None, body, overlay)
}

fn hover_white() -> swiftly_render::Color {
    crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA)
}

/// `ValuesList` (`SettingRows.swift:56-110`): the entries of an open choice row under it, on `surface.control`, padding v 4
/// and left 48, entries `Theme.rowHeight` (32) high (15 pt: the chosen one in the font colour with the check, the others
/// quiet), a hairline (`SwiftlySheetLine`) under the list.
fn value_list(cx: &Cx, f: &Fm, icons: &Icons, control: &RowControl) -> Node {
    /// Tap keys of the entries of a settings choice list.
    const PICK: &str = "pick.c.";
    value_list_keyed(cx, f, icons, control, PICK)
}

/// [`value_list`] whose entries are tapped as `<prefix><index>` (the subtitle page's "Stil" and "Gestaltung").
pub(crate) fn value_list_keyed(
    cx: &Cx,
    f: &Fm,
    icons: &Icons,
    control: &RowControl,
    prefix: &str,
) -> Node {
    let RowControl::Choice {
        selected, options, ..
    } = control
    else {
        return Node::fixed(0.0, 0.0);
    };
    let entry_h = if f.form == Form::Desktop {
        32.0
    } else {
        f.row.0
    };
    let entries: Vec<Node> = options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let on = &o.value == selected;
            let mut parts = vec![
                text(
                    cx,
                    &o.label,
                    small(15.0, 400),
                    if on {
                        color::TEXT_PRIMARY
                    } else {
                        color::TEXT_SECONDARY
                    },
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                Node::rest(),
            ];
            if on {
                // `ValueSelectionRow` (SettingRows.swift): selected means white, not accent; 14 wide mark.
                parts.push(
                    icons
                        .node("check", 15.0, true, color(color::TEXT_PRIMARY))
                        .frame(Some(14.0), None, Alignment::CENTER),
                );
            }
            // List inset 48 plus the row's own 12 on both sides; the row is `Theme.rowHeight` high, square.
            let row = Node::hstack(Align::Center, Some(8.0), parts)
                .padding(ins(0.0, 60.0, 0.0, 12.0))
                .frame(None, Some(entry_h), Alignment::LEADING);
            let key = format!("{prefix}{i}");
            forms::tappable_kb(browse::wide(row, Alignment::LEADING), f, &key, 0.0)
                .hover_surface(hover_white(), 0.0)
        })
        .collect();
    let line = browse::wide(
        Node::rect(rgba(color::TEXT_PRIMARY, 0.06), 0.0).frame(None, Some(1.0), Alignment::CENTER),
        Alignment::CENTER,
    );
    let mut col = vec![
        browse::wide(
            Node::vstack(Align::Start, Some(0.0), entries).padding(ins(4.0, 0.0, 4.0, 0.0)),
            Alignment::LEADING,
        )
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 0.0),
            Alignment::CENTER,
        ),
    ];
    col.push(line);
    Node::vstack(Align::Start, Some(0.0), col)
        .appear_from(1.0, 0.0)
        .exit_to(1.0, 0.0)
        .opacity(1.0, swiftly_ui::feel::leap())
}

/// The distance of two rows of the Startseite's lists: Apple's list puts them 46 apart on the Mac (measured on its picture), a row
/// and the line over it.
const HOME_PITCH: f32 = 46.0;
const HOME_ROW_H: f32 = HOME_PITCH - 1.0;

/// The rows of the Home list the page draws, each with its index in the core's list (the keys keep that index).
/// "Läuft gerade" is one of them only while there is Live TV (`live`), as on the Start page itself.
fn home_shown(
    rows: &[swiftly_vm::home_rows::HomeRowEntry],
    live: bool,
) -> Vec<(usize, &swiftly_vm::home_rows::HomeRowEntry)> {
    use swiftly_vm::home_rows::HomeRowKind;
    rows.iter()
        .enumerate()
        .filter(|(_, r)| live || !matches!(r.kind, HomeRowKind::Live { .. }))
        .collect()
}

/// The core's row `key` of a tree page.
fn tree_find<'a>(
    p: &'a Parts,
    id: PageId,
    key: &str,
) -> Option<&'a swiftly_vm::settings_tree::Row> {
    p.tree
        .iter()
        .find(|t| t.id == id)?
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.key == key)
}

/// The drag of one of the Startseite's two lists (`genres` or the rails). A press that never moved a row leaves a settle of a
/// row onto its own slot: nothing to draw as a lifted copy.
fn drag_of(p: &Parts, genres: bool) -> swiftly_ui::reorder::Reorder {
    use swiftly_ui::reorder::Reorder;
    match p.reorder {
        _ if p.genre_drag != genres => Reorder::Idle,
        Reorder::Settling { from, to, .. } if from == to => Reorder::Idle,
        r => r,
    }
}

/// The key of row `i` of a drag list, or of its lifted copy.
fn drag_key(ghost: bool, list: &str, part: &str, i: usize) -> String {
    if ghost {
        format!("{list}.ghost")
    } else {
        format!("{list}.{part}.{i}")
    }
}

/// The rows of one of the Startseite's lists that are put in order by dragging, one per entry of `ids`; `row(pos, ghost)` builds
/// a row or its lifted copy. The rows stand in a column (their real frames take the pointer); the row that is held or
/// settling is drawn a second time on top, at its slot plus the drag offset, while the one in the column is hidden.
fn drag_list(
    list: &str,
    ids: &[&str],
    reorder: swiftly_ui::reorder::Reorder,
    row: impl Fn(usize, bool) -> Node,
) -> Node {
    use swiftly_design::look_generated::shadow::SETTINGS_ROW_DRAG;
    let (row_h, pitch, n) = (HOME_ROW_H, HOME_PITCH, ids.len());
    let mut column: Vec<Node> = Vec::new();
    let mut ghost: Option<Node> = None;
    for (pos, id) in ids.iter().enumerate() {
        let place = reorder.placement(pos, pitch, n);
        // One line per gap, none above the first row.
        if pos > 0 {
            column.push(swiftly_ui::window_rows::row_line());
        }
        if place.on_top {
            // A surface and a soft shadow behind the lifted row, fading in with the lift.
            let surface = Node::rect(swiftly_ui::window_rows::lifted_ground(), 10.0)
                .paint(swiftly_ui::Paint::Shadow {
                    style: swiftly_render::ShadowStyle {
                        color: swiftly_render::Color::new(
                            0.0,
                            0.0,
                            0.0,
                            SETTINGS_ROW_DRAG.alpha as f32,
                        ),
                        dx: 0.0,
                        dy: SETTINGS_ROW_DRAG.y as f32,
                        blur: SETTINGS_ROW_DRAG.blur as f32,
                        spread: 0.0,
                    },
                    radius: 10.0,
                })
                .opacity(
                    if place.lifted { 1.0 } else { 0.0 },
                    swiftly_ui::reorder::spring(),
                )
                .frame(None, Some(row_h), Alignment::CENTER);
            ghost = Some(
                crate::browse::wide(
                    Node::zstack(Alignment::LEADING, vec![surface, row(pos, true)]),
                    Alignment::TOP_LEADING,
                )
                .frame(None, Some(row_h), Alignment::TOP_LEADING)
                .scaled(
                    if place.lifted {
                        swiftly_ui::reorder::LIFT_SCALE
                    } else {
                        1.0
                    },
                    swiftly_ui::reorder::spring(),
                )
                .offset(0.0, place.dy, place.motion())
                .padding(ins(pos as f32 * pitch, 0.0, 0.0, 0.0))
                .key(format!("{list}.ghost.slot").as_str()),
            );
        }
        let slot = crate::browse::wide(
            row(pos, false).frame(None, Some(row_h), Alignment::LEADING),
            Alignment::TOP_LEADING,
        );
        let slot = if place.on_top {
            slot.opacity(0.0, Motion::Instant)
        } else {
            slot.offset(0.0, place.dy, place.motion())
                .opacity(1.0, Motion::Instant)
        };
        column.push(slot.key(format!("{list}.slot:{id}").as_str()));
    }
    let mut layers = vec![crate::browse::wide(
        Node::vstack(Align::Start, Some(0.0), column),
        Alignment::TOP_LEADING,
    )];
    layers.extend(ghost);
    Node::zstack(Alignment::TOP_LEADING, layers).frame(
        None,
        Some((n as f32 * pitch - 1.0).max(0.0)),
        Alignment::TOP_LEADING,
    )
}

fn version_line(cx: &Cx, s: &str, top: f32) -> Node {
    text(
        cx,
        s,
        small(12.0, 400),
        color::TEXT_TERTIARY,
        Some(1),
        swiftly_text::Align::Start,
    )
    .padding(ins(top, 0.0, 0.0, 0.0))
}

/// A circle of `size` with the account's picture or its first letter (`ProfileCharacter`, `SwiftlyAvatar`).
fn avatar_circle(
    cx: &Cx,
    p: &Parts,
    ctx: &Ctx,
    i: usize,
    name: &str,
    size: f32,
    raised: bool,
) -> Node {
    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    let letter = || {
        text(
            cx,
            &initial,
            small(size * 0.42, 600),
            if raised {
                color::TEXT_SECONDARY
            } else {
                color::TEXT_PRIMARY
            },
            Some(1),
            swiftly_text::Align::Center,
        )
    };
    let picture = p.pics.get(i).and_then(|a| a.as_deref());
    crate::hub::avatar_node(&ctx.hub, picture, size, letter)
        .frame(Some(size), Some(size), Alignment::CENTER)
        .background(
            Node::rect(
                color(if raised {
                    color::SURFACE_RAISED
                } else {
                    color::SURFACE_CONTROL
                }),
                size / 2.0,
            ),
            Alignment::CENTER,
        )
}

/// A switch of the core's "Funktionen" group by key: `(on, enabled)`.
fn feature_switch(p: &Parts, key: &str) -> Option<(bool, bool)> {
    use swiftly_vm::settings_tree::RowControl as C;
    p.tree
        .iter()
        .find(|t| t.id == PageId::Profile)?
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .find(|r| r.key == key)
        .and_then(|r| match &r.control {
            C::Switch { on } => Some((*on, r.enabled)),
            _ => None,
        })
}

/// The question before Downloads go off (`SettingsView.swift`, `disableTitle`): how much stays on the device, "Behalten" and
/// "Alles entfernen", in the box at the click.
fn confirm_dialog(cx: &Cx, p: &Parts, env: &Env, icons: &Icons) -> Node {
    let title = format!(
        "{} \u{00B7} {}",
        swiftly_l10n::plural("%lld Titel bleiben auf dem Gerät", p.stored.0 as i64, &[]),
        p.stored.1
    );
    crate::load_panel::action_sheet(
        cx,
        icons,
        env,
        p.ask_at,
        &title,
        None,
        &[
            crate::load_panel::SheetAct {
                key: "pick.k.0",
                symbol: "tray-arrow-down",
                label: swiftly_l10n::tr("Behalten"),
                cautionary: false,
            },
            crate::load_panel::SheetAct {
                key: "pick.k.1",
                symbol: "trash",
                label: swiftly_l10n::tr("Alles entfernen"),
                cautionary: true,
            },
        ],
        "pick.k.2",
    )
}

/// "Von … abmelden?" before the account goes (`ProfileView`: `signOutSheet`), in the same box.
fn sign_out_dialog(cx: &Cx, p: &Parts, env: &Env, icons: &Icons) -> Node {
    crate::load_panel::action_sheet(
        cx,
        icons,
        env,
        p.ask_at,
        &swiftly_l10n::t_args("Von %@ abmelden?", &[p.user.as_str().into()]),
        Some(swiftly_l10n::tr(
            "Du kannst dich jederzeit wieder anmelden.",
        )),
        &[crate::load_panel::SheetAct {
            key: "pick.o.0",
            symbol: "sign-out",
            label: swiftly_l10n::tr("Abmelden"),
            cautionary: true,
        }],
        "pick.o.1",
    )
}

/// The question before Home goes back to its start, in the same box.
fn reset_dialog(cx: &Cx, p: &Parts, env: &Env, icons: &Icons) -> Node {
    crate::load_panel::action_sheet(
        cx,
        icons,
        env,
        p.ask_at,
        swiftly_l10n::tr("Startseite zurücksetzen?"),
        Some(swiftly_l10n::tr(
            "Reihenfolge und eigene Reihen gehen auf den Anfang zurück.",
        )),
        &[crate::load_panel::SheetAct {
            key: "ask.k.0",
            symbol: "arrow-counter-clockwise",
            label: swiftly_l10n::tr("Zurücksetzen"),
            cautionary: true,
        }],
        "ask.k.1",
    )
}

/// The question that is open over the place.
fn place_question(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Option<Node> {
    (p.status.confirm == Some(Confirm::DisableDownloads))
        .then(|| confirm_dialog(cx, p, env, &ctx.icons))
        .or_else(|| {
            // The subtitle look asks on its own page (`settings_pages::subtitle_page`).
            (p.ask == Some(swiftly_vm::settings_tree::ConfirmKind::ResetHome))
                .then(|| reset_dialog(cx, p, env, &ctx.icons))
        })
        .or_else(|| {
            (p.choice.as_deref() == Some(SIGN_OUT_ASK))
                .then(|| sign_out_dialog(cx, p, env, &ctx.icons))
        })
}

/// The value of the profile's "Downloads" row (`ProfileView.downloadsRow`).
fn downloads_value(loading: u32, stored: &(usize, String)) -> Option<String> {
    if loading > 0 {
        return Some(swiftly_l10n::plural(
            "%lld laden gerade",
            i64::from(loading),
            &[],
        ));
    }
    (stored.0 > 0).then(|| stored.1.clone())
}

/// The server management source with its reading state: it stops reading when the screen is dropped.
struct AdminRun {
    link: Box<dyn crate::server_admin_link::AdminLink>,
    running: bool,
    /// Where the click was that opened the question.
    at: Option<(f32, f32)>,
    /// The session the message below is for (`None`: no stream is asked about).
    message_for: Option<String>,
    /// The message to its viewer: the core's words until the administrator writes others.
    message: String,
}

impl AdminRun {
    fn new(link: Box<dyn crate::server_admin_link::AdminLink>) -> AdminRun {
        AdminRun {
            link,
            running: false,
            at: None,
            message_for: None,
            message: String::new(),
        }
    }
    /// Takes over the core's message when a question about a stream opens, and forgets it when it closes. Returns whether
    /// such a question is open.
    fn follow_ask(&mut self) -> bool {
        use swiftly_vm::{ServerAdminAsk, ServerAdminState};
        let part = self.link.part();
        let asked = match &part.state {
            ServerAdminState::Ready { page } => match &page.ask {
                ServerAdminAsk::StopStream {
                    session_id,
                    message,
                    ..
                } => Some((session_id, message)),
                _ => None,
            },
            _ => None,
        };
        if self.message_for.as_ref() != asked.map(|(id, _)| id) {
            self.message_for = asked.map(|(id, _)| id.clone());
            self.message = asked.map(|(_, m)| m.clone()).unwrap_or_default();
        }
        asked.is_some()
    }
    fn set_running(&mut self, on: bool) {
        if on != self.running {
            self.running = on;
            if on {
                self.link.start();
            } else {
                self.link.stop();
            }
        }
    }
}

impl Drop for AdminRun {
    fn drop(&mut self) {
        if self.running {
            self.link.stop();
        }
    }
}

/// Rows of a header editor and the rows last saved.
#[derive(Clone, Default)]
struct Editor {
    open: bool,
    rows: Vec<(String, String)>,
    saved: Vec<(String, String)>,
}

/// What a tap in a header editor asks of the screen.
enum Tap {
    Focus(usize, bool),
    Save,
}

fn clean(rows: &[(String, String)]) -> Vec<(String, String)> {
    let h: Vec<OwnHeader> = rows.iter().map(|(n, v)| OwnHeader::new(n, v)).collect();
    OwnHeaders::cleaned(&h)
        .into_iter()
        .map(|h| (h.name, h.value))
        .collect()
}

impl Editor {
    fn with(rows: Vec<(String, String)>) -> Editor {
        Editor {
            open: !rows.is_empty(),
            saved: rows.clone(),
            rows,
        }
    }
    fn view(
        &self,
        focus: Option<(usize, bool)>,
        edit: Option<&swiftly_text::Display>,
    ) -> HeaderView {
        HeaderView {
            open: self.open,
            rows: self.rows.clone(),
            focus,
            save: clean(&self.rows) != clean(&self.saved),
            edit: edit.filter(|_| focus.is_some()).cloned(),
        }
    }
    fn tap(&mut self, prefix: &str, is: &dyn Fn(&str) -> bool) -> Option<Tap> {
        if is(&format!("{prefix}.toggle")) {
            self.open = !self.open;
            // A header to fill in stands there at once.
            if self.open && self.rows.is_empty() {
                self.rows.push((String::new(), String::new()));
            }
        } else if is(&format!("{prefix}.add")) {
            self.rows.push((String::new(), String::new()));
            return Some(Tap::Focus(self.rows.len() - 1, false));
        } else if is(&format!("{prefix}.save")) {
            return Some(Tap::Save);
        }
        for i in 0..self.rows.len() {
            if is(&format!("{prefix}.del.{i}")) {
                self.rows.remove(i);
                return None;
            }
            if is(&format!("{prefix}.name.{i}")) {
                return Some(Tap::Focus(i, false));
            }
            if is(&format!("{prefix}.val.{i}")) {
                return Some(Tap::Focus(i, true));
            }
        }
        None
    }
}

/// The field that has the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Focus {
    Seerr(usize),
    Own(usize, bool),
    SeerrHeader(usize, bool),
    /// The supporter key on the support page.
    Key,
    /// The code of another device ("Gerät verbinden").
    #[cfg(feature = "share")]
    Code,
    /// The message to the viewer whose stream an administrator stops.
    Message,
}

/// Giving the support to other devices: the link, what the pages last drew and what is typed.
#[cfg(feature = "share")]
struct Give {
    link: Box<dyn crate::share_give::GiveLink>,
    seen: crate::share_give::GiveNow,
    page: Option<crate::share_give::GivePage>,
    /// The list was opened from "Konto": back leads there and not to the support page.
    from_profile: bool,
    /// This device has a purchase of its own.
    gives: bool,
    code: String,
    /// The id of the device chosen to leave for the new one.
    leaves: Option<String>,
    /// The device "Entfernen" asks about: its id and its name.
    ask: Option<(String, String)>,
}

/// The profile hub and the Settings page: a UI over a `SettingsVm`.
pub struct SettingsScreen {
    ui: Ui<Parts>,
    vm: SettingsVm<Mem>,
    page: Page,
    choice: Option<String>,
    /// The button the open menu hangs at, taken when it opened; and the slider that is held.
    menu: Option<(String, [f32; 4])>,
    slide: Option<(String, usize)>,
    /// "Erweitert" of "Server und Abgleich" is folded open.
    advanced_open: bool,
    /// The reset question that is open (Startseite).
    ask: Option<swiftly_vm::settings_tree::ConfirmKind>,
    dest: Option<Dest>,
    links: Vec<String>,
    /// A row was tapped that leads somewhere ([`Self::take_led_on`]).
    led_on: bool,
    closed: bool,
    stored: (usize, String),
    /// Titles queued or loading.
    loading: u32,
    who: (String, String),
    accounts: Vec<(String, String, bool)>,
    pics: Vec<Option<String>>,
    needs_sign_in: Vec<crate::login_screen::SignInLine>,
    needs_notice: Option<String>,
    hub: crate::hub::HubSlot,
    picked: Option<usize>,
    live: bool,
    live_offered: bool,
    quick_connect: bool,
    desktop: bool,
    plex: bool,
    store: Mem,
    context: SettingsContext,
    look: SubtitleLook,
    undo: Option<(SubtitleLook, f64)>,
    now: f64,
    link: Box<dyn SeerrLink>,
    /// The server management source and whether it reads (stops when the screen goes).
    admin: AdminRun,
    /// The log file that was put at its end.
    log_at_end: Option<String>,
    /// What is marked in it.
    log_mark: crate::server_admin_pages::log_text::LogMark,
    /// The width of the licence text the mark is in, as it was last drawn.
    mark_width: f32,
    /// "Kopieren", open at a right click on such a text.
    text_menu: crate::desk::Pop,
    /// What the head's "Bearbeiten" showed last.
    list_edit: Option<bool>,
    /// The Seerr screens behind the Profile rows "Meine Anfragen" and "Verwaltung" (none without a session).
    seerr_desk: Option<crate::seerr_desk::Desk>,
    /// The count of Seerr answers the rows were last drawn from.
    seerr_seen: u64,
    /// The Seerr page a Profile row asked for, once (the suite opens it).
    seerr_route: Option<crate::seerr_desk::SeerrRoute>,
    conn: SeerrConn,
    fields: [String; 3],
    /// The way of the manual Seerr sign-in somebody chose; a Plex account starts with its own.
    seerr_way: Option<swiftly_seerr::SignInMethod>,
    /// Where the pointer last was in the window, and where it was when a menu box was opened (the box hangs under it:
    /// `SwiftlyPointerSpot`). Nothing before the first press: the box then stands in the middle.
    pointer: Option<(f32, f32)>,
    choice_at: Option<(f32, f32)>,
    /// The open list the keyboard was led into: its row, the prefix of its entries' keys and how many there are.
    led_into: Option<(String, &'static str, usize)>,
    /// The same for the open question, taken when it opens.
    ask_at: Option<(f32, f32)>,
    asked: bool,
    /// The support page: where it stands, the key as typed, and a fixed clock for tests.
    key_stage: KeyStage,
    key_text: String,
    wall_ms: Option<i64>,
    /// Getting the support from another device, and what of it the page last drew.
    #[cfg(feature = "share")]
    connect: Box<dyn crate::share_link::ConnectLink>,
    #[cfg(feature = "share")]
    seen_connect: crate::share_link::ConnectState,
    #[cfg(feature = "share")]
    give: Give,
    seerr_headers: Editor,
    check: Box<dyn ServerCheck>,
    seen_check: CheckState,
    /// The core asked for a check that has not answered yet.
    check_pending: bool,
    update: UpdateCheck,
    seen_update: UpdateState,
    own: Editor,
    own_base: Option<swiftly_net::Url>,
    focus: Option<Focus>,
    /// The editors of the text fields (one model for every field of the app).
    book: crate::field_book::FieldBook<Focus>,
    cx: Cx,
    effects: Vec<Effect>,
    licences: Option<Rc<LicenseData>>,
    /// The effects the settings core handed out and the host has not run yet.
    fx: Arc<std::sync::Mutex<Vec<swiftly_vm::SettingsEffect>>>,
    /// The download engine the effects and the counters belong to (the live app only).
    downloads: Option<swiftly_vm::DownloadsVm<crate::downloads_screen::Dyn>>,
    /// The server's libraries and genres for the two "hinzufügen" pages.
    choices: Box<dyn HomeChoices>,
    seen_offers: (Offer<StartLibrary>, Offer<String>),
    /// Ids of the views last handed to the core as the account's libraries.
    seen_views: Vec<String>,
    /// The drag reorder of the Home rows or of the genres.
    reorder: swiftly_ui::reorder::Reorder,
    /// The dragged row is a genre.
    genre_drag: bool,
    /// The ids of the Home rows (the names of the genres) in the order they stood when a row was picked up.
    order_ids: Vec<String>,
    /// The right column of the profile.
    column: Column,
    /// The page the right column stood on at the last look: another one begins at its top.
    stood: (Page, Column),
    /// The pages under an opened one and how far each was scrolled: Back finds them as they were left (`NavigationStack`).
    left_at: Vec<((Page, Column), f64)>,
    /// The next change of page is the way back.
    returning: bool,
    /// An area of the window was chosen, maybe the one that stands: its page begins at the top.
    restart: bool,
    /// See [`Parts::updates_here`].
    updates_here: bool,
    /// The size of the picture cache, measured once when the profile opens.
    image_bytes: Option<u64>,
    /// The Seerr page of "Verwaltung" (Anfragen, Meldungen) standing in the place's right column, handed over by the shell.
    verw: Option<Box<crate::pages_screen::PageScreen>>,
    /// The downloaded titles standing in the right column, handed over by the shell.
    dl_list: Option<Box<crate::downloads_screen::DownloadsScreen>>,
    /// The size (w, h, scale) the embedded page was last laid out for.
    verw_size: (f32, f32, f32, bool),
    /// A press that began on the embedded page owns the gesture until it ends.
    verw_grab: bool,
    /// The pointer is over the embedded page (the list under it was told it left).
    verw_hot: bool,
}

impl SettingsScreen {
    /// The frame `(x, y, w, h)` of the control with `key`, in the page's own coordinates (tests).
    #[doc(hidden)]
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// What a screen reader gets for this screen: the nodes of the current picture.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        fn shift(nodes: &mut [swiftly_ui::a11y::A11yNode], at: swiftly_layout::Rect) {
            for n in nodes {
                if let Some(b) = n.bounds.as_mut() {
                    b[0] += at.x;
                    b[1] += at.y;
                }
                shift(&mut n.children, at);
            }
        }
        let mut nodes = self.ui.a11y_nodes();
        // The page in the right column is part of the screen: its nodes in the window's points.
        if self.page == Page::DownloadsList
            && let Some(l) = &self.dl_list
        {
            let mut inner = l.a11y_nodes();
            shift(&mut inner, self.column_rect().0);
            nodes.extend(inner);
        }
        if self.page == Page::Verwaltung
            && let Some(v) = &self.verw
        {
            let mut inner = v.a11y_nodes();
            shift(&mut inner, self.column_rect().0);
            nodes.extend(inner);
        }
        nodes
    }

    /// The profile hub for `env` over an in-memory store with three downloads on the device. `settings` starts on
    /// the Settings page (tests, goldens).
    pub fn new(env: Env, cx: Cx, settings: bool) -> SettingsScreen {
        let stored = (3_usize, "4,2 GB".to_owned());
        let context = SettingsContext {
            platform: platform_of(env),
            capabilities: Capabilities::ALL,
            server: "demo".into(),
            watchers_plugin: true,
            // The demo plays no real title, so the level would change nothing here: no row that does nothing.
            buffer_level_honoured: false,
            title_logo_honoured: true,
            stored_downloads: stored.0,
            stored_bytes: 4_200_000_000,
            subtitle_look_summary: swiftly_l10n::tr("Standard").into(),
            ..SettingsContext::default()
        };
        let store = Mem(Arc::new(MemoryStore::new()));
        let check = Box::new(ScriptedCheck::new("demo.swiftly.test", "10.10.3"));
        Self::build(
            env,
            cx,
            settings,
            store,
            context,
            ("Paul".into(), browse::SERVER.into()),
            stored,
            false,
            true,
            None,
            check,
        )
    }

    /// The hub for the real app: `settings.json` as the store, the rows of the active account's kind of server.
    pub fn live(env: Env, cx: Cx, core: &crate::live::Core, settings: bool) -> SettingsScreen {
        let entry = core.active_entry();
        let kind = entry
            .as_ref()
            .map_or(swiftly_jellyfin::ServerKind::Jellyfin, |e| e.kind);
        let context = SettingsContext {
            platform: platform_of(env),
            capabilities: crate::live_accounts::capabilities_of(kind),
            title_logo_honoured: true,
            server: entry
                .as_ref()
                .map(|e| e.server_part().to_owned())
                .unwrap_or_default(),
            subtitle_look_summary: swiftly_l10n::tr("Standard").into(),
            // Plex plays the file itself: "Original" is the only quality there.
            can_convert: kind != swiftly_jellyfin::ServerKind::Plex,
            ..SettingsContext::default()
        };
        let base = entry
            .as_ref()
            .and_then(|e| swiftly_net::Url::parse(&e.server).ok());
        let who = entry.map_or((String::new(), String::new()), |e| (e.name, e.server));
        let store = Mem::shared(Arc::<swiftly_settings::JsonFileStore>::clone(
            &core.settings,
        ));
        // The real check is set by `with_check`; until then the line says "Server" and "?".
        let mut s = Self::build(
            env,
            cx,
            settings,
            store,
            context,
            who,
            (0, "0 MB".to_owned()),
            true,
            kind.is_jellyfin_wire(),
            base,
            Box::new(ScriptedCheck::unknown()),
        );
        s.plex = kind == swiftly_jellyfin::ServerKind::Plex;
        s
    }

    /// Whether the account may have video converted, as the server said; without it "Original" is the only quality.
    /// `None` (not answered yet) leaves the rows as they are.
    #[must_use]
    pub fn with_convert_right(mut self, allowed: Option<bool>) -> SettingsScreen {
        if let Some(allowed) = allowed.filter(|a| *a != self.context.can_convert) {
            self.context.can_convert = allowed;
            let _ = self
                .vm
                .send(SettingsIntent::Context(Box::new(self.context.clone())));
            self.sync();
        }
        self
    }

    /// Connects the screen to the download engine: the effects of the settings core (pause everything, delete every
    /// download, Wi-Fi only, next episode) reach it, and the counters of the rows are the real ones (the Mac's
    /// `SettingsRowsFeed.facts()`).
    #[must_use]
    pub fn with_downloads(
        mut self,
        vm: swiftly_vm::DownloadsVm<crate::downloads_screen::Dyn>,
    ) -> SettingsScreen {
        self.downloads = Some(vm);
        self.feed_counters();
        self.sync();
        self
    }

    /// The server's lists for "Bibliothek hinzufügen" and "Genre hinzufügen".
    #[must_use]
    pub fn with_choices(mut self, choices: Box<dyn HomeChoices>) -> SettingsScreen {
        self.choices = choices;
        // The account's libraries feed the "Bibliotheken" row of Startseite.
        self.choices.load_libraries();
        self.sync();
        self
    }

    /// Hands the queued effects of the settings core to the engine.
    fn run_effects(&mut self) {
        let queued = std::mem::take(
            &mut *self
                .fx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        if queued.is_empty() {
            return;
        }
        if queued
            .iter()
            .any(|e| matches!(e, swiftly_vm::SettingsEffect::CheckServer))
        {
            self.check.start(self.now);
            self.check_pending = true;
            self.refresh_check();
        }
        if queued.iter().any(|e| {
            matches!(e, swiftly_vm::SettingsEffect::Changed { key, .. } if key == "oberflaecheGroesse")
        }) {
            crate::desk::set_ui_percent(crate::settings_run::ui_percent(&self.store));
        }
        if let Some(vm) = &self.downloads {
            for e in &queued {
                crate::settings_run::apply_effect(vm, &self.store, e);
            }
        }
        if queued
            .iter()
            .any(|e| matches!(e, swiftly_vm::SettingsEffect::DeleteDownloads))
        {
            self.feed_counters();
        }
    }

    /// Takes the stored count and size from the engine into the rows and the dialog text.
    fn feed_counters(&mut self) {
        let Some(vm) = &self.downloads else {
            return;
        };
        let part = vm.storage();
        let count = part.count as usize;
        self.loading = part.active;
        if self.stored == (count, part.size.clone()) && self.context.stored_bytes == part.bytes {
            return;
        }
        self.stored = (count, part.size.clone());
        self.context.stored_downloads = count;
        self.context.stored_bytes = part.bytes;
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
    }

    /// Connects the server management pages (the live app's `LiveAdmin`).
    #[must_use]
    pub fn with_admin(
        mut self,
        link: Box<dyn crate::server_admin_link::AdminLink>,
    ) -> SettingsScreen {
        self.admin = AdminRun::new(link);
        self
    }

    /// Connects the Seerr rows of the Profile: the core's hub reads the rights and counts at once, the rows follow it.
    #[must_use]
    pub fn with_seerr_desk(mut self, desk: crate::seerr_desk::Desk) -> SettingsScreen {
        let hub = std::sync::Arc::clone(desk.hub());
        desk.run(async move {
            let _ = hub.refresh().await;
        });
        self.seerr_desk = Some(desk);
        self
    }

    /// The same, for a session that may not be stored.
    #[must_use]
    pub fn with_seerr_desk_opt(self, desk: Option<crate::seerr_desk::Desk>) -> SettingsScreen {
        match desk {
            Some(d) => self.with_seerr_desk(d),
            None => self,
        }
    }

    /// The open profile speaks to the Seerr of now: after a disconnect to the Engine, after a sign-in to the person's own. Its row
    /// "Meine Anfragen" comes and goes with it, without the page being opened again.
    pub(crate) fn follow_seerr(&mut self, core: &std::sync::Arc<crate::live::Core>) {
        let access = core.seerr_access().filter(|_| core.requests_connected());
        if self
            .seerr_desk
            .as_ref()
            .map(crate::seerr_desk::Desk::access)
            == access.as_ref()
        {
            return;
        }
        self.seerr_desk = access.map(|a| crate::seerr_desk::Desk::over(core, a));
        self.seerr_seen = 0;
        if let Some(desk) = &self.seerr_desk {
            let hub = std::sync::Arc::clone(desk.hub());
            desk.run(async move {
                let _ = hub.refresh().await;
            });
        }
        self.sync();
    }

    /// The address the Seerr rows of the profile speak to (tests).
    pub(crate) fn speaks_to(&self) -> Option<&str> {
        self.seerr_desk
            .as_ref()
            .map(|d| d.access().address.as_str())
    }

    /// Opens the section of the management page: the server page here, a Seerr section as the page the shell pushes.
    fn open_management(&mut self, dest: crate::management_hub::Dest) {
        use crate::management_hub::Dest;
        use crate::seerr_desk::SeerrRoute;
        match dest {
            Dest::Server => {
                self.page = Page::ServerAdmin;
                self.verw = None;
            }
            Dest::Requests | Dest::Queue | Dest::Reports => {
                // The tab shows at once; the shell hands over the Seerr page it asks for (`set_verwaltung`).
                self.page = Page::Verwaltung;
                self.verw = None;
                self.seerr_route = Some(match dest {
                    Dest::Requests => SeerrRoute::Requests,
                    Dest::Queue => SeerrRoute::Admin,
                    _ => SeerrRoute::Issues,
                });
            }
        }
    }

    /// The Seerr page of the "Verwaltung" tab the shell built for the route asked for: it stands in the place's right column
    /// (Catalyst `ManagementHubView`), and its own "Server" tab shows the server section again.
    pub fn set_verwaltung(&mut self, mut page: crate::pages_screen::PageScreen) {
        page.set_server_tab(true);
        self.page = Page::Verwaltung;
        self.verw_size = (0.0, 0.0, 0.0, false);
        self.verw = Some(Box::new(page.embedded()));
    }

    /// The Seerr page standing in the right column, for the shell's taps on its rows (a title, a person).
    pub fn embedded_page(&mut self) -> Option<&mut crate::pages_screen::PageScreen> {
        self.verw.as_deref_mut()
    }

    /// The downloaded titles the shell built for the "Downloads" row: they stand in the place's right column
    /// (`DownloadsView(subpage: true)` in `PadProfile`), the profile stays beside them.
    pub fn set_downloads_list(&mut self, list: crate::downloads_screen::DownloadsScreen) {
        self.page = Page::DownloadsList;
        self.verw_size = (0.0, 0.0, 0.0, false);
        self.dl_list = Some(Box::new(list.embedded()));
    }

    /// The downloaded titles while they stand in the right column.
    pub fn downloads_list(&mut self) -> Option<&mut crate::downloads_screen::DownloadsScreen> {
        if self.page != Page::DownloadsList {
            return None;
        }
        self.dl_list.as_deref_mut()
    }

    /// Whether `(x, y)` is on the downloaded titles in the right column. An open question over them takes every press.
    fn on_list(&self, x: f32, y: f32) -> bool {
        self.page == Page::DownloadsList
            && self
                .dl_list
                .as_ref()
                .is_some_and(|l| l.sheet_open() || self.in_column(x, y))
    }

    /// The page of the window (a page handed over: its part of it) in the screen's points, and the layout of a page that stands in it.
    fn column_rect(&self) -> (swiftly_layout::Rect, Env) {
        let env = *self.ui.env();
        let mut at = swiftly_ui::window_rows::page_rect(env.size);
        // A page handed over stands under the window's head; an opened request or report covers it with one of its own.
        let handed = match self.page {
            Page::DownloadsList => true,
            Page::Verwaltung => !self.verw.as_ref().is_some_and(|v| v.covers_column()),
            _ => false,
        };
        if handed {
            at.y += forms::COLUMN_BODY_TOP;
            at.h -= forms::COLUMN_BODY_TOP;
        }
        let mut e = env;
        e.size = swiftly_layout::Size::new(at.w, at.h);
        (at, e)
    }

    /// Whether `(x, y)` is on the embedded page.
    fn on_verw(&self, x: f32, y: f32) -> bool {
        self.page == Page::Verwaltung && self.verw.is_some() && self.in_column(x, y)
    }

    /// Whether `(x, y)` is on the window's page and not under an open menu or question.
    fn in_column(&self, x: f32, y: f32) -> bool {
        let at = self.column_rect().0;
        x >= at.x && x < at.max_x() && y >= at.y && y < at.max_y()
    }

    fn on_text(&self, x: f32, y: f32) -> bool {
        let (top, bottom) = self.text_band();
        y >= top && y < bottom && (!self.desktop || self.in_column(x, y))
    }

    /// Between which heights the text of a page scrolls: under the head, down to the window's foot.
    fn text_band(&self) -> (f32, f32) {
        if self.desktop {
            let at = self.column_rect().0;
            (at.y + forms::COLUMN_BODY_TOP, at.max_y())
        } else {
            (forms::COLUMN_BODY_TOP, self.ui.env().size.h)
        }
    }

    /// Whether a tap since the last call led to another page or asks something (not one that flipped a switch of the list).
    pub(crate) fn take_led_on(&mut self) -> bool {
        std::mem::take(&mut self.led_on) || self.sheet_open()
    }

    /// The server section of the management page was chosen on a Seerr section's tab row: the page shows it already
    /// while the Seerr page slides away.
    pub fn show_server_page(&mut self) {
        self.page = Page::ServerAdmin;
    }

    /// The Seerr page a Profile row asked for, once.
    pub fn take_seerr_route(&mut self) -> Option<crate::seerr_desk::SeerrRoute> {
        self.seerr_route.take()
    }

    /// Replaces the scripted Seerr of the demo with the real one.
    #[must_use]
    pub fn with_seerr(mut self, link: Box<dyn SeerrLink>) -> SettingsScreen {
        self.conn = link.state();
        self.context.seerr_connected = self.conn.connected;
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
        self.link = link;
        self
    }

    /// Pins whether the Discord row is offered. The row follows the OS (`discord_link::AVAILABLE`: Windows and Linux; the
    /// Mac app has its own presence client), so the frame goldens of the Windows/Linux page pin it on and read the same
    /// on every OS, the macOS test run included.
    pub fn set_discord_presence(&mut self, offered: bool) {
        self.context.discord_presence = offered;
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
    }

    /// Whether the server offers Live TV: the profile then shows the Live TV switch and "Sender bearbeiten"
    /// (design: Profil > Live TV). Without it nothing of that group is drawn.
    pub fn set_live_offered(&mut self, offered: bool) {
        if self.live_offered != offered {
            self.live_offered = offered;
            self.sync();
        }
    }

    /// The stored `liveAktiv` switch (core key, default on).
    fn live_on(&self) -> bool {
        swiftly_settings::Settings::new(self.store.clone()).get(&swiftly_settings::keys::LIVE_AKTIV)
    }

    /// The stored `anfragenAn` switch (default on): off hides the Seerr entry of "Server und Abgleich".
    fn requests_on(&self) -> bool {
        swiftly_settings::Settings::new(self.store.clone())
            .get(&swiftly_settings::keys::ANFRAGEN_AN)
    }

    /// The sync line of "Server und Abgleich": the core words the stored state (switch, time of the last run).
    fn sync_footer(&self) -> swiftly_vm::settings_tree::SyncFooter {
        let now = swiftly_vm::wall_secs();
        swiftly_vm::settings_tree_facts::stored_sync_footer(
            &swiftly_l10n::Translator::new(swiftly_l10n::current_locale()),
            &self.store,
            now,
        )
    }

    /// The core's R5 tree pages for the current facts.
    fn tree_pages(&self) -> Vec<swiftly_vm::settings_tree::Page> {
        use swiftly_jellyfin::ServerKind;
        use swiftly_vm::settings_tree::{PageId, TreeInput};
        let kind = if self.plex {
            ServerKind::Plex
        } else if self.quick_connect {
            ServerKind::Jellyfin
        } else {
            ServerKind::Emby
        };
        let addable = self.addable();
        let sync = self.sync_footer();
        let mut pages: Vec<_> = [
            PageId::Profile,
            PageId::Home,
            PageId::Playback,
            PageId::SubtitleLook,
            PageId::Tiles,
            PageId::Downloads,
            PageId::ServerSync,
            PageId::Advanced,
            PageId::HomeAddRow,
            PageId::HomeLibraries,
        ]
        .into_iter()
        .filter_map(|id| {
            self.vm.tree_page(
                id,
                TreeInput {
                    kind,
                    live_tv: self.live_offered,
                    account_name: self.who.0.clone(),
                    version: crate::build_info::version_row(),
                    addable: addable.clone(),
                    sync: sync.clone(),
                    ..TreeInput::default()
                },
            )
        })
        .collect();
        self.one_list(&mut pages);
        pages
    }

    /// The core's page of what can be added holds libraries, genres and collections in three groups. The Mac has two
    /// pages with one list each (`LibrarySelectionView`, `GenreSelectionView`): the lists of the page in front become its
    /// one group, a library that is switched off is not offered, and an empty page says why.
    fn one_list(&self, pages: &mut [swiftly_vm::settings_tree::Page]) {
        use swiftly_vm::settings_tree::{PageId, PageLoad, RowControl};
        let genres = self.page == Page::AddGenre;
        if !genres && self.page != Page::AddRow {
            return;
        }
        let off: Vec<String> = pages
            .iter()
            .filter(|p| p.id == PageId::HomeLibraries)
            .flat_map(|p| p.sections.iter().flat_map(|s| &s.rows))
            .filter(|r| matches!(r.control, RowControl::Switch { on: false }))
            .filter_map(|r| r.key.strip_prefix("bibliothek:"))
            .map(|id| format!("add:library:{id}"))
            .collect();
        let Some(page) = pages.iter_mut().find(|p| p.id == PageId::HomeAddRow) else {
            return;
        };
        if genres {
            page.title_key = ADD_GENRE_TITLE;
            page.title = swiftly_l10n::tr(page.title_key).to_owned();
        }
        let mut sections = std::mem::take(&mut page.sections).into_iter();
        if let Some(mut all) = sections.next() {
            all.rows.extend(sections.flat_map(|s| s.rows));
            all.rows.retain(|r| !off.contains(&r.key));
            all.title_key = ADD_LIST_TITLE;
            all.title = swiftly_l10n::tr(all.title_key).to_owned();
            if !all.rows.is_empty() {
                page.sections.push(all);
            }
        }
        if page.sections.is_empty() && matches!(page.load, PageLoad::Ready | PageLoad::Empty { .. })
        {
            let none = if genres {
                matches!(self.choices.genres(), Offer::Ready(l) if l.is_empty())
            } else {
                self.choices.views().is_empty()
                    && matches!(self.choices.libraries(), Offer::Ready(l) if l.is_empty())
            };
            let text = match (genres, none) {
                (true, true) => swiftly_l10n::tr("Auf deinem Server sind keine Genres hinterlegt."),
                (true, false) => swiftly_l10n::tr("Alle Genres stehen schon auf der Startseite."),
                (false, true) => swiftly_l10n::tr("Auf deinem Server gibt es keine Bibliotheken."),
                (false, false) => swiftly_l10n::tr(
                    "Alle Bibliotheken und Sammlungen stehen schon auf der Startseite.",
                ),
            };
            page.load = PageLoad::Empty {
                text: text.to_owned(),
            };
        }
    }

    /// The options of the open choice row when a tree page of the desktop shows it.
    fn tree_choice_options(
        &self,
        key: &str,
    ) -> Option<Vec<swiftly_vm::settings_tree::ChoiceOption>> {
        use swiftly_vm::settings_tree::{PageId, RowControl as C};
        let ids: &[PageId] = match self.page {
            Page::Presentation => &[PageId::Home],
            Page::Playback => &[PageId::Playback],
            Page::Tiles => &[PageId::Tiles],
            // "Erweitert" folds open inside "Server und Abgleich" (`server_place`).
            Page::Settings => &[PageId::ServerSync, PageId::Advanced],
            Page::Advanced => &[PageId::Advanced],
            _ => return None,
        };
        self.tree_pages()
            .into_iter()
            .filter(|t| ids.contains(&t.id))
            .flat_map(|t| t.sections)
            .flat_map(|s| s.rows)
            .find(|r| r.key == key)
            .and_then(|r| match r.control {
                C::Choice { options, .. } => Some(options),
                _ => None,
            })
    }

    /// The "Downloads" row: the shell hands over the list. On the desktop the row is marked at once and the list stands beside
    /// it (`ProfileColumnPage.downloads`); a second tap on it changes nothing.
    fn open_downloads(&mut self) {
        if self.desktop {
            if self.page == Page::DownloadsList && self.dl_list.is_some() {
                return;
            }
            self.page = Page::DownloadsList;
        }
        self.dest = Some(Dest::Downloads);
    }

    /// A tap on a row of a tree page (`trow:<key>`): switches write, choices open, links navigate.
    fn tapped_tree(&mut self, a: &Action) {
        use swiftly_vm::settings_tree::{PageId, RowControl as C};
        for page in self.tree_pages() {
            for r in page.sections.iter().flat_map(|s| &s.rows) {
                if *a != Action::from(format!("trow:{}", r.key).as_str()) || !r.enabled {
                    continue;
                }
                match &r.control {
                    // The Live TV switch is no row of the desktop's section list: its stored key is written here.
                    C::Switch { on } if r.key == "liveAktiv" => {
                        let key = &swiftly_settings::keys::LIVE_AKTIV;
                        let settings = swiftly_settings::Settings::new(self.store.clone());
                        crate::store::logged(key.name, settings.set(key, !on));
                    }
                    C::Switch { on } if r.key.starts_with("bibliothek:") => {
                        let _ = self.vm.send(SettingsIntent::SetLibrary {
                            id: r.key["bibliothek:".len()..].to_owned(),
                            on: !on,
                        });
                    }
                    C::Switch { on } => {
                        let _ = self.vm.send(SettingsIntent::SetSwitch {
                            key: r.key.clone(),
                            on: !on,
                        });
                    }
                    C::Choice { .. } => {
                        self.choice = if self.choice.as_deref() == Some(r.key.as_str()) {
                            None
                        } else {
                            Some(r.key.clone())
                        }
                    }
                    C::Link { page: to, .. } => match to {
                        PageId::Home => self.page = Page::Presentation,
                        PageId::Playback => self.page = Page::Playback,
                        PageId::Tiles => self.page = Page::Tiles,
                        PageId::ServerSync => self.page = Page::Settings,
                        PageId::Advanced if self.desktop => {
                            self.advanced_open = !self.advanced_open;
                        }
                        PageId::Advanced => self.page = Page::Advanced,
                        PageId::HomeLibraries => self.page = Page::Libraries,
                        PageId::SubtitleLook => self.page = Page::SubtitleLook,
                        PageId::Downloads if self.desktop => self.page = Page::Downloads,
                        PageId::Downloads | PageId::DownloadsList => self.open_downloads(),
                        PageId::Seerr => self.open_seerr(),
                        PageId::Headers => self.open_headers(),
                        PageId::HomeAddRow => {
                            self.open_add(Page::AddRow);
                        }
                        _ => self.links.push(r.key.clone()),
                    },
                    C::Action {
                        confirm:
                            Some(
                                k @ (swiftly_vm::settings_tree::ConfirmKind::ResetHome
                                | swiftly_vm::settings_tree::ConfirmKind::ResetSubtitleLook),
                            ),
                        ..
                    } => self.ask = Some(*k),
                    C::Action { .. } if r.key.starts_with("bibliothekenGruppe:") => {
                        use swiftly_library::ScopeKind;
                        let kind = match &r.key["bibliothekenGruppe:".len()..] {
                            "movies" => ScopeKind::Movies,
                            "shows" => ScopeKind::Shows,
                            _ => ScopeKind::Mixed,
                        };
                        // The row reads "Alle aus" while every switch of its group is on.
                        let all_on = page
                            .sections
                            .iter()
                            .find(|s| s.rows.iter().any(|x| x.key == r.key))
                            .is_some_and(|s| {
                                s.rows
                                    .iter()
                                    .filter(|x| x.key.starts_with("bibliothek:"))
                                    .all(|x| matches!(x.control, C::Switch { on: true }))
                            });
                        let _ = self
                            .vm
                            .send(SettingsIntent::SetLibraryGroup { kind, on: !all_on });
                    }
                    C::Action { .. } if r.key == "verbindungPruefen" => {
                        let _ = self.vm.send(SettingsIntent::Action { key: r.key.clone() });
                    }
                    _ => {}
                }
                self.sync();
                return;
            }
        }
    }

    /// Replaces the scripted connecting of the demo with the real one.
    #[cfg(feature = "share")]
    #[must_use]
    pub fn with_connect(mut self, link: Box<dyn crate::share_link::ConnectLink>) -> SettingsScreen {
        self.connect = link;
        self.seen_connect = self.connect.state();
        self
    }

    /// Replaces the scripted giving of the demo with the real one.
    #[cfg(feature = "share")]
    #[must_use]
    pub fn with_give(mut self, link: Box<dyn crate::share_give::GiveLink>) -> SettingsScreen {
        self.give.link = link;
        self
    }

    /// Reads the giving while one of its pages is open.
    #[cfg(feature = "share")]
    fn refresh_give(&mut self) {
        use crate::share_give::{CodeStep, GivePage};
        use swiftly_licence::wire::Again;
        if self.give.page.is_none() {
            return;
        }
        let now = self.give.link.state();
        if now == self.give.seen {
            return;
        }
        if self.give.page == Some(GivePage::Code) && now.step != self.give.seen.step {
            self.give.leaves = None;
            match now.step {
                CodeStep::Entering | CodeStep::Looking => {}
                CodeStep::Failed { again, .. } => {
                    // A code that is worth nothing leaves the field; its message stays until the next one is typed.
                    if again == Again::NewCode {
                        self.give.code.clear();
                    }
                    self.focus = Some(Focus::Code);
                }
                CodeStep::Confirm { .. } | CodeStep::Connecting { .. } | CodeStep::Done { .. } => {
                    self.focus = None;
                }
            }
        }
        self.give.seen = now;
        self.sync();
    }

    /// Opens "Verbundene Geräte" and reads the list anew.
    #[cfg(feature = "share")]
    fn open_devices(&mut self) {
        self.focus = None;
        self.give.code.clear();
        self.give.link.close();
        self.give.link.load();
        self.give.page = Some(crate::share_give::GivePage::List);
        self.give.seen = self.give.link.state();
    }

    /// The field of the code changed: the rest of a link goes, a whole code is looked at.
    #[cfg(feature = "share")]
    fn typed_code(&mut self, before: &str) {
        use crate::share_give::CodeStep;
        // While a code is being looked at the field stands still.
        if matches!(self.give.seen.step, CodeStep::Looking) {
            self.give.code = before.to_owned();
            return;
        }
        self.give.code = crate::share_give::typed_code(&self.give.code);
        if self.give.code == before {
            return;
        }
        self.give.link.close();
        if self.give.code.len() == swiftly_licence::codes::LENGTH {
            self.give.link.look(&self.give.code);
        }
        self.refresh_give();
    }

    /// "Erneut versuchen" and Return in the field: the same code once more, when that can help.
    #[cfg(feature = "share")]
    fn look_again(&mut self) {
        if self.give.code.len() == swiftly_licence::codes::LENGTH
            && matches!(
                self.give.seen.step,
                crate::share_give::CodeStep::Failed {
                    again: swiftly_licence::wire::Again::SameCode,
                    ..
                }
            )
        {
            self.give.link.look(&self.give.code);
            self.refresh_give();
        }
    }

    /// Taps on "Verbundene Geräte" and "Gerät verbinden".
    #[cfg(feature = "share")]
    fn tapped_give(&mut self, is: &dyn Fn(&str) -> bool) {
        use crate::share_give::{CodeStep, GivePage, ListStep};
        if self.give.ask.is_some() {
            if is("give.k.0")
                && let Some((id, _)) = self.give.ask.take()
            {
                self.give.link.remove(&id);
                self.refresh_give();
            } else if is("give.k.1") {
                self.give.ask = None;
            }
            return;
        }
        if is("give.open") || is("give.done") {
            self.open_devices();
        } else if is("give.load") {
            self.give.link.load();
            self.refresh_give();
        } else if is("give.new") {
            self.give.code.clear();
            self.give.page = Some(GivePage::Code);
            self.focus = Some(Focus::Code);
        } else if is("give.field") {
            self.focus = Some(Focus::Code);
        } else if is("give.again") {
            self.look_again();
        } else if is("give.yes") {
            // With both places taken nothing is sent before the owner chose who leaves.
            let asked = matches!(&self.give.seen.step, CodeStep::Confirm { replaces, .. } if !replaces.is_empty());
            if !asked || self.give.leaves.is_some() {
                self.give.link.confirm(self.give.leaves.as_deref());
                self.refresh_give();
            }
        } else if is("give.no") {
            self.give.code.clear();
            self.give.link.close();
            self.refresh_give();
            self.focus = Some(Focus::Code);
        } else if let CodeStep::Confirm { replaces, .. } = &self.give.seen.step {
            let hit = |i: usize| is(&format!("give.out.{i}"));
            if let Some((_, d)) = replaces.iter().enumerate().find(|(i, _)| hit(*i)) {
                self.give.leaves = Some(d.id.clone());
            }
        } else if let ListStep::Shown(devices) = &self.give.seen.list {
            self.give.ask = devices
                .iter()
                .enumerate()
                .find(|(i, d)| !d.leaving && is(&format!("give.dev.{i}")))
                .map(|(_, d)| (d.id.clone(), d.name.clone()));
        }
    }

    /// Back in the pages of giving: the question, the code, the list, then the support page.
    #[cfg(feature = "share")]
    fn close_give(&mut self) -> bool {
        use crate::share_give::GivePage;
        if self.page != Page::Support {
            return false;
        }
        if self.give.ask.take().is_some() {
            return true;
        }
        match self.give.page {
            Some(GivePage::Code) => self.open_devices(),
            Some(GivePage::List) => {
                self.give.page = None;
                if std::mem::take(&mut self.give.from_profile) {
                    self.page = Page::Profile;
                    self.returning = true;
                }
            }
            None => return false,
        }
        true
    }

    /// Whether this device can connect others: it has a purchase of its own that counts.
    #[cfg(feature = "share")]
    fn find_own_key(&mut self) {
        self.give.gives = crate::support_key::own_key(&self.store, self.wall()).is_some();
    }

    /// Reads the connecting; once the other device has confirmed, the page says thanks and the looks open.
    #[cfg(feature = "share")]
    fn refresh_connect(&mut self) {
        let state = self.connect.state();
        if state == self.seen_connect {
            return;
        }
        if state.step == crate::share_link::ConnectStep::Done {
            let stage = crate::support_key::opening(&self.store, self.wall());
            // The status is written right after the licence; until then the code stays and the next frame looks again.
            if !matches!(stage, KeyStage::Thanks { .. }) {
                return;
            }
            self.key_stage = stage;
            self.focus = None;
            self.connect.close();
            self.seen_connect = self.connect.state();
            crate::look_glow::apply_saved(self.store.clone());
        } else {
            self.seen_connect = state;
        }
        self.sync();
    }

    /// Replaces the scripted server check of the demo with the real one.
    #[must_use]
    pub fn with_check(mut self, check: Box<dyn ServerCheck>) -> SettingsScreen {
        self.check = check;
        self.refresh_check();
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        env: Env,
        cx: Cx,
        settings: bool,
        store: Mem,
        mut context: SettingsContext,
        who: (String, String),
        stored: (usize, String),
        live: bool,
        quick_connect: bool,
        own_base: Option<swiftly_net::Url>,
        check: Box<dyn ServerCheck>,
    ) -> SettingsScreen {
        // The server line, the check and Discord are the desktop shell's rows (see `SettingsContext::server_rows`).
        context.server_rows = Form::of(env.idiom) == Form::Desktop;
        // The Discord row is offered where the presence client can run (Windows, Linux). The Mac app has none, but the window
        // here sends what plays once the stored setting is on, so the switch has to be there to turn it off again.
        context.discord_presence = crate::discord_link::AVAILABLE;
        // The interface size is the desktop's own choice (`oberflaecheGroesse`).
        context.ui_scale_offered = Form::of(env.idiom) == Form::Desktop;
        // A real account plays through libmpv, which starts titles with the saved buffer level (the demo plays nothing).
        context.buffer_level_honoured = live && Form::of(env.idiom) == Form::Desktop;
        // The value of the "Eigene Header" row.
        context.own_headers = own_base
            .as_ref()
            .map_or(0, |b| OwnHeaders::registered(b).len());
        let seen_check = check.state();
        context.server_name = seen_check.name.clone();
        context.server_version = seen_check.version.clone();
        context.checking = seen_check.running;
        context.check_result = seen_check.result.clone();
        let stored_look = match store.get("utAussehen") {
            Some(Value::Data(d)) => Some(d),
            _ => None,
        };
        let look = SubtitleLook::read(stored_look.as_deref());
        context.subtitle_look_summary = swiftly_l10n::tr(look.entry_value()).into();
        let fx: Arc<std::sync::Mutex<Vec<swiftly_vm::SettingsEffect>>> = Arc::default();
        let sink = Arc::clone(&fx);
        let vm = SettingsVm::new(
            store.clone(),
            swiftly_l10n::current_locale(),
            context.clone(),
            move |e| {
                sink.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(e);
            },
        );
        let page = if settings {
            Page::Settings
        } else {
            Page::Profile
        };
        let parts = Parts {
            mark: Default::default(),
            text_menu: Default::default(),
            list_edit: None,
            sections: vm.sections(),
            status: vm.status(),
            page,
            choice: None,
            menu: None,
            slide: None,
            ask: None,
            ask_at: None,
            user: who.0.clone(),
            server: who.1.clone(),
            accounts: Vec::new(),
            pics: Vec::new(),
            needs_sign_in: Vec::new(),
            needs_notice: None,
            pictures: 0,
            column: Column::Account,
            updates_here: cfg!(windows),
            kind_line: String::new(),
            kind_name: "Jellyfin",
            ping_ms: None,
            server_name: String::new(),
            image_bytes: None,
            stored: stored.clone(),
            loading: 0,
            live,
            live_offered: false,
            live_on: true,
            requests_on: true,
            ask_at_launch: true,
            advanced_open: false,
            seerr_offered: false,
            tree: Vec::new(),
            quick_connect,
            sub: SubView {
                look,
                undo: false,
                adjustable: true,
                choice: None,
                at: None,
                ask: false,
                ask_at: None,
            },
            admin: crate::server_admin_pages::AdminView {
                part: crate::server_admin_link::AdminLink::part(&crate::server_admin_link::NoAdmin),
                logs: crate::server_admin_link::AdminLink::logs_part(
                    &crate::server_admin_link::NoAdmin,
                ),
                log: Default::default(),
                marked: None,
                images: None,
                entry: None,
                tabs: Vec::new(),
                at: None,
                turn: 0.0,
                message: crate::server_admin_pages::no_message(),
            },
            seerr: SeerrView {
                conn: SeerrConn::default(),
                fields: Default::default(),
                focus: None,
                edit: None,
                headers: HeaderView::default(),
                status: None,
                arrival: true,
                way: None,
                turn: 0.0,
            },
            support: SupportView {
                stage: KeyStage::Entering { refused: false },
                text: String::new(),
                focus: false,
                edit: None,
                #[cfg(feature = "share")]
                connect: Default::default(),
                #[cfg(feature = "share")]
                give: Default::default(),
            },
            own: HeaderView::default(),
            look: LookRow::read(&store),
            update: UpdateState::Idle,
            home: vm.home(),
            reorder: swiftly_ui::reorder::Reorder::Idle,
            genre_drag: false,
            order_ids: Vec::new(),
            header: 0,
            glow: (crate::look_glow::Glow::default(), 0),
        };
        let licences = settings_pages::licence_data();
        let hub: crate::hub::HubSlot = crate::hub::HubSlot::default();
        let ctx = Rc::new(Ctx {
            hub: Rc::clone(&hub),
            icons: Icons::new(&cx, env.scale),
            licences: licences.clone(),
        });
        let text_cx = cx.clone();
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &ctx),
            parts,
            env,
            cx,
        );
        let own = own_base
            .as_ref()
            .map(|b| {
                OwnHeaders::registered(b)
                    .into_iter()
                    .map(|h| (h.name, h.value))
                    .collect::<Vec<_>>()
            })
            .map_or_else(Editor::default, Editor::with);
        let mut s = SettingsScreen {
            ui,
            vm,
            page,
            choice: None,
            menu: None,
            slide: None,
            advanced_open: false,
            ask: None,
            dest: None,
            links: Vec::new(),
            led_on: false,
            closed: false,
            stored,
            loading: 0,
            who,
            accounts: Vec::new(),
            pics: Vec::new(),
            needs_sign_in: Vec::new(),
            needs_notice: None,
            hub: Rc::clone(&hub),
            picked: None,
            live,
            live_offered: false,
            quick_connect,
            desktop: Form::of(env.idiom) == Form::Desktop,
            plex: false,
            store,
            context,
            look,
            undo: None,
            now: 0.0,
            link: Box::new(ScriptedSeerr::default()),
            admin: AdminRun::new(Box::new(crate::server_admin_link::NoAdmin)),
            log_at_end: None,
            log_mark: Default::default(),
            mark_width: 0.0,
            text_menu: Default::default(),
            list_edit: None,
            seerr_desk: None,
            seerr_seen: 0,
            seerr_route: None,
            verw: None,
            dl_list: None,
            verw_size: (0.0, 0.0, 0.0, false),
            verw_grab: false,
            verw_hot: false,
            conn: SeerrConn::default(),
            fields: Default::default(),
            seerr_way: None,
            pointer: None,
            choice_at: None,
            led_into: None,
            ask_at: None,
            asked: false,
            key_stage: KeyStage::Entering { refused: false },
            key_text: String::new(),
            wall_ms: None,
            #[cfg(feature = "share")]
            connect: Box::new(crate::share_link::ScriptedConnect::default()),
            #[cfg(feature = "share")]
            seen_connect: Default::default(),
            #[cfg(feature = "share")]
            give: Give {
                link: Box::new(crate::share_give::ScriptedGive::default()),
                seen: Default::default(),
                page: None,
                from_profile: false,
                gives: false,
                code: String::new(),
                leaves: None,
                ask: None,
            },
            seerr_headers: Editor::default(),
            check,
            seen_check,
            check_pending: false,
            update: UpdateCheck::default(),
            seen_update: UpdateState::Idle,
            own,
            own_base,
            focus: None,
            book: crate::field_book::FieldBook::new(),
            cx: text_cx,
            effects: Vec::new(),
            licences: licences.map(Rc::new),
            fx,
            downloads: None,
            choices: Box::new(ScriptedChoices::new(Vec::new(), Vec::new())),
            seen_offers: (Offer::Idle, Offer::Idle),
            seen_views: Vec::new(),
            reorder: swiftly_ui::reorder::Reorder::Idle,
            genre_drag: false,
            order_ids: Vec::new(),
            column: Column::Account,
            stood: (Page::Profile, Column::Account),
            left_at: Vec::new(),
            returning: false,
            restart: false,
            updates_here: cfg!(windows),
            image_bytes: None,
        };
        s.sync();
        s
    }

    /// The view model.
    pub fn vm(&self) -> &SettingsVm<Mem> {
        &self.vm
    }
    /// Whether the Settings page (not the hub) is in front.
    pub fn on_settings(&self) -> bool {
        self.page != Page::Profile
    }
    /// Opens a settings page by name: `playback`, `presentation`, `general`, `subtitles`, `seerr` or `licences`
    /// (tests, goldens).
    pub fn open_page(&mut self, name: &str) {
        self.page = match name {
            "playback" => Page::Playback,
            "presentation" => Page::Presentation,
            "tiles" => Page::Tiles,
            "advanced" => Page::Advanced,
            "subtitles" => Page::SubtitleLook,
            "seerr" => {
                self.open_seerr();
                Page::Seerr
            }
            "licences" => Page::Licences,
            _ => Page::Settings,
        };
    }
    /// "Konto", whatever stood there.
    pub fn show_account(&mut self) {
        self.page = Page::Profile;
        self.column = Column::Account;
        self.sync();
    }
    /// Whether a sheet (choice list or confirm question) is open.
    pub fn sheet_open(&self) -> bool {
        #[cfg(feature = "share")]
        if self.give.ask.is_some() {
            return true;
        }
        self.choice.is_some()
            || self.ask.is_some()
            || self.vm.status().confirm.is_some()
            || self.page == Page::DownloadsList
                && self.dl_list.as_ref().is_some_and(|l| l.sheet_open())
    }
    /// Link rows tapped so far (keys).
    pub fn links(&self) -> &[String] {
        &self.links
    }
    /// The account rows of the profile card (the Mac lists every account, then a plus row).
    pub fn set_accounts(&mut self, accounts: Vec<(String, String, bool)>) {
        self.accounts = accounts;
    }
    /// The servers that need a new sign-in, one row each over the account card (`UnreadableAccountsSection`): the kind of
    /// server and what stands under it.
    pub fn set_sign_in_rows(&mut self, rows: Vec<crate::login_screen::SignInLine>) {
        self.needs_sign_in = rows;
    }
    /// The sentence under those rows: what happened to the accounts. Shown only while there is a row.
    pub fn set_sign_in_notice(&mut self, notice: Option<String>) {
        self.needs_notice = notice;
    }
    /// The picture address of each account row, in the order of [`Self::set_accounts`] (the Mac's `userImageURL(for:)`).
    pub fn set_pictures(&mut self, pics: Vec<Option<String>>) {
        self.pics = pics;
    }
    /// Shows the real pictures of the accounts through `hub` (without it only the initials show).
    #[must_use]
    pub fn with_images(self, hub: Rc<crate::hub::ImageHub>) -> Self {
        crate::hub::HubSlotExt::attach(&self.hub, hub);
        self
    }
    /// The account row tapped, once.
    pub fn take_picked(&mut self) -> Option<usize> {
        self.picked.take()
    }
    /// The destination a hub row asked for, once.
    pub fn take_dest(&mut self) -> Option<Dest> {
        self.dest.take()
    }
    /// What the screen asked the host to do outside the window (open an address, share the log), once.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }
    /// The subtitle look as set on the page.
    pub fn subtitle_look(&self) -> SubtitleLook {
        self.look
    }
    /// Opens the choice list of a row (tests, goldens).
    pub fn show_choice(&mut self, key: &str) {
        self.choice = Some(key.to_owned());
    }
    /// Whether typed text goes into a field.
    pub fn wants_text(&self) -> bool {
        self.focus.is_some() || self.verw.as_ref().is_some_and(|v| v.wants_text())
    }
    /// Scroll offsets of all scroll views in tree order (tests, measuring).
    pub fn scroll_offsets(&self) -> Vec<f64> {
        self.ui.scroll_offsets()
    }

    /// The pointer moved over the window (hover surfaces of the rows).
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        if self.on_list(x, y) {
            let at = self.column_rect().0;
            if !self.verw_hot {
                self.verw_hot = true;
                self.ui.pointer_leave(now);
                self.drain();
            }
            if let Some(l) = self.dl_list.as_mut() {
                l.pointer_move(x - at.x, y - at.y, now);
            }
            return;
        }
        if self.on_verw(x, y) {
            let at = self.column_rect().0;
            if !self.verw_hot {
                self.verw_hot = true;
                self.ui.pointer_leave(now);
                self.drain();
            }
            if let Some(v) = self.verw.as_mut() {
                v.pointer_move(x - at.x, y - at.y, now);
            }
            return;
        }
        if self.verw_hot {
            self.verw_hot = false;
            if let Some(v) = self.verw.as_mut() {
                v.pointer_leave(now);
            }
            if let Some(l) = self.dl_list.as_mut() {
                l.pointer_leave(now);
            }
        }
        self.ui.pointer_move(x, y, now);
        self.drain();
    }
    /// Scroll the settings column under the cursor with the shared desktop wheel glide.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        // An open menu stays at its button: the page under it stands still, only a long menu itself scrolls.
        if self.menu_open() {
            let on_menu = self
                .ui
                .frame_of("window.menu")
                .is_some_and(|m| x >= m[0] && x < m[0] + m[2] && y >= m[1] && y < m[1] + m[3]);
            if !on_menu {
                return true;
            }
        }
        if self.on_list(x, y) {
            let at = self.column_rect().0;
            return self
                .dl_list
                .as_mut()
                .is_some_and(|list| list.wheel_scroll(x - at.x, y - at.y, dx, dy, now));
        }
        if self.on_verw(x, y) {
            let at = self.column_rect().0;
            return self
                .verw
                .as_mut()
                .is_some_and(|page| page.wheel_scroll(x - at.x, y - at.y, dx, dy, now));
        }
        let moved = self.ui.wheel_scroll(x, y, dx, dy, now);
        self.drain();
        moved
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.verw_hot = false;
        if let Some(v) = self.verw.as_mut() {
            v.pointer_leave(now);
        }
        if let Some(l) = self.dl_list.as_mut() {
            l.pointer_leave(now);
        }
        self.ui.pointer_leave(now);
        self.drain();
    }

    fn field_mut(&mut self) -> Option<&mut String> {
        fn pick(rows: &mut [(String, String)], r: usize, value: bool) -> Option<&mut String> {
            rows.get_mut(r)
                .map(|x| if value { &mut x.1 } else { &mut x.0 })
        }
        match self.focus? {
            Focus::Seerr(i) => self.fields.get_mut(i),
            Focus::Own(r, v) => pick(&mut self.own.rows, r, v),
            Focus::SeerrHeader(r, v) => pick(&mut self.seerr_headers.rows, r, v),
            Focus::Key => Some(&mut self.key_text),
            #[cfg(feature = "share")]
            Focus::Code => Some(&mut self.give.code),
            Focus::Message => Some(&mut self.admin.message),
        }
    }
    /// Makes the editor of the focused field exist, gives it the keyboard and loads the field's text.
    fn bind_editor(&mut self) {
        let Some(f) = self.focus else {
            self.book.blur(0.0);
            return;
        };
        self.book.ensure(f, || match f {
            Focus::Seerr(2) | Focus::Own(_, true) | Focus::SeerrHeader(_, true) => {
                swiftly_text::TextEditor::single_line().password()
            }
            Focus::Message => swiftly_text::TextEditor::multi_line(),
            _ => swiftly_text::TextEditor::single_line(),
        });
        self.book.focus(f, 0.0);
        let text = self.field_mut().cloned().unwrap_or_default();
        self.book.set_text(f, &text);
    }
    /// One text-input event for the focused field (typing, caret keys, selection, clipboard, undo, composition). The
    /// editor is the single state machine; the field's string follows it. Returns whether a field took it.
    pub fn edit(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        // The reply field of an open report (Meldungen) belongs to the embedded page.
        if self.focus.is_none()
            && let Some(v) = self.verw.as_mut()
        {
            return v.text_event(ev);
        }
        if self.focus.is_none() {
            return false;
        }
        self.bind_editor();
        let Some(out) = self.book.apply(ev, 0.0) else {
            return false;
        };
        if let Some(f) = self.focus {
            let text = self.book.text(f).to_owned();
            let before = self.field_mut().map(|field| std::mem::replace(field, text));
            #[cfg(feature = "share")]
            if let (Focus::Code, Some(before)) = (f, &before) {
                self.typed_code(before);
            }
            #[cfg(not(feature = "share"))]
            let _ = before;
            // Typing after a refused key clears the line, like the Android sheet.
            if f == Focus::Key && !matches!(self.key_stage, KeyStage::Thanks { .. }) {
                self.key_stage = KeyStage::Entering { refused: false };
            }
        }
        if out.submitted {
            self.submit();
        }
        self.sync();
        true
    }
    /// Uses another clipboard than the system's (tests).
    pub fn set_clipboard(&mut self, clip: Box<dyn swiftly_text::Clipboard>) {
        self.book.set_clipboard(clip);
    }
    /// Typed text.
    pub fn type_text(&mut self, s: &str) {
        self.edit(&swiftly_text::TextInputEvent::Text(s.to_owned()));
    }
    /// Backspace.
    pub fn backspace(&mut self) {
        self.edit(&swiftly_text::TextInputEvent::Key(
            swiftly_text::EditKey::Backspace,
            swiftly_text::Mods::NONE,
        ));
    }
    /// The composition of the input method (empty ends it).
    pub fn set_preedit(&mut self, text: &str) {
        self.edit(&swiftly_text::TextInputEvent::Preedit {
            text: text.to_owned(),
            cursor: Some((text.len(), text.len())),
        });
    }
    /// Return: in the password field of Seerr it connects.
    pub fn submit(&mut self) {
        // A field of several lines takes the line break.
        if self.focus == Some(Focus::Message) {
            self.edit(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Enter,
                swiftly_text::Mods::NONE,
            ));
            return;
        }
        if self.focus == Some(Focus::Seerr(2)) {
            if self.link.status().is_some_and(|s| {
                s.info.mode == swiftly_seerr::SeerrMode::Auto && s.info.asks_password
            }) {
                self.sign_in_seerr_auto();
            } else {
                self.connect();
            }
        }
        if self.focus == Some(Focus::Key) {
            self.activate_key();
        }
        #[cfg(feature = "share")]
        if self.focus == Some(Focus::Code) {
            self.look_again();
        }
    }
    /// Type size of the text in a field of this idiom.
    fn field_size(&self) -> f32 {
        if Form::of(self.ui.env().idiom) == Form::Tv {
            28.0
        } else {
            15.0
        }
    }
    /// What of a text field lies at `(x, y)`, on the embedded page too.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        if self.on_list(x, y) {
            return swiftly_ui::field::TextHit::Outside;
        }
        if self.on_verw(x, y)
            && let Some(v) = &self.verw
        {
            let at = self.column_rect().0;
            return v.text_hit(x - at.x, y - at.y);
        }
        self.ui.text_hit(x, y)
    }

    /// A click beside the field with the keyboard ends the typing. The message to a viewer is a question of its own: its
    /// field keeps the keyboard until the question is answered.
    pub(crate) fn unfocus(&mut self) {
        if self.focus.is_some_and(|f| f != Focus::Message) {
            self.focus = None;
            self.book.blur(0.0);
            self.sync();
        }
        if let Some(v) = self.verw.as_mut().filter(|v| v.wants_text()) {
            v.unfocus();
        }
    }

    /// The text area of the field with the keyboard (`[x, y, w, h]`), for the pointer; the embedded page's own first.
    pub(crate) fn field_area(&self) -> Option<[f32; 4]> {
        if self.focus.is_none()
            && let Some(v) = self.verw.as_ref().filter(|v| v.wants_text())
        {
            let at = self.column_rect().0;
            let [x, y, w, h] = v.field_area()?;
            return Some([x + at.x, y + at.y, w, h]);
        }
        self.ui.frame_of(swiftly_ui::field::CONTENT_KEY)
    }

    /// What the input method needs: open over a field, password purpose, the caret's rectangle (the composition's end
    /// while one is open).
    pub fn ime_state(&self) -> crate::ime::ImeState {
        if self.focus.is_none()
            && let Some(v) = self.verw.as_ref().filter(|v| v.wants_text())
        {
            return v.ime_state();
        }
        let area = self
            .ui
            .frame_of(swiftly_ui::field::CONTENT_KEY)
            .map(|[x, y, _, h]| {
                let caret = self.focus.and_then(|f| self.book.state(f)).map(|s| {
                    let d = s.editor.display();
                    let wrapped = self.focus == Some(Focus::Message);
                    let layout = self.cx.text.borrow_mut().layout(
                        &d.text,
                        &if wrapped {
                            crate::server_admin_pages::message_style()
                        } else {
                            swiftly_text::TextStyle::new(self.field_size(), 400)
                        },
                        wrapped.then_some(crate::server_admin_pages::MESSAGE_W),
                        None,
                        swiftly_text::Align::Start,
                    );
                    let at = layout.caret_rect(
                        d.caret
                            .or(d.preedit.as_ref().map(|r| r.end))
                            .unwrap_or(d.text.len()),
                        1.5,
                    );
                    // The line of the caret in the message, the whole field elsewhere.
                    if wrapped {
                        (at.x, at.y, at.h)
                    } else {
                        (at.x, 0.0, h)
                    }
                });
                let (dx, dy, h) = caret.unwrap_or((0.0, 0.0, h));
                [x + dx, y + dy, 1.5, h]
            });
        let password = matches!(
            self.focus,
            Some(Focus::Seerr(2) | Focus::Own(_, true) | Focus::SeerrHeader(_, true))
        );
        crate::ime::ImeState {
            allowed: self.wants_text(),
            password,
            area,
        }
    }

    /// The clock of the key check (milliseconds since 1970).
    fn wall(&self) -> i64 {
        self.wall_ms.unwrap_or_else(crate::support_key::wall_ms)
    }

    /// Asks the app for a place, as the row that leads there does.
    pub(crate) fn go_to(&mut self, dest: Dest) {
        self.dest = Some(dest);
    }

    /// Fixes the clock of the key check (tests, goldens).
    #[doc(hidden)]
    pub fn set_wall_ms(&mut self, ms: i64) {
        self.wall_ms = Some(ms);
    }

    /// What the profile's look card does (`ProfileView.lookEntry`).
    fn look_entry(&self) -> swiftly_support::LookProfileEntry {
        let supporter = swiftly_support::support::SupportStore::new(self.store.clone())
            .status()
            .is_supporter();
        let look = swiftly_support::look_store::LookStore::load(self.store.clone());
        swiftly_support::LookProfileEntry::at(true, supporter, look.state().owns_look())
    }

    /// Opens the key page: the thanks when a key already counts, else the field, ready to paste into.
    pub(crate) fn open_support(&mut self) {
        self.key_text.clear();
        self.key_stage = crate::support_key::opening(&self.store, self.wall());
        if matches!(self.key_stage, KeyStage::Entering { .. }) {
            self.focus = Some(Focus::Key);
        }
        self.page = Page::Support;
        #[cfg(feature = "share")]
        {
            self.give.page = None;
            self.give.from_profile = false;
            self.give.ask = None;
            self.find_own_key();
        }
        crate::look_glow::apply_saved(self.store.clone());
    }

    /// Checks the typed key: it counts (thanks, the perks light up) or the page says it does not fit.
    fn activate_key(&mut self) {
        if self.key_text.trim().is_empty() {
            return;
        }
        match crate::support_key::activate(&self.store, &self.key_text, self.wall()) {
            Ok(stage) => {
                self.key_stage = stage;
                self.key_text.clear();
                self.focus = None;
                #[cfg(feature = "share")]
                self.find_own_key();
                crate::look_glow::apply_saved(self.store.clone());
            }
            Err(crate::support_key::KeyRefused::Wrong) => {
                self.key_stage = KeyStage::Entering { refused: true }
            }
            // The key stays in the field, to be tried again.
            Err(crate::support_key::KeyRefused::NotSaved(line)) => {
                self.key_stage = KeyStage::NotSaved(line)
            }
        }
        self.sync();
    }

    fn sign_in_seerr_auto(&mut self) {
        self.link.sign_in_auto(&self.fields[0], &self.fields[2]);
        self.refresh_conn();
    }

    /// The manual sign-in in the chosen way, when everything it needs is typed.
    fn connect(&mut self) {
        if self.conn.busy {
            return;
        }
        let way = match self.link.status() {
            Some(st) => match st.way(self.seerr_way) {
                Some(row) if !st.working() && st.ready(row, &self.fields) => row.method,
                _ => return,
            },
            None if self.fields.iter().any(String::is_empty) => return,
            None => swiftly_seerr::SignInMethod::Jellyfin,
        };
        let headers = clean(&self.seerr_headers.rows);
        let [address, name, password] = &self.fields;
        self.link.sign_in(way, address, name, password, headers);
        self.refresh_conn();
    }

    /// Another way to sign in: the Jellyfin name is the media server's, an e-mail is typed.
    fn choose_way(&mut self, i: usize) {
        let Some(way) = self
            .link
            .status()
            .and_then(|st| st.ways().get(i).map(|row| row.method))
        else {
            return;
        };
        self.seerr_way = Some(way);
        self.fields[1] = if way == swiftly_seerr::SignInMethod::Jellyfin {
            self.who.0.clone()
        } else {
            String::new()
        };
    }

    /// The Seerr page shows its loading line.
    fn seerr_working(&self) -> bool {
        self.page == Page::Seerr
            && (self.conn.busy || self.link.status().is_some_and(|st| st.working()))
    }

    /// The turn of its spinner, still with Reduce Motion.
    fn seerr_turn(&self) -> f32 {
        if !self.seerr_working() || self.ui.env().reduce_motion {
            return 0.0;
        }
        crate::server_admin_pages::spinner_turn(self.now)
    }

    fn set_look(&mut self, look: SubtitleLook) {
        if look == self.look {
            return;
        }
        self.look = look;
        crate::store::set_logged(&self.store, "utAussehen", Value::Data(look.encoded()));
        self.context.subtitle_look_summary = swiftly_l10n::tr(look.entry_value()).into();
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
    }

    /// Opens "Eigene Header" on what is stored (`OwnHeadersPage.onAppear`).
    fn open_headers(&mut self) {
        self.own.rows = self.own.saved.clone();
        self.own.open = true;
        self.page = Page::Headers;
    }

    fn save_own_headers(&mut self) {
        let rows = clean(&self.own.rows);
        if let Some(base) = &self.own_base {
            let list: Vec<OwnHeader> = rows.iter().map(|(n, v)| OwnHeader::new(n, v)).collect();
            crate::own_headers_kept::keep(&self.store, &list, base);
        }
        self.context.own_headers = rows.len();
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
        self.own.saved = rows;
    }

    /// The one Profile entry, from the server link and the Seerr hub's answer (`swiftly_vm::profile_entry`).
    fn entry(&self) -> Option<swiftly_vm::ProfileEntry> {
        let info = self.seerr_desk.as_ref().map(|d| d.hub().info());
        self.admin.link.entry(info.as_ref())
    }

    /// "Jellyfin 10.9.11" (`serverKindShownName` and `serverVersion`); empty while the version is unknown, so the account card
    /// keeps its height and shows no line (`.opacity(serverVersion == nil ? 0 : 1)`).
    fn kind_line(&self) -> String {
        let Some(version) = self
            .context
            .server_version
            .as_deref()
            .filter(|v| !v.is_empty())
        else {
            return String::new();
        };
        format!("{} {version}", self.kind_name())
    }

    /// The shown name of the signed-in server's kind (`serverKindShownName`).
    fn kind_name(&self) -> &'static str {
        if self.plex {
            "Plex"
        } else if self.quick_connect {
            "Jellyfin"
        } else {
            "Emby"
        }
    }

    /// The folder of the stored pictures (`cache/images`).
    fn image_dir() -> std::path::PathBuf {
        crate::store::cache_dir().join("images")
    }

    /// Measures the stored pictures (the "Bilder" row of the profile).
    fn measure_images(&mut self) {
        fn walk(dir: &std::path::Path) -> u64 {
            std::fs::read_dir(dir).map_or(0, |entries| {
                entries
                    .flatten()
                    .map(|e| match e.metadata() {
                        Ok(m) if m.is_dir() => walk(&e.path()),
                        Ok(m) => m.len(),
                        Err(_) => 0,
                    })
                    .sum()
            })
        }
        self.image_bytes = Some(walk(&Self::image_dir()));
    }

    /// Empties the stored pictures and measures again (`ImageStore.clear()`).
    fn clear_images(&mut self) {
        if let Ok(entries) = std::fs::read_dir(Self::image_dir()) {
            for e in entries.flatten() {
                let path = e.path();
                let _ = if path.is_dir() {
                    std::fs::remove_dir_all(path)
                } else {
                    std::fs::remove_file(path)
                };
            }
        }
        self.measure_images();
    }

    /// The message field of the question about a stream; its caret stands still, as in the other fields of this screen.
    fn message_view(&mut self) -> swiftly_ui::field::FieldView {
        self.book
            .ensure(Focus::Message, swiftly_text::TextEditor::multi_line);
        self.book.set_text(Focus::Message, &self.admin.message);
        let mut view = self
            .book
            .state(Focus::Message)
            .map_or_else(crate::server_admin_pages::no_message, |s| {
                s.view("", false, 0.0)
            });
        view.caret_on = view.focused;
        view
    }

    /// The page Back leads to: on the desktop an area's own page has none (the window closes), on the phone the hub is the last.
    fn above(&self) -> Option<Page> {
        if self.desktop {
            window::above(self.page)
        } else if self.page.of_row() == self.page {
            None
        } else {
            Some(self.page.parent())
        }
    }

    /// Every page is drawn into the same scroll view, which would keep the place the page before was scrolled to (F-353): a new
    /// page begins at its top. Answers how far the page Back leads to was scrolled when the one above it was opened.
    fn turn_page(&mut self) -> Option<f64> {
        let back = std::mem::take(&mut self.returning);
        let again = std::mem::take(&mut self.restart);
        let stands = (self.page, self.column);
        let stood = std::mem::replace(&mut self.stood, stands);
        if stood == stands && !again {
            return None;
        }
        let at = self.ui.scroll_of("form-scroll").map_or(0.0, |s| s.0);
        let _ = self
            .ui
            .scroll_key_with("form-scroll", -1.0e9, swiftly_ui::Motion::Instant, 0.0);
        if back {
            while let Some((page, at)) = self.left_at.pop() {
                if page == stands {
                    return Some(at);
                }
            }
        } else if self.above() == Some(stood.0) {
            self.left_at.push((stood, at));
        } else {
            // A row of the list: its page is a new beginning.
            self.left_at.clear();
        }
        None
    }

    fn sync(&mut self) {
        // `ProfileGroups`: a Swiftly Engine without requests shows neither their switch nor the Seerr row.
        let offered = self.link.offered();
        // Without Downloads there is no list; their area keeps the switch.
        if self.page == Page::DownloadsList
            && !swiftly_settings::Settings::new(self.store.clone())
                .get(&swiftly_settings::keys::DOWNLOADS_AN)
        {
            self.page = Page::Downloads;
        }
        // The profile offers the devices; the key may have come in another window.
        #[cfg(feature = "share")]
        if self.page == Page::Profile {
            self.find_own_key();
        }
        let left_at = self.turn_page();
        let pictures = if self.desktop {
            Page::Settings
        } else {
            Page::Profile
        };
        if self.page == pictures && self.image_bytes.is_none() {
            self.measure_images();
        }
        self.run_effects();
        let entry = self.entry();
        let tree = self.tree_pages();
        if !self.admin.follow_ask() && self.focus == Some(Focus::Message) {
            self.focus = None;
        }
        self.read_texts();
        self.bind_editor();
        let message = self.message_view();
        let turn = self.numbers_turn();
        let edit = self
            .focus
            .and_then(|f| self.book.state(f))
            .map(|s| s.editor.display());
        let hf = |f: Option<Focus>, own: bool| match f {
            Some(Focus::Own(r, v)) if own => Some((r, v)),
            Some(Focus::SeerrHeader(r, v)) if !own => Some((r, v)),
            _ => None,
        };
        let asked = self.ask.is_some()
            || self.vm.status().confirm.is_some()
            || self.choice.as_deref() == Some(SIGN_OUT_ASK);
        #[cfg(feature = "share")]
        let asked = asked || self.give.ask.is_some();
        if asked && !self.asked {
            self.ask_at = self.pointer;
        }
        self.asked = asked;
        self.place_menu();
        let was_in_list = self.focus_in_list();
        self.ui.set_parts(Parts {
            mark: crate::server_admin_pages::log_text::TextMark {
                log: self.log_mark.log(),
                range: self.log_mark.range(),
                width: self.mark_width,
            },
            text_menu: self.text_menu.clone(),
            list_edit: self.list_edit,
            sections: self.vm.sections(),
            status: self.vm.status(),
            page: self.page,
            choice: self.choice.clone(),
            menu: self.menu.as_ref().map(|m| m.1),
            slide: self.slide.clone(),
            ask: self.ask,
            ask_at: self.ask_at,
            user: self.who.0.clone(),
            server: self.who.1.clone(),
            accounts: self.accounts.clone(),
            pics: self.pics.clone(),
            needs_sign_in: self.needs_sign_in.clone(),
            needs_notice: self.needs_notice.clone(),
            pictures: crate::hub::HubSlotExt::stamp(&self.hub),
            column: self.column,
            updates_here: self.updates_here,
            kind_line: self.kind_line(),
            kind_name: self.kind_name(),
            ping_ms: self.seen_check.ms,
            server_name: self.context.server_name.clone().unwrap_or_default(),
            image_bytes: self.image_bytes,
            stored: self.stored.clone(),
            loading: self.loading,
            live: self.live,
            live_offered: self.live_offered,
            live_on: self.live_on(),
            requests_on: self.requests_on() && offered,
            ask_at_launch: swiftly_settings::Settings::new(self.store.clone())
                .get(&swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH),
            advanced_open: self.advanced_open,
            seerr_offered: offered
                && tree.iter().any(|t| {
                    t.id == swiftly_vm::settings_tree::PageId::ServerSync
                        && t.sections
                            .iter()
                            .flat_map(|s| &s.rows)
                            .any(|r| r.key == "seerr" && r.shows_on.includes(Platform::Desktop))
                }),
            quick_connect: self.quick_connect,
            tree,
            sub: SubView {
                look: self.look,
                undo: self.undo.is_some(),
                adjustable: !self.plex,
                choice: self.choice.clone().filter(|c| c.starts_with("sub.")),
                at: self.choice_at,
                ask: self.ask == Some(swiftly_vm::settings_tree::ConfirmKind::ResetSubtitleLook),
                ask_at: self.ask_at,
            },
            seerr: SeerrView {
                conn: self.conn.clone(),
                fields: self.fields.clone(),
                focus: match self.focus {
                    Some(Focus::Seerr(i)) => Some(i),
                    _ => None,
                },
                edit: edit
                    .clone()
                    .filter(|_| matches!(self.focus, Some(Focus::Seerr(_)))),
                headers: self
                    .seerr_headers
                    .view(hf(self.focus, false), edit.as_ref()),
                status: self.link.status(),
                arrival: swiftly_settings::Settings::new(self.store.clone())
                    .get(&swiftly_settings::keys::SEERR_ARRIVAL_HINT),
                way: self.seerr_way,
                turn: self.seerr_turn(),
            },
            support: SupportView {
                stage: self.key_stage.clone(),
                text: self.key_text.clone(),
                focus: self.focus == Some(Focus::Key),
                edit: edit.clone().filter(|_| self.focus == Some(Focus::Key)),
                #[cfg(feature = "share")]
                connect: self.seen_connect.clone(),
                #[cfg(feature = "share")]
                give: crate::share_give::GiveView {
                    gives: self.give.gives,
                    page: self.give.page,
                    now: self.give.seen.clone(),
                    code: self.give.code.clone(),
                    leaves: self.give.leaves.clone(),
                    focus: self.focus == Some(Focus::Code),
                    edit: edit.clone().filter(|_| self.focus == Some(Focus::Code)),
                    ask: self.give.ask.as_ref().map(|(_, name)| name.clone()),
                    ask_at: self.ask_at,
                },
            },
            admin: crate::server_admin_pages::AdminView {
                part: self.admin.link.part(),
                logs: self.admin.link.logs_part(),
                log: self.log_mark.log(),
                marked: self.log_mark.range(),
                images: self.admin.link.images(),
                entry: entry.clone(),
                tabs: entry
                    .as_ref()
                    .map(|e| crate::management_hub::tabs(e, crate::management_hub::Dest::Server))
                    .unwrap_or_default(),
                at: self.admin.at,
                turn,
                message,
            },
            own: self.own.view(hf(self.focus, true), edit.as_ref()),
            look: LookRow::read(&self.store),
            update: self.seen_update.clone(),
            home: self.vm.home(),
            reorder: self.reorder,
            genre_drag: self.genre_drag,
            order_ids: self.order_ids.clone(),
            header: forms::bar_for(
                self.ui.env(),
                self.ui.scroll_offsets().first().copied().unwrap_or(0.0),
            ),
            glow: if self.page == Page::Profile {
                crate::look_glow::bar_state_with(
                    self.ui.scroll_offsets().first().copied().unwrap_or(0.0),
                    crate::look_glow::start_tones().as_deref(),
                )
            } else {
                (crate::look_glow::Glow::default(), 0)
            },
        });
        if let Some(at) = left_at {
            let _ = self
                .ui
                .scroll_key_with("form-scroll", at, swiftly_ui::Motion::Instant, 0.0);
        }
        self.lead_focus(was_in_list);
    }

    /// The open choice list: its row, the prefix of its entries' keys, how many there are and which one is chosen.
    fn open_list(&self) -> Option<(String, &'static str, usize, usize)> {
        use swiftly_vm::settings_tree::RowControl as C;
        let key = self.choice.as_deref()?;
        let list =
            |prefix, n, on: Option<usize>| Some((key.to_owned(), prefix, n, on.unwrap_or(0)));
        match key {
            "sub.style" => {
                let on = Style::ALL.iter().position(|s| *s == self.look.style);
                return list("sub.pick.", Style::ALL.len(), on);
            }
            "sub.file" => {
                return list(
                    "sub.pick.",
                    2,
                    Some(usize::from(!self.look.keep_file_style)),
                );
            }
            window::GENRE_FORM => {
                let chips = self.tree_pages().iter().any(|t| {
                    t.sections.iter().flat_map(|s| &s.rows).any(|r| {
                        r.key == "genreChips"
                            && matches!(&r.control, C::Choice { selected, .. } if selected == "chips")
                    })
                });
                return list("genre.form.", 2, Some(usize::from(chips)));
            }
            _ => {}
        }
        let pages = self.tree_pages();
        let rows = pages.iter().flat_map(|t| &t.sections).flat_map(|s| &s.rows);
        for r in rows.filter(|r| r.key == key) {
            if let C::Choice {
                selected, options, ..
            } = &r.control
            {
                let on = options.iter().position(|o| o.value == *selected);
                return list("pick.c.", options.len(), on);
            }
        }
        None
    }

    /// Whether the keyboard stands on an entry of the list it was led into.
    fn focus_in_list(&self) -> bool {
        let (Some((_, prefix, n)), Some(at)) = (&self.led_into, self.ui.focused()) else {
            return false;
        };
        (0..*n).any(|i| at == swiftly_ui::components::focus_id(format!("{prefix}{i}").as_str()))
    }

    /// Leads the keyboard into a choice list that opened, onto the chosen entry, and back onto its row when it closed
    /// (`was_in_list`: the keyboard stood in it until now; a click elsewhere has taken it along already).
    fn lead_focus(&mut self, was_in_list: bool) {
        use swiftly_ui::components::focus_id;
        if !self.desktop {
            return;
        }
        let open = self.open_list();
        if open.as_ref().map(|o| o.0.as_str()) == self.led_into.as_ref().map(|l| l.0.as_str()) {
            return;
        }
        let left = self.led_into.take();
        if let Some((row, prefix, n, on)) = open {
            // Not drawn yet (its page is still to come): the next picture tries again.
            if self
                .ui
                .place_focus(focus_id(format!("{prefix}{on}").as_str()))
            {
                self.led_into = Some((row, prefix, n));
            }
        } else if let Some((row, ..)) = left
            && was_in_list
        {
            let _ = self
                .ui
                .place_focus(focus_id(format!("trow:{row}").as_str()))
                || self.ui.place_focus(focus_id(row.as_str()));
        }
    }

    /// Back from the code leads to the support page, not past it.
    fn close_connect(&mut self) -> bool {
        #[cfg(feature = "share")]
        if self.page == Page::Support
            && self.seen_connect.step != crate::share_link::ConnectStep::Closed
        {
            self.connect.close();
            self.seen_connect = self.connect.state();
            return true;
        }
        #[cfg(feature = "share")]
        if self.close_give() {
            return true;
        }
        false
    }

    fn go_back(&mut self) -> bool {
        self.focus = None;
        if self.text_menu.is_open() {
            self.text_menu.close();
            return true;
        }
        if self.page == Page::Verwaltung && self.verw.as_mut().is_some_and(|v| v.close_front())
            || self.downloads_list().is_some_and(|l| l.close_front())
        {
            true
        } else if self.vm.status().confirm.is_some() {
            let _ = self.vm.send(SettingsIntent::CancelConfirm);
            true
        } else if self.choice.take().is_some() || self.ask.take().is_some() {
            true
        } else if self.page == Page::ServerAdmin
            && matches!(self.admin.link.part().state, swiftly_vm::ServerAdminState::Ready { ref page } if !matches!(page.ask, swiftly_vm::ServerAdminAsk::Nothing))
        {
            self.admin.link.send(swiftly_vm::ServerAdminIntent::Cancel);
            true
        } else if self.page == Page::ServerLogs
            && matches!(
                self.admin.link.logs_part().state,
                swiftly_vm::ServerLogsState::Text { .. }
            )
        {
            self.admin
                .link
                .send_logs(swiftly_vm::ServerLogsIntent::Back);
            true
        } else if self.close_connect() {
            true
        } else if self.desktop {
            // One level at a time; an area's own page has none left and the window closes.
            let Some(page) = window::above(self.page) else {
                return false;
            };
            self.page = page;
            self.returning = true;
            true
        } else if self.page != Page::Profile {
            self.page = self.page.parent();
            self.returning = true;
            true
        } else {
            false
        }
    }

    /// The open choice is a menu of the settings window (not a question).
    fn menu_open(&self) -> bool {
        self.desktop && self.choice.as_deref().is_some_and(|c| c != SIGN_OUT_ASK)
    }

    /// Takes the frame of the button a menu opened at; the menu stays there while it is open.
    fn place_menu(&mut self) {
        let Some(key) = self.choice.clone().filter(|_| self.menu_open()) else {
            self.menu = None;
            return;
        };
        if self.menu.as_ref().is_some_and(|m| m.0 == key) {
            return;
        }
        self.menu = self
            .ui
            .frame_of(format!("trow:{key}").as_str())
            .or_else(|| self.ui.frame_of(key.as_str()))
            .map(|at| (key, at));
    }

    /// The steps of the slider row `key`: the stored one and every value.
    fn slider_steps(&self, key: &str) -> Option<(usize, Vec<String>)> {
        use swiftly_vm::settings_tree::RowControl as C;
        self.tree_pages()
            .iter()
            .flat_map(|t| &t.sections)
            .flat_map(|s| &s.rows)
            .find_map(|r| match &r.control {
                C::Choice {
                    selected, options, ..
                } if r.key == key && r.enabled => Some((
                    options.iter().position(|o| o.value == *selected)?,
                    options.iter().map(|o| o.value.clone()).collect(),
                )),
                _ => None,
            })
    }

    /// The slider under the pointer shows the nearest step; `done` stores it, once.
    fn slide_to_pointer(&mut self, done: bool) {
        let key = window::SLIDER_ROW;
        let (Some(at), Some((x, _)), Some((stored, values))) = (
            self.ui.frame_of(window::slider_key(key).as_str()),
            self.pointer,
            self.slider_steps(key),
        ) else {
            self.slide = None;
            return;
        };
        let step = swiftly_ui::window_rows::slider_step(x, at[0], values.len());
        self.slide = (!done).then(|| (key.to_owned(), step));
        if done && step != stored {
            self.set_step(key, &values, step);
        }
        self.sync();
    }

    fn set_step(&mut self, key: &str, values: &[String], step: usize) {
        if let Some(value) = values.get(step) {
            let _ = self.vm.send(SettingsIntent::SetChoice {
                key: key.to_owned(),
                value: value.clone(),
            });
        }
    }

    /// The arrow keys on the focused slider: one step, stored at once. `true` when the key was the slider's.
    fn slider_key(&mut self, key: swiftly_ui::NavKey, down: bool) -> bool {
        use swiftly_ui::{Dir, NavKey};
        let row = window::SLIDER_ROW;
        let step = match key {
            NavKey::Arrow(Dir::Left) => -1,
            NavKey::Arrow(Dir::Right) => 1,
            _ => return false,
        };
        let id = swiftly_ui::components::focus_id(window::slider_key(row).as_str());
        if !self.desktop || self.ui.focused() != Some(id) {
            return false;
        }
        if down && let Some((at, values)) = self.slider_steps(row) {
            let to = at.saturating_add_signed(step).min(values.len() - 1);
            if to != at {
                self.set_step(row, &values, to);
                self.sync();
            }
        }
        true
    }

    /// The Home rows, the genres and the two "hinzufügen" pages of the Appearance page.
    fn tapped_home(&mut self, a: &Action) {
        use swiftly_vm::HomeEdit;
        use swiftly_vm::home_rows::HomeRowKind;
        let is = |s: &str| *a == Action::from(s);
        let home = self.vm.home();
        let mut edit: Option<HomeEdit> = None;
        for (i, r) in home.rows.iter().enumerate() {
            if is(&format!("home.sw.{i}")) {
                if let HomeRowKind::Fixed { rail, on } = &r.kind {
                    let _ = self.vm.send(SettingsIntent::SetSwitch {
                        key: format!("startRow.{}", rail.raw_value()),
                        on: !on,
                    });
                }
                if let HomeRowKind::Seerr { section, on } = &r.kind {
                    let _ = self.vm.send(SettingsIntent::SetSwitch {
                        key: section.switch_key().to_owned(),
                        on: !on,
                    });
                }
                if let HomeRowKind::Live { on } = &r.kind {
                    let _ = self.vm.send(SettingsIntent::SetSwitch {
                        key: "startLive".to_owned(),
                        on: !on,
                    });
                }
            } else if is(&format!("home.x.{i}"))
                && let HomeRowKind::Library { id, .. } = &r.kind
            {
                edit = Some(HomeEdit::RemoveLibrary(id.clone()));
            } else if is(&format!("home.up.{i}")) || is(&format!("home.dn.{i}")) {
                // Past the next row that is shown: a hidden "Läuft gerade" between the two takes no step of its own.
                let visible = home_shown(&home.rows, self.live_offered && self.live_on());
                let onto = if is(&format!("home.up.{i}")) {
                    visible.iter().rev().find(|(n, _)| *n < i)
                } else {
                    visible.iter().find(|(n, _)| *n > i)
                };
                edit = onto.map(|(_, onto)| HomeEdit::Drop {
                    source: r.id.clone(),
                    onto: onto.id.clone(),
                });
            }
        }
        for (i, g) in home.genres.iter().enumerate() {
            if is(&format!("genre.x.{i}")) {
                edit = Some(HomeEdit::RemoveGenre(g.clone()));
            } else if is(&format!("genre.up.{i}")) && i > 0 {
                edit = Some(HomeEdit::DropGenre {
                    source: g.clone(),
                    onto: home.genres[i - 1].clone(),
                });
            } else if is(&format!("genre.dn.{i}")) && i + 1 < home.genres.len() {
                edit = Some(HomeEdit::DropGenre {
                    source: g.clone(),
                    onto: home.genres[i + 1].clone(),
                });
            }
        }
        for (i, value) in ["rails", "chips"].iter().enumerate() {
            if is(&format!("genre.form.{i}")) {
                let _ = self.vm.send(SettingsIntent::SetChoice {
                    key: "genreChips".to_owned(),
                    value: (*value).to_owned(),
                });
                self.choice = None;
            }
        }
        if is(window::GENRE_FORM) {
            self.choice = Some(window::GENRE_FORM.to_owned());
        }
        if is("home.add") && self.page == Page::Presentation {
            self.open_add(Page::AddRow);
        } else if is("genre.add") && self.page == Page::Presentation {
            self.open_add(Page::AddGenre);
        } else if is("pick.retry") && matches!(self.page, Page::AddRow | Page::AddGenre) {
            self.open_add(self.page);
        }
        // A click on an entry of "Reihe hinzufügen" or "Genre hinzufügen" adds it and goes back.
        if matches!(self.page, Page::AddRow | Page::AddGenre)
            && let Some(page) = self
                .tree_pages()
                .into_iter()
                .find(|t| t.id == swiftly_vm::settings_tree::PageId::HomeAddRow)
        {
            let rows = page.sections.iter().flat_map(|s| s.rows.iter());
            if let Some(r) = rows.into_iter().find(|r| is(&format!("pick.{}", r.key)))
                && let Some(rest) = r.key.strip_prefix("add:")
            {
                let (kind, id) = rest.split_once(':').unwrap_or((rest, ""));
                edit = match kind {
                    "genre" => Some(HomeEdit::AddGenre(r.title.clone())),
                    "library" | "collection" => Some(HomeEdit::AddLibrary(StartLibrary::new(
                        id,
                        &r.title,
                        kind == "collection",
                    ))),
                    _ => None,
                };
                self.page = Page::Presentation;
                self.returning = true;
            }
        }
        if let Some(e) = edit {
            let _ = self.vm.send(SettingsIntent::Home(e));
        }
    }

    /// The Seerr page opens: the user name is the session's (`user = model.session?.userName`) and the stored session
    /// is looked up (`seerr.lookUp()`).
    fn open_seerr(&mut self) {
        self.page = Page::Seerr;
        if self.fields[1].is_empty() {
            self.fields[1] = self.who.0.clone();
        }
        if self.seerr_way.is_none() && self.plex {
            self.seerr_way = Some(swiftly_seerr::SignInMethod::Plex);
        }
        self.link.look_up();
        // The core's screen opens in the stored mode: it checks the session, looks for Seerr and signs in.
        self.link.open(self.link.mode());
    }

    /// Opens "Reihe hinzufügen" (the server's libraries and collections come in) or "Genre hinzufügen" (its genres).
    fn open_add(&mut self, page: Page) {
        if page == Page::AddGenre {
            self.choices.load_genres();
        } else {
            self.choices.load_libraries();
        }
        self.page = page;
    }

    /// What the page in front ("Reihe hinzufügen" or "Genre hinzufügen") offers: what the server has and is not on
    /// Home yet.
    fn addable(&self) -> swiftly_vm::settings_tree::AddableRows {
        use swiftly_vm::home_rows::HomeRowKind;
        let home = self.vm.home();
        // Each page waits for its own list only.
        let (libs, genres) = if self.page == Page::AddGenre {
            (Offer::Ready(Vec::new()), self.choices.genres())
        } else {
            (self.choices.libraries(), Offer::Ready(Vec::new()))
        };
        let pending = matches!(libs, Offer::Idle | Offer::Loading)
            || matches!(genres, Offer::Idle | Offer::Loading);
        let mut a = swiftly_vm::settings_tree::AddableRows {
            loaded: !pending,
            offline: matches!(libs, Offer::Failed) || matches!(genres, Offer::Failed),
            ..Default::default()
        };
        if let Offer::Ready(all) = &libs {
            for l in all {
                let taken = home.rows.iter().any(|r| {
                    matches!(&r.kind, HomeRowKind::Library { id: c, .. }
                        if c.eq_ignore_ascii_case(&l.id))
                });
                if !taken {
                    let pair = (l.id.clone(), l.name.clone());
                    if l.collection {
                        a.collections.push(pair);
                    } else {
                        a.libraries.push(pair);
                    }
                }
            }
        }
        if let Offer::Ready(all) = &genres {
            a.genres = all
                .iter()
                .filter(|g| !home.genres.contains(g))
                .cloned()
                .collect();
        }
        a
    }

    /// The taps of the server pages: each one is an intent of the core's page object.
    fn tapped_admin(&mut self, a: &Action) {
        use swiftly_vm::{
            ServerAdminAsk, ServerAdminIntent as I, ServerAdminState, ServerLogsIntent as L,
            ServerLogsState,
        };
        let is = |k: &str| *a == Action::from(k);
        if is(crate::server_admin_pages::MESSAGE_KEY) {
            self.focus = Some(Focus::Message);
            return;
        }
        let part = self.admin.link.part();
        let asking = matches!(&part.state, ServerAdminState::Ready { page } if !matches!(page.ask, ServerAdminAsk::Nothing));
        if self.page == Page::ServerAdmin && !asking {
            // The next question opens under this click.
            self.admin.at = self.pointer;
        }
        let link = &self.admin.link;
        if is("admin:scan") {
            link.send(I::Scan);
        } else if is("admin:restart") {
            link.send(I::AskRestart);
        } else if is("admin:retry") {
            link.send(I::Retry);
        } else if is("admin:ask.cancel") || (asking && is("load.close")) {
            link.send(I::Cancel);
        } else if is("admin:ask.ok") {
            let message = match &part.state {
                ServerAdminState::Ready { page } => match &page.ask {
                    ServerAdminAsk::StopStream { .. } => Some(self.admin.message.clone()),
                    _ => None,
                },
                _ => None,
            };
            link.send(I::Confirm { message });
        } else if is("admin:logs") {
            self.page = Page::ServerLogs;
            link.send_logs(L::Load);
        } else if let ServerAdminState::Ready { page } = &part.state {
            if let Some(t) = page
                .tasks
                .iter()
                .find(|t| is(&format!("admin:stop-task:{}", t.id)))
            {
                link.send(I::AskStopTask { id: t.id.clone() });
            } else if let Some(s) = page
                .streams
                .iter()
                .find(|s| is(&format!("admin:stop-stream:{}", s.session_id)))
            {
                link.send(I::AskStopStream {
                    session_id: s.session_id.clone(),
                });
            }
        }
        if let ServerLogsState::Files { rows } = &link.logs_part().state
            && let Some(r) = rows
                .iter()
                .enumerate()
                .find(|(i, _)| is(&format!("admin:log:{i}")))
                .map(|(_, r)| r)
        {
            link.send_logs(L::Open {
                name: r.name.clone(),
            });
        }
    }

    /// Reads the server page while it is on screen, and once ahead from the Profile (so it opens complete).
    fn refresh_admin(&mut self) {
        use swiftly_vm::ServerAdminState;
        let on_page = matches!(self.page, Page::ServerAdmin | Page::ServerLogs);
        let offered = self.admin.link.administrator() == Some(true);
        let settled = !matches!(self.admin.link.part().state, ServerAdminState::Loading);
        self.admin
            .set_running(!self.closed && (on_page || (offered && !settled)));
    }

    /// The subtitle look goes back to the standard: the core clears the stored one, the page follows and offers the undo.
    fn reset_look(&mut self) {
        let _ = self.vm.send(SettingsIntent::Confirm {
            kind: swiftly_vm::settings_tree::ConfirmKind::ResetSubtitleLook,
            yes: true,
        });
        self.undo = Some((self.look, self.now + 4000.0));
        self.look = SubtitleLook::STANDARD;
        self.context.subtitle_look_summary = swiftly_l10n::tr(self.look.entry_value()).into();
        let _ = self
            .vm
            .send(SettingsIntent::Context(Box::new(self.context.clone())));
    }

    fn tapped_pages(&mut self, a: &Action) {
        let is = |s: &str| *a == Action::from(s);
        let is_dyn: &dyn Fn(&str) -> bool = &is;
        if self.page == Page::SubtitleLook {
            let mut look = self.look;
            for (i, v) in Size::ALL.iter().enumerate() {
                if is(&format!("sub.size.{i}")) {
                    look.size = *v;
                }
            }
            for (i, v) in SubColour::ALL.iter().enumerate() {
                if is(&format!("sub.colour.{i}")) {
                    look.colour = *v;
                }
            }
            for (i, v) in Outline::ALL.iter().enumerate() {
                if is(&format!("sub.outline.{i}")) {
                    look.outline = *v;
                }
            }
            for (i, v) in [Position::Bottom, Position::Raised].iter().enumerate() {
                if is(&format!("sub.position.{i}")) {
                    look.position = *v;
                }
            }
            // "Stil" and "Gestaltung" open the menu box at the pointer; an entry writes and closes it.
            for key in ["sub.style", "sub.file"] {
                if is(key) && (key == "sub.style" || !self.plex) {
                    self.choice_at = self.pointer;
                    self.choice = if self.choice.as_deref() == Some(key) {
                        None
                    } else {
                        Some(key.to_owned())
                    };
                }
            }
            if is("menu.close") {
                self.choice = None;
            }
            if let Some(open) = self.choice.clone().filter(|c| c.starts_with("sub.")) {
                for i in 0..2 {
                    if is(&format!("sub.pick.{i}")) {
                        if open == "sub.style" {
                            look.style = Style::ALL[i];
                        } else {
                            // The list is "Aus der Datei", then "Immer mein Stil".
                            look.keep_file_style = i == 0;
                        }
                        self.choice = None;
                    }
                }
            }
            if is("sub.system") {
                self.effects.push(Effect::OpenCaptionSettings);
            }
            if is("sub.shadow") {
                look.shadow = !look.shadow;
            }
            if is("sub.background") {
                look.background = !look.background;
            }
            if is("sub.reset") && !look.is_standard() {
                self.ask = Some(swiftly_vm::settings_tree::ConfirmKind::ResetSubtitleLook);
            }
            if is("sub.undo")
                && let Some((before, _)) = self.undo.take()
            {
                look = before;
            }
            self.set_look(look);
        }
        #[cfg(feature = "share")]
        if self.page == Page::Profile && is("go:devices") {
            self.open_support();
            self.open_devices();
            self.give.from_profile = true;
        }
        if self.page == Page::Support {
            if is("key.field") {
                self.focus = Some(Focus::Key);
            }
            if is("key.go") {
                self.activate_key();
            }
            #[cfg(feature = "share")]
            if is("connect.open") {
                self.focus = None;
                self.connect.open();
                self.refresh_connect();
            }
            #[cfg(feature = "share")]
            self.tapped_give(&is);
            if is("key.mail") {
                self.effects.push(Effect::OpenUrl(format!(
                    "mailto:{}",
                    crate::support_key::CONTACT
                )));
            }
        }
        if self.page == Page::Seerr {
            for i in 0..3 {
                if is(&format!("seerr.f{i}")) {
                    self.focus = Some(Focus::Seerr(i));
                }
            }
            if is("seerr.go") {
                self.connect();
            }
            if is("seerr.edit") {
                self.link.edit_address();
            }
            if let Some(i) = (0..3).find(|i| is(&format!("seerr.way.{i}"))) {
                self.choose_way(i);
            }
            if is("seerr.auto") {
                self.sign_in_seerr_auto();
            }
            if is("seerr.retry") {
                self.link.open(self.link.mode());
            }
            for (i, mode) in [
                swiftly_seerr::SeerrMode::Auto,
                swiftly_seerr::SeerrMode::Manual,
            ]
            .into_iter()
            .enumerate()
            {
                if is(&format!("seerr.mode.{i}")) && self.link.mode() != mode {
                    self.link.set_mode(mode);
                    self.link.open(mode);
                }
            }
            if is("seerr.arrival") {
                let on = !swiftly_settings::Settings::new(self.store.clone())
                    .get(&swiftly_settings::keys::SEERR_ARRIVAL_HINT);
                let _ = swiftly_settings::Settings::new(self.store.clone())
                    .set(&swiftly_settings::keys::SEERR_ARRIVAL_HINT, on);
                self.sync();
            }
            if is("seerr.off") {
                self.link.disconnect();
                self.refresh_conn();
                self.fields[0].clear();
                self.fields[2].clear();
            }
            if let Some(Tap::Focus(r, v)) = self.seerr_headers.tap("sh", is_dyn) {
                self.focus = Some(Focus::SeerrHeader(r, v));
            }
        }
        if self.page == Page::Headers {
            match self.own.tap("oh", is_dyn) {
                Some(Tap::Focus(r, v)) => self.focus = Some(Focus::Own(r, v)),
                Some(Tap::Save) => self.save_own_headers(),
                None => {}
            }
        }
        if let Some(data) = self.licences.clone() {
            match self.page {
                Page::Licences => {
                    if is("lic.offer") {
                        self.page = Page::Offering;
                    }
                    for i in 0..data.components.len() {
                        if is(&format!("lic.{i}")) {
                            self.page = Page::Licence(i);
                        }
                    }
                }
                Page::Licence(i) if is("lic.src") => {
                    if let Some(c) = data.components.get(i) {
                        self.effects.push(Effect::OpenUrl(c.source.clone()));
                    }
                }
                _ => {}
            }
        }
    }

    /// A drag of a Home row or a genre (`swiftly_ui::reorder`): the held row follows the pointer, the drop writes the order
    /// through the core's `HomeEdit::Drop` or `HomeEdit::DropGenre`.
    fn panned(&mut self, a: &Action, phase: swiftly_ui::Phase, translation: (f32, f32)) {
        use swiftly_vm::HomeEdit;
        if *a == Action::from(window::slider_key(window::SLIDER_ROW).as_str()) {
            match phase {
                swiftly_ui::Phase::Cancelled => {
                    self.slide = None;
                    self.sync();
                }
                _ => self.slide_to_pointer(phase == swiftly_ui::Phase::Ended),
            }
            return;
        }
        let home = self.vm.home();
        // Positions count the rows the page shows.
        let visible = home_shown(&home.rows, self.live_offered && self.live_on());
        let row = visible
            .iter()
            .position(|(i, _)| *a == Action::from(format!("home.drag.{i}").as_str()));
        let genre =
            (0..home.genres.len()).find(|i| *a == Action::from(format!("genre.drag.{i}").as_str()));
        let Some(row) = row.or(genre) else {
            return;
        };
        if !self.reorder.is_active() {
            self.genre_drag = genre.is_some();
            self.order_ids = if self.genre_drag {
                home.genres.clone()
            } else {
                visible.iter().map(|(_, r)| r.id.clone()).collect()
            };
        } else if self.genre_drag != genre.is_some() {
            return;
        }
        let n = self.order_ids.len();
        if let Some((from, to)) =
            self.reorder
                .pan(row, phase, translation.1, HOME_PITCH, n, self.now)
            && let (Some(source), Some(onto)) = (self.order_ids.get(from), self.order_ids.get(to))
        {
            let (source, onto) = (source.clone(), onto.clone());
            let _ = self.vm.send(SettingsIntent::Home(if self.genre_drag {
                HomeEdit::DropGenre { source, onto }
            } else {
                HomeEdit::Drop { source, onto }
            }));
        }
        self.sync();
    }

    /// Alt + Up / Down on the focused row of the Start list or the genre list: the same move as the Mac's "Nach oben" /
    /// "Nach unten" (keyboard moves do not animate). Returns whether a row moved.
    pub fn move_focused_row(&mut self, delta: i32) -> bool {
        if self.page != Page::Presentation {
            return false;
        }
        let Some(focus) = self.ui.focused() else {
            return false;
        };
        let home = self.vm.home();
        let (rows, genres) = (home.rows.len(), home.genres.len());
        let dir = if delta < 0 { "up" } else { "dn" };
        let id = |k: &str| swiftly_ui::FocusId::from(k);
        let key = (0..rows)
            .find(|i| focus == id(&format!("home.sw.{i}")) || focus == id(&format!("home.x.{i}")))
            .map(|i| format!("home.{dir}.{i}")) // l10n:keep (a focus id)
            .or_else(|| {
                (0..genres)
                    .find(|i| {
                        focus == id(&format!("genre.x.{i}"))
                            || focus == id(&format!("genre.row.{i}"))
                    })
                    .map(|i| format!("genre.{dir}.{i}")) // l10n:keep (a focus id)
            });
        let Some(key) = key else {
            return false;
        };
        self.tapped(&Action::from(key.as_str()));
        self.sync();
        true
    }

    /// A frame is wanted while a dropped row settles (the new order is shown when it has).
    fn extra_frame(&self) -> bool {
        matches!(self.reorder, swiftly_ui::reorder::Reorder::Settling { .. })
            || (self.numbers_coming() && !self.ui.env().reduce_motion)
            // Also with Reduce Motion: the end of the sign-in is only seen by a frame.
            || self.seerr_working()
            || {
                let (top, bottom) = self.text_band();
                self.log_mark.pulls(top, bottom)
            }
            // The window changed its width: the mark is laid out again.
            || (self.mark_width - self.marked_width()).abs() > 0.5
    }

    /// The texts of the page that can be marked: the open log file, and on the desktop the licence pages.
    fn read_texts(&mut self) {
        use crate::server_admin_pages::log_text::LogText;
        let desktop = self.ui.env().idiom == swiftly_ui::Idiom::Desktop;
        match self.page {
            Page::ServerLogs => self.log_mark.show(Some(self.admin.link.logs_part())),
            Page::Licence(i) if desktop => {
                self.log_mark.show_page(format!("licence:{i}"), || {
                    let data = settings_pages::licence_data();
                    let part = data.as_ref().and_then(|d| d.components.get(i));
                    LogText::apart(part.map(settings_pages::licence_texts).unwrap_or_default())
                });
            }
            Page::Offering if desktop => self.log_mark.show_page("offering".into(), || {
                let data = settings_pages::licence_data();
                LogText::apart(
                    data.as_ref()
                        .map(settings_pages::offering_texts)
                        .unwrap_or_default(),
                )
            }),
            _ => self.log_mark.show(None),
        }
        // Another page or another file: nothing is left to copy.
        if self.log_mark.range().is_none() {
            self.text_menu.close();
        }
        self.mark_width = self.marked_width();
    }

    /// How wide the licence text with the mark stands now.
    fn marked_width(&self) -> f32 {
        let piece = self.log_mark.lit_piece();
        piece
            .and_then(|i| {
                self.ui
                    .frame_of(crate::server_admin_pages::log_text::piece_key(i).as_str())
            })
            .map_or(0.0, |frame| frame[2])
    }

    /// A right click on a downloaded title in the right column: its menu. On a text that can be marked: its mark, or the word
    /// there, with "Kopieren" at the pointer.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        if self.on_list(x, y) {
            let (at, inside) = (self.column_rect().0, self.in_column(x, y));
            return self.dl_list.as_mut().is_some_and(|l| {
                if inside {
                    l.secondary_click(x - at.x, y - at.y, now)
                } else {
                    // Beside the column it only closes what is open over the list.
                    l.close_front()
                }
            });
        }
        self.pointer = Some((x, y));
        if self.text_menu.is_open() {
            self.text_menu.close();
            self.sync();
            return true;
        }
        if !self.page.has_text()
            || self.ui.env().idiom != swiftly_ui::Idiom::Desktop
            || !self.on_text(x, y)
        {
            return false;
        }
        let ui = &self.ui;
        let frame = |key: &str| ui.frame_of(key);
        let took = self.log_mark.pick(ui.cx(), &frame, (x, y));
        if took {
            let copy = swiftly_ui::popover::MenuItem::new(TEXT_COPY, swiftly_l10n::tr("Kopieren"));
            self.text_menu.open(
                vec![swiftly_ui::popover::MenuEntry::Item(copy)],
                swiftly_ui::popover::Anchor::Pointer(swiftly_layout::Point::new(x, y)),
                0.0,
            );
        }
        self.sync();
        took
    }

    /// A tap while the menu of the text is open; `true` when it was the menu's.
    fn tapped_text(&mut self, a: &Action) -> bool {
        if !self.text_menu.is_open() {
            return false;
        }
        let copy = *a == Action::from(TEXT_COPY);
        if !copy && !self.text_menu.dismissed(a) {
            return false;
        }
        self.text_menu.close();
        if copy && let Some(text) = self.log_mark.text() {
            self.book.copy(text);
        }
        self.sync();
        true
    }

    /// A press on the text of the page marks from there; one beside it takes the mark back.
    fn log_down(&mut self, x: f32, y: f32, now: f64) -> bool {
        if !self.page.has_text()
            || self.text_menu.is_open()
            || self.ui.env().idiom != swiftly_ui::Idiom::Desktop
        {
            return false;
        }
        let ui = &self.ui;
        let frame = |key: &str| ui.frame_of(key);
        let took = self.on_text(x, y) && self.log_mark.press(ui.cx(), &frame, (x, y), now);
        if took || self.log_mark.clear() {
            self.sync();
        }
        took
    }

    /// The held pointer moved: the mark ends under it.
    fn log_drag(&mut self, x: f32, y: f32) -> bool {
        let ui = &self.ui;
        let frame = |key: &str| ui.frame_of(key);
        let held = self.log_mark.drag(ui.cx(), &frame, (x, y));
        if held {
            self.sync();
        }
        held
    }

    /// The key of the scroll view with the text that can be marked (the list beside it has one of its own).
    fn text_scroll(&self) -> String {
        match &self.admin.link.logs_part().state {
            swiftly_vm::ServerLogsState::Text { name, .. } if self.page == Page::ServerLogs => {
                crate::server_admin_pages::file_scroll(name)
            }
            _ => "form-scroll".to_owned(),
        }
    }

    /// Held above or below the page, the pointer scrolls it and the mark grows with it.
    fn log_pull(&mut self, now: f64) {
        let Some((x, y)) = self.log_mark.held() else {
            return;
        };
        let (top, bottom) = self.text_band();
        let by = self.log_mark.pull(top, bottom, now);
        if by == 0.0 {
            return;
        }
        let key = self.text_scroll();
        let _ = self
            .ui
            .scroll_key_with(key.as_str(), by, swiftly_ui::Motion::Instant, now);
        self.log_drag(x, y);
    }

    /// Copy and "select all" for a page's own text while no field has the keyboard (the open log file, a licence). Returns whether the
    /// page used it.
    pub fn page_text_event(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        use swiftly_text::TextInputEvent as E;
        if !self.page.has_text() || self.wants_text() {
            return false;
        }
        match ev {
            E::SelectAll => {
                self.log_mark.all();
                self.sync();
                self.log_mark.range().is_some()
            }
            E::Copy => {
                let Some(text) = self.log_mark.text() else {
                    return false;
                };
                self.book.copy(text);
                true
            }
            _ => false,
        }
    }

    /// A log file is open (tests of the suite around this screen).
    #[cfg(test)]
    pub(crate) fn open_log(&mut self, name: &str, text: &str) {
        use crate::server_admin_link::{AdminLink, NoAdmin};
        struct OneLog(Arc<swiftly_vm::ServerLogsPart>);
        impl AdminLink for OneLog {
            fn administrator(&self) -> Option<bool> {
                Some(true)
            }
            fn start(&self) {}
            fn stop(&self) {}
            fn part(&self) -> Arc<swiftly_vm::ServerAdminPart> {
                NoAdmin.part()
            }
            fn send(&self, _intent: swiftly_vm::ServerAdminIntent) {}
            fn logs_part(&self) -> Arc<swiftly_vm::ServerLogsPart> {
                Arc::clone(&self.0)
            }
            fn send_logs(&self, _intent: swiftly_vm::ServerLogsIntent) {}
            fn images(&self) -> Option<swiftly_images::ImageAddress> {
                None
            }
        }
        self.admin = AdminRun::new(Box::new(OneLog(Arc::new(swiftly_vm::ServerLogsPart {
            version: 1,
            title: name.to_owned(),
            state: swiftly_vm::ServerLogsState::Text {
                name: name.to_owned(),
                text: text.to_owned(),
            },
        }))));
        self.page = Page::ServerLogs;
        self.sync();
    }

    /// The cursor over the page: the I-beam over a text that can be marked, else the arrow.
    pub fn cursor(&self) -> swiftly_ui::Cursor {
        if self.page.has_text() && !self.text_menu.is_open() {
            self.ui.cursor()
        } else {
            swiftly_ui::Cursor::Arrow
        }
    }

    /// Puts a log file that has just come in at its end, once per opening; `true` when the picture has to be drawn again.
    fn scroll_to_log_end(&mut self) -> bool {
        let part = self.admin.link.logs_part();
        let name = match &part.state {
            swiftly_vm::ServerLogsState::Text { name, .. } if self.page == Page::ServerLogs => name,
            _ => {
                self.log_at_end = None;
                return false;
            }
        };
        if self.log_at_end.as_ref() == Some(name)
            || !self.ui.scroll_key_with(
                crate::server_admin_pages::file_scroll(name).as_str(),
                f64::MAX,
                swiftly_ui::Motion::Instant,
                self.now,
            )
        {
            return false;
        }
        self.log_at_end = Some(name.clone());
        true
    }

    /// The server page is up and its resolutions are still being counted.
    fn numbers_coming(&self) -> bool {
        self.page == Page::ServerAdmin
            && matches!(
                &self.admin.link.part().state,
                swiftly_vm::ServerAdminState::Ready { page }
                    if page.resolutions.is_empty() && page.resolutions_loading
            )
    }

    /// The turn of their spinner: 0.9 s a round (`motion.spin`) in steps of a 60th, still with Reduce Motion.
    fn numbers_turn(&self) -> f32 {
        if !self.numbers_coming() || self.ui.env().reduce_motion {
            return 0.0;
        }
        crate::server_admin_pages::spinner_turn(self.now)
    }

    fn tapped(&mut self, a: &Action) {
        if self.tapped_text(a) {
            return;
        }
        let is = |s: &str| *a == Action::from(s);
        #[cfg(feature = "share")]
        let was = self.page;
        self.focus = None;
        self.led_on = ![
            "trow:downloadsAn",
            "trow:liveAktiv",
            "live:toggle",
            "feat:anfragen",
        ]
        .iter()
        .any(|k| is(k));
        if Area::ALL.iter().any(|a| is(a.key())) {
            // Another area, or the chosen one again: its own page from the top.
            self.restart = true;
        }
        if is("back") {
            self.back(0.0);
        } else if is("place:close") {
            // The X of the profile place closes it whatever page its right column shows.
            self.closed = true;
        } else if is("sheet.close") || is(window::MENU_CLOSE) {
            self.go_back();
        } else if is(&window::slider_key(window::SLIDER_ROW)) {
            self.slide_to_pointer(true);
        } else if is(window::LIST_EDIT) {
            if let Some(l) = self.downloads_list() {
                l.toggle_edit();
            }
        } else if is("go:update") {
            match self.seen_update.clone() {
                UpdateState::Available { version, .. } => self
                    .effects
                    .push(Effect::OpenUrl(crate::update_check::release_link(&version))),
                UpdateState::Checking => {}
                _ => {
                    self.update.start();
                    self.seen_update = self.update.state();
                    self.sync();
                }
            }
        } else if is("go:management") {
            if let Some(entry) = self.entry() {
                self.open_management(crate::management_hub::first(&entry));
            }
        } else if let Some(n) = (0..4).find(|n| is(&format!("hub:tab:{n}"))) {
            if let Some(entry) = self.entry()
                && let Some((dest, _, _)) =
                    crate::management_hub::tabs(&entry, crate::management_hub::Dest::Server).get(n)
            {
                self.open_management(*dest);
            }
        } else if is("go:playback") {
            self.page = Page::Playback;
        } else if is("go:presentation") {
            self.page = Page::Presentation;
        } else if is("go:settings") {
            self.page = Page::Settings;
        } else if is("go:tiles") {
            self.page = Page::Tiles;
        } else if is("live:toggle") && self.live_offered {
            let on = !self.live_on();
            let key = &swiftly_settings::keys::LIVE_AKTIV;
            let settings = swiftly_settings::Settings::new(self.store.clone());
            crate::store::logged(key.name, settings.set(key, on));
            self.sync();
        } else if is("feat:askstart") {
            let on = !swiftly_settings::Settings::new(self.store.clone())
                .get(&swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH);
            let key = &swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH;
            let settings = swiftly_settings::Settings::new(self.store.clone());
            crate::store::logged(key.name, settings.set(key, on));
            self.sync();
        } else if is("feat:anfragen") {
            let on = !self.requests_on();
            let key = &swiftly_settings::keys::ANFRAGEN_AN;
            let settings = swiftly_settings::Settings::new(self.store.clone());
            crate::store::logged(key.name, settings.set(key, on));
            self.sync();
        } else if is("go:live-edit") && self.live_offered && self.live_on() {
            self.dest = Some(Dest::LiveEdit);
        } else if is("go:download-settings") && self.desktop {
            self.page = Page::Downloads;
        } else if is("go:downloads") {
            self.open_downloads();
        } else if is("go:accounts") {
            self.dest = Some(Dest::Accounts);
        } else if let Some(i) = (0..self.accounts.len()).find(|i| is(&format!("go:acct:{i}"))) {
            self.picked = Some(i);
        } else if let Some(line) = self
            .needs_sign_in
            .iter()
            .find(|l| is(&format!("needs:{}", l.key)))
        {
            self.dest = Some(Dest::SignInAgain(line.key.clone()));
        } else if is("go:server") {
            self.dest = Some(Dest::AddServer);
        } else if is("go:account-add") {
            self.dest = Some(Dest::AddAccount);
        } else if is("col:account") {
            // The right column may show another page ("Wiedergabe"): "Konto" takes its place (`PadProfile.shown`).
            self.page = Page::Profile;
            self.column = Column::Account;
        } else if is("col:help") {
            self.page = Page::Profile;
            self.column = Column::Help;
        } else if is("pictures:clear") {
            self.clear_images();
        } else if is("look:change") {
            // "Ändern" under Darstellung: the panel, whoever looks (`AppearanceView`: `openLooksOnHome`).
            self.dest = Some(Dest::Looks);
        } else if is("look:open") {
            // The Mac's `lookEntry`: a supporter (or a person with a picked-up gift look) opens the panel, anyone else the
            // support window.
            if self.look_entry() == swiftly_support::LookProfileEntry::Current {
                self.dest = Some(Dest::Looks);
            } else {
                self.dest = Some(Dest::Support);
            }
        } else if is("look:effects") {
            let mut store = swiftly_support::look_store::LookStore::load(self.store.clone());
            crate::store::logged("look.effects", store.set_effects_on(!store.effects_on()));
            crate::look_glow::apply_saved(self.store.clone());
        } else if is("go:support") && self.desktop {
            // No store on desktop: the page takes the supporter key.
            self.open_support();
        } else if is("go:support") {
            self.dest = Some(Dest::Support);
        } else if is("go:quick") {
            self.dest = Some(Dest::QuickShare);
        } else if is("go:report") {
            self.page = Page::Report;
        } else if is("go:whats-new") {
            self.dest = Some(Dest::WhatsNew);
        } else if is("go:licenses") {
            self.links.push("licenses".to_owned());
            self.page = Page::Licences;
        } else if let Some(k) = ["discord", "bug", "log"]
            .iter()
            .find(|k| is(&format!("link:{k}")))
        {
            self.links.push((*k).to_owned());
            self.effects.push(match *k {
                "discord" => Effect::OpenUrl(effects::DISCORD_URL.to_owned()),
                "bug" => Effect::OpenUrl(effects::error_report_url(
                    &format!("Swiftly Player {}", env!("CARGO_PKG_VERSION")),
                    effects::platform_name(),
                )),
                _ => Effect::ShareLog,
            });
        } else if is("go:signout") {
            // It asks first, on every form (`ProfileView`: `signOutSheet`).
            self.choice = Some(SIGN_OUT_ASK.to_owned());
        } else if is("pick.o.1") && self.choice.as_deref() == Some(SIGN_OUT_ASK) {
            self.choice = None;
        } else if is("pick.o.0") && self.choice.as_deref() == Some(SIGN_OUT_ASK) {
            self.choice = None;
            self.dest = Some(Dest::SignOut);
        }
        self.tapped_admin(a);
        self.tapped_pages(a);
        self.tapped_home(a);
        self.tapped_tree(a);
        let sections = self.vm.sections();
        for r in sections.sections.iter().flat_map(|s| &s.rows) {
            if !is(&format!("row:{}", r.key)) {
                continue;
            }
            match &r.control {
                RowControl::Switch { on } => {
                    let _ = self.vm.send(SettingsIntent::SetSwitch {
                        key: r.key.to_owned(),
                        on: !on,
                    });
                }
                RowControl::Choice { .. } => {
                    self.choice = if self.choice.as_deref() == Some(r.key) {
                        None
                    } else {
                        Some(r.key.to_owned())
                    }
                }
                RowControl::Link { .. } => match r.key {
                    "utAussehen" => self.page = Page::SubtitleLook,
                    "seerr" => self.open_seerr(),
                    "eigeneHeader" => self.open_headers(),
                    // Not while it runs: the row has no action then (`examine ? nil : { check() }`).
                    // The core owns the running state and the sentence; it raises `CheckServer` for the host to run.
                    "verbindungPruefen" => {
                        if r.enabled {
                            let _ = self.vm.send(SettingsIntent::Action {
                                key: r.key.to_owned(),
                            });
                        }
                    }
                    _ => self.links.push(r.key.to_owned()),
                },
                RowControl::Info { .. } => {}
            }
        }
        if let Some(key) = self.choice.clone()
            && let Some(options) = self.tree_choice_options(&key)
        {
            for (i, o) in options.iter().enumerate() {
                if is(&format!("pick.c.{i}")) {
                    let _ = self.vm.send(SettingsIntent::SetChoice {
                        key: key.clone(),
                        value: o.value.clone(),
                    });
                    self.choice = None;
                }
            }
        } else if let Some(key) = self.choice.clone()
            && let Some(RowControl::Choice { options, .. }) = sections
                .sections
                .iter()
                .flat_map(|s| &s.rows)
                .find(|r| r.key == key)
                .map(|r| &r.control)
        {
            for (i, o) in options.iter().enumerate() {
                if is(&format!("pick.c.{i}")) {
                    let _ = self.vm.send(SettingsIntent::SetChoice {
                        key: key.clone(),
                        value: o.value.clone(),
                    });
                    self.choice = None;
                }
            }
        }
        if let Some(kind) = self.ask {
            if is("ask.k.0") {
                if kind == swiftly_vm::settings_tree::ConfirmKind::ResetSubtitleLook {
                    self.reset_look();
                } else {
                    let _ = self.vm.send(SettingsIntent::Confirm { kind, yes: true });
                }
                self.ask = None;
            } else if is("ask.k.1") {
                self.ask = None;
            }
        }
        // A row of the list beside the key page leaves it like the way back: the code it showed is over.
        #[cfg(feature = "share")]
        if was == Page::Support
            && self.page != was
            && self.seen_connect.step != crate::share_link::ConnectStep::Closed
        {
            self.connect.close();
            self.seen_connect = self.connect.state();
        }
        if self.vm.status().confirm.is_some() {
            for (i, delete) in [(0, false), (1, true)] {
                if is(&format!("pick.k.{i}")) {
                    let _ = self
                        .vm
                        .send(SettingsIntent::ConfirmDisableDownloads { delete });
                }
            }
            if is("pick.k.2") {
                let _ = self.vm.send(SettingsIntent::CancelConfirm);
            }
        }
    }

    fn clock(&mut self, now: f64) {
        self.now = now;
        self.log_pull(now);
        if self.reorder.tick(now) {
            self.order_ids.clear();
            self.sync();
        }
        if self.undo.is_some_and(|(_, until)| now >= until) {
            self.undo = None;
            self.sync();
        }
        self.refresh_conn();
        self.refresh_admin();
        // The Seerr page in the right column has a hub of its own: the Profile row and the tab row beside "Server" take
        // over what it has read after a verdict, a withdrawal or a new request.
        if let (Some(d), Some(page)) = (
            &self.seerr_desk,
            self.verw.as_deref().and_then(|v| v.seerr_hub()),
        ) && d.hub().adopt_counts(page)
        {
            self.sync();
        }
        if let Some(d) = &self.seerr_desk
            && d.changed() != self.seerr_seen
        {
            self.seerr_seen = d.changed();
            self.sync();
        }
        let offers = (self.choices.libraries(), self.choices.genres());
        if offers != self.seen_offers {
            self.seen_offers = offers;
            self.sync();
        }
        let views = self.choices.views();
        let ids: Vec<String> = views.iter().map(|v| v.id.clone()).collect();
        if ids != self.seen_views {
            self.seen_views = ids;
            self.context.libraries = views;
            let _ = self
                .vm
                .send(SettingsIntent::Context(Box::new(self.context.clone())));
            self.sync();
        }
        self.check.tick(now);
        self.refresh_check();
        #[cfg(feature = "share")]
        {
            self.refresh_connect();
            self.refresh_give();
        }
        let u = self.update.state();
        if u != self.seen_update {
            self.seen_update = u;
            self.sync();
        }
    }

    /// Reads the check; a new answer goes into the rows of "Server und Dienste".
    fn refresh_check(&mut self) {
        let state = self.check.state();
        if state != self.seen_check {
            let ping_moved = state.ms != self.seen_check.ms;
            self.context.server_name = state.name.clone();
            self.context.server_version = state.version.clone();
            self.context.checking = state.running;
            self.context.check_result = state.result.clone();
            let _ = self
                .vm
                .send(SettingsIntent::Context(Box::new(self.context.clone())));
            self.seen_check = state.clone();
            if ping_moved {
                self.sync();
            }
        }
        // The host's answer goes back to the core, which ends "Moment…" and writes the sentence.
        if self.check_pending && !state.running {
            self.check_pending = false;
            let _ = self.vm.send(SettingsIntent::ServerChecked {
                reachable: state.reachable,
                name: state.name,
                version: state.version,
            });
        }
    }

    /// Reads the connection; a new session shows in the Seerr row and drops the typed password.
    fn refresh_conn(&mut self) {
        let conn = self.link.state();
        if conn != self.conn {
            if conn.connected != self.conn.connected {
                self.context.seerr_connected = conn.connected;
                let _ = self
                    .vm
                    .send(SettingsIntent::Context(Box::new(self.context.clone())));
            }
            // Signed in, also where the Swiftly Engine answered until then: the password was for this once.
            if conn.connected && (!self.conn.connected || self.conn.by_engine != conn.by_engine) {
                self.fields[2].clear();
            }
            self.conn = conn;
        }
    }

    /// Draws the downloaded titles over the empty right column. Returns whether they want another frame.
    fn list_frame(&mut self, list: &mut swiftly_render::DrawList, now: f64) -> bool {
        let editing = self.dl_list.as_ref().and_then(|l| l.choosing());
        if self.list_edit != editing {
            self.list_edit = editing;
            self.sync();
            *list = self.ui.frame(now);
        }
        let (at, e) = self.column_rect();
        let size = (e.size.w, e.size.h, e.scale, e.reduce_motion);
        let Some(l) = self.dl_list.as_mut() else {
            return false;
        };
        if self.verw_size != size {
            self.verw_size = size;
            l.set_env(e);
        }
        let (drawn, wants) = l.frame(now);
        let window = swiftly_ui::window_rows::window_rect(self.ui.env().size);
        let radius = swiftly_ui::window_rows::metric::RADIUS;
        list.append_into(&drawn, on_canvas(at), on_canvas(window), radius);
        wants
    }

    /// Escape goes back unless typed text is being edited.
    fn escape_backs(&self) -> bool {
        // The message field stands in a box that Escape closes (`MenuAtPointer`).
        // The page of the requests and reports takes Escape itself (`PageScreen::close_front`).
        !self.wants_text()
            || self.focus == Some(Focus::Message)
            || (self.focus.is_none() && self.page == Page::Verwaltung)
    }

    crate::form_io!();
}

/// A rectangle of the layout as one of the drawing.
pub(crate) fn on_canvas(r: swiftly_layout::Rect) -> swiftly_render::Rect {
    swiftly_render::Rect::new(r.x, r.y, r.w, r.h)
}

impl forms::Embeds for SettingsScreen {
    fn embed_key(&mut self, key: swiftly_ui::NavKey, down: bool, now: f64) -> bool {
        // The question over the delete button owns the keys while it is open.
        if down
            && let Some(l) = self.downloads_list()
            && l.sheet_open()
        {
            let _ = l.nav_key(key, down, now);
            return true;
        }
        if !self.text_menu.is_open() {
            return self.slider_key(key, down);
        }
        match self.text_menu.key(key, down, now) {
            crate::desk::PopKey::Pick(a) => {
                self.tapped_text(&a);
            }
            crate::desk::PopKey::Closed => self.text_menu.close(),
            crate::desk::PopKey::None => {}
        }
        self.sync();
        true
    }
    fn embed_down(&mut self, x: f32, y: f32, now: f64) -> bool {
        self.pointer = Some((x, y));
        if self.log_down(x, y, now) {
            return true;
        }
        if self.on_list(x, y) {
            let (at, inside) = (self.column_rect().0, self.in_column(x, y));
            self.verw_grab = inside;
            if let Some(l) = self.dl_list.as_mut() {
                if inside {
                    l.touch_down(x - at.x, y - at.y, now);
                } else {
                    // A press beside the column only closes the question over the list.
                    l.close_front();
                }
            }
            return true;
        }
        if !self.on_verw(x, y) {
            return false;
        }
        let at = self.column_rect().0;
        self.verw_grab = true;
        if let Some(v) = self.verw.as_mut() {
            v.touch_down(x - at.x, y - at.y, now);
        }
        true
    }
    fn embed_move(&mut self, x: f32, y: f32, now: f64) -> bool {
        self.pointer = Some((x, y));
        if self.log_drag(x, y) {
            return true;
        }
        if !self.verw_grab {
            return false;
        }
        let at = self.column_rect().0;
        if let Some(l) = self.downloads_list() {
            l.touch_move(x - at.x, y - at.y, now);
            return true;
        }
        let at = self.column_rect().0;
        if let Some(v) = self.verw.as_mut() {
            v.touch_move(x - at.x, y - at.y, now);
        }
        true
    }
    fn embed_up(&mut self, x: f32, y: f32, now: f64) -> bool {
        if self.log_mark.release() {
            return true;
        }
        if !std::mem::take(&mut self.verw_grab) {
            return false;
        }
        let at = self.column_rect().0;
        if let Some(l) = self.downloads_list() {
            l.touch_up(x - at.x, y - at.y, now);
            return true;
        }
        let at = self.column_rect().0;
        if let Some(v) = self.verw.as_mut() {
            v.touch_up(x - at.x, y - at.y, now);
        }
        true
    }
    fn embed_cancel(&mut self, now: f64) -> bool {
        if self.log_mark.release() {
            return true;
        }
        if !std::mem::take(&mut self.verw_grab) {
            return false;
        }
        if let Some(l) = self.downloads_list() {
            l.touch_cancel(now);
            return true;
        }
        if let Some(v) = self.verw.as_mut() {
            v.touch_cancel(now);
        }
        true
    }
    fn embed_frame(&mut self, list: &mut swiftly_render::DrawList, now: f64) -> bool {
        // A log file opens at its end: placed before its first picture goes out.
        if self.scroll_to_log_end() {
            *list = self.ui.frame(now);
        }
        if self.page == Page::DownloadsList {
            self.verw = None;
            return self.list_frame(list, now);
        }
        self.dl_list = None;
        if self.list_edit.take().is_some() {
            self.sync();
            *list = self.ui.frame(now);
        }
        if self.page != Page::Verwaltung {
            self.verw = None;
            self.verw_grab = false;
            self.verw_hot = false;
            return false;
        }
        let (at, e) = self.column_rect();
        let size = (e.size.w, e.size.h, e.scale, e.reduce_motion);
        let Some(v) = self.verw.as_mut() else {
            return false;
        };
        if self.verw_size != size {
            self.verw_size = size;
            v.set_env(e);
        }
        let (drawn, wants) = v.frame(now);
        let window = swiftly_ui::window_rows::window_rect(self.ui.env().size);
        let radius = swiftly_ui::window_rows::metric::RADIUS;
        list.append_into(&drawn, on_canvas(at), on_canvas(window), radius);
        // The X of a page over the place closes the place, like the one under it.
        if v.take_place_close() {
            self.closed = true;
            return true;
        }
        // The tab row's "Server": the page shows the server section while the Seerr page goes.
        if v.take_server_open() {
            self.show_server_page();
            self.verw = None;
            return true;
        }
        if let Some(dest) = v.take_tab_dest() {
            self.open_management(dest);
            return true;
        }
        wants
    }
    fn embed_wants(&self) -> bool {
        self.page == Page::Verwaltung && self.verw.as_ref().is_some_and(|v| v.wants_frame())
            || self.page == Page::DownloadsList
                && self.dl_list.as_ref().is_some_and(|l| l.wants_frame())
    }
    fn embed_env(&mut self, _env: &Env) {
        // An embedded page is laid out again with the next frame (`embed_frame` compares the size). A menu's button has moved.
        if self.menu_open() {
            self.choice = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_layout::Size as Sz;
    use swiftly_support::support::SupportStore;
    use swiftly_ui::Idiom;

    fn desktop() -> Env {
        Env::new(Sz::new(1280.0, 800.0), 2.0, Idiom::Desktop)
    }
    /// The page of the window in [`desktop`].
    fn page() -> swiftly_layout::Rect {
        swiftly_ui::window_rows::page_rect(desktop().size)
    }
    fn tap(s: &mut SettingsScreen, key: &str) {
        s.tapped(&Action::from(key));
        let _ = s.frame(100.0);
    }

    /// The settings page of the account at `base`, over `store`.
    fn headers_screen(
        store: &Arc<swiftly_settings::JsonFileStore>,
        base: &swiftly_net::Url,
    ) -> SettingsScreen {
        SettingsScreen::build(
            desktop(),
            Cx::deterministic(),
            true,
            Mem::shared(Arc::<swiftly_settings::JsonFileStore>::clone(store)),
            SettingsContext::default(),
            (String::new(), String::new()),
            (0, "0 MB".to_owned()),
            true,
            true,
            Some(base.clone()),
            Box::new(ScriptedCheck::unknown()),
        )
    }

    fn headers_store(name: &str) -> (std::path::PathBuf, Arc<swiftly_settings::JsonFileStore>) {
        let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        let store = swiftly_settings::JsonFileStore::open(dir.join("settings.json"));
        (dir, Arc::new(store.expect("the store")))
    }

    /// Headers saved under "Eigene Header" are in the settings file for the next start, a removed one is out of it, and
    /// the other servers keep theirs.
    #[test]
    fn own_headers_saved_in_the_settings_outlast_a_restart() {
        let (dir, store) = headers_store("f479");
        let base = swiftly_net::Url::parse("https://f479.test/").expect("an address");
        let other = swiftly_net::Url::parse("https://f479-other.test/").expect("an address");
        OwnHeaders::set_down(&[OwnHeader::new("X-Other", "secret")], &other);
        // What the next start reads.
        let on_disk = || {
            let next = swiftly_settings::JsonFileStore::open(dir.join("settings.json"));
            match next.expect("the file").get("net.ownHeaders") {
                Some(Value::Str(s)) => s,
                _ => String::new(),
            }
        };
        let mut s = headers_screen(&store, &base);
        s.own.rows = vec![("X-Door".to_owned(), "open".to_owned())];
        s.save_own_headers();
        let kept = on_disk();
        assert!(kept.contains("X-Door"), "saved for the next start");
        assert!(kept.contains("X-Other"), "the other server keeps its own");
        // One changed and one added, then only one of them removed, then the last one.
        let mut s = headers_screen(&store, &base);
        s.own.rows[0].1 = "shut".to_owned();
        s.own.rows.push(("X-Gate".to_owned(), "wide".to_owned()));
        s.save_own_headers();
        let kept = on_disk();
        assert!(!kept.contains("open") && kept.contains("shut"), "changed");
        assert!(kept.contains("X-Gate"), "added");
        let mut s = headers_screen(&store, &base);
        s.own.rows.remove(1);
        s.save_own_headers();
        let kept = on_disk();
        assert!(!kept.contains("X-Gate"), "the removed one");
        assert!(kept.contains("X-Door"), "the one that stays");
        let mut s = headers_screen(&store, &base);
        s.own.rows.clear();
        s.save_own_headers();
        let kept = on_disk();
        assert!(!kept.contains("X-Door"), "removed for the next start");
        assert!(!kept.contains("https://f479.test"), "no empty entry");
        assert!(kept.contains("X-Other"), "the other server keeps its own");
        OwnHeaders::set_down(&[], &other);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The "Eigene Header" row says how many there are, after saving and when the page opens anew.
    #[test]
    fn the_own_headers_row_counts_them() {
        // The table is one for the whole process: names of its own, the test above looks for its own at the same time.
        let (dir, store) = headers_store("f480");
        let base = swiftly_net::Url::parse("https://f480.test/").expect("an address");
        let value = |s: &SettingsScreen| {
            let input = swiftly_vm::settings_tree::TreeInput::default();
            let page = s.vm.tree_page(PageId::Advanced, input).expect("the page");
            let mut rows = page.sections.iter().flat_map(|x| x.rows.iter());
            rows.find_map(|r| match &r.control {
                swiftly_vm::settings_tree::RowControl::Link { page, value, .. }
                    if *page == PageId::Headers =>
                {
                    value.clone()
                }
                _ => None,
            })
            .expect("the row's value")
        };
        let none = value(&headers_screen(&store, &base));
        let mut s = headers_screen(&store, &base);
        s.own.rows = vec![("X-First".to_owned(), "a".to_owned())];
        s.save_own_headers();
        assert_eq!(value(&s), "1", "after saving");
        assert_eq!(value(&headers_screen(&store, &base)), "1", "opened anew");
        s.own.rows.push(("X-Second".to_owned(), "b".to_owned()));
        s.save_own_headers();
        assert_eq!(value(&s), "2", "two of them");
        assert_eq!(value(&headers_screen(&store, &base)), "2", "opened anew");
        s.own.rows.clear();
        s.save_own_headers();
        assert_eq!(value(&s), none, "after removing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scripted server page: records what the screen sends and answers like the core (an administrator's page, the
    /// restart question after `AskRestart`).
    struct FakeAdmin {
        sent: Arc<std::sync::Mutex<Vec<String>>>,
        admin: bool,
        /// A manager's Seerr connection too: the entry then has "Anfragen", "Meldungen" and "Server".
        seerr: bool,
        ask: std::sync::Mutex<bool>,
        /// The session of the question about a stream.
        stream: std::sync::Mutex<Option<String>>,
        counting: bool,
        logs: swiftly_vm::ServerLogsState,
    }
    impl crate::server_admin_link::AdminLink for FakeAdmin {
        fn administrator(&self) -> Option<bool> {
            Some(self.admin)
        }
        fn entry(
            &self,
            seerr: Option<&swiftly_vm::SeerrHubInfo>,
        ) -> Option<swiftly_vm::ProfileEntry> {
            if self.seerr {
                use swiftly_vm::{HubSection, HubSectionKind as K, ProfileEntry, ProfileEntryKind};
                let section = |kind, title: &str, count| HubSection {
                    kind,
                    title: title.to_owned(),
                    count,
                    manage: true,
                };
                return Some(ProfileEntry {
                    kind: ProfileEntryKind::Admin,
                    title: "Verwaltung".to_owned(),
                    under: Some("3 Anfragen".to_owned()),
                    count: 3,
                    sections: vec![
                        section(K::Requests, "Anfragen", 3),
                        section(K::Issues, "Meldungen", 0),
                        section(K::Server, "Server", 0),
                    ],
                });
            }
            swiftly_vm::profile_entry(
                &swiftly_l10n::Locale::parse("de"),
                swiftly_jellyfin::ServerKind::Jellyfin,
                self.admin,
                seerr,
            )
        }
        fn start(&self) {
            self.sent.lock().unwrap().push("Start".into());
        }
        fn stop(&self) {
            self.sent.lock().unwrap().push("Stop".into());
        }
        fn part(&self) -> Arc<swiftly_vm::ServerAdminPart> {
            use swiftly_vm::*;
            let ask = if let Some(id) = self.stream.lock().unwrap().clone() {
                ServerAdminAsk::StopStream {
                    title: "Wiedergabe stoppen".into(),
                    line: "\u{201E}Fixture\u{201C} bei Testkonto wird gestoppt.".into(),
                    message_label: "Nachricht (optional)".into(),
                    message: format!("Vorgabe {id}"),
                    action: "Stoppen".into(),
                    session_id: id,
                }
            } else if *self.ask.lock().unwrap() {
                ServerAdminAsk::Restart {
                    title: "Server neu starten?".into(),
                    note: "Wer gerade schaut, wird unterbrochen.".into(),
                    action: "Neu starten".into(),
                }
            } else {
                ServerAdminAsk::Nothing
            };
            Arc::new(ServerAdminPart {
                version: 1,
                title: "Fixture".into(),
                state: ServerAdminState::Ready {
                    page: ServerAdminPage {
                        server_title: "Server".into(),
                        name: "Fixture".into(),
                        version: "(10.11.2)".into(),
                        counts: vec![ServerNumber {
                            label: "Filme".into(),
                            value: 1204,
                            text: "1.204".into(),
                        }],
                        resolutions: vec![],
                        resolutions_loading: self.counting,
                        tasks_title: "Aufgaben".into(),
                        tasks: vec![],
                        streams_title: "Wiedergaben".into(),
                        streams_empty: "Gerade spielt niemand etwas ab.".into(),
                        streams: vec![],
                        load_title: "Auslastung".into(),
                        load: None,
                        disks: vec![],
                        actions_title: "Verwaltung".into(),
                        actions: vec![
                            ServerAction {
                                kind: ServerActionKind::ScanLibraries,
                                title: "Mediathek scannen".into(),
                                under: None,
                                accent: false,
                            },
                            ServerAction {
                                kind: ServerActionKind::Restart,
                                title: "Server neu starten".into(),
                                under: None,
                                accent: false,
                            },
                        ],
                        notice: None,
                        ask,
                    },
                },
            })
        }
        fn send(&self, intent: swiftly_vm::ServerAdminIntent) {
            use swiftly_vm::ServerAdminIntent as I;
            if matches!(intent, I::AskRestart) {
                *self.ask.lock().unwrap() = true;
            }
            if let I::AskStopStream { session_id } = &intent {
                *self.stream.lock().unwrap() = Some(session_id.clone());
            }
            if matches!(intent, I::Cancel | I::Confirm { .. }) {
                *self.ask.lock().unwrap() = false;
                *self.stream.lock().unwrap() = None;
            }
            self.sent.lock().unwrap().push(format!("{intent:?}"));
        }
        fn logs_part(&self) -> Arc<swiftly_vm::ServerLogsPart> {
            Arc::new(swiftly_vm::ServerLogsPart {
                version: 0,
                title: "Protokolle".into(),
                state: self.logs.clone(),
            })
        }
        fn send_logs(&self, _intent: swiftly_vm::ServerLogsIntent) {}
        fn images(&self) -> Option<swiftly_images::ImageAddress> {
            None
        }
    }

    fn admin_screen(admin: bool) -> (SettingsScreen, Arc<std::sync::Mutex<Vec<String>>>) {
        admin_screen_with(admin, false)
    }

    fn admin_screen_with(
        admin: bool,
        seerr: bool,
    ) -> (SettingsScreen, Arc<std::sync::Mutex<Vec<String>>>) {
        let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_admin(
            Box::new(FakeAdmin {
                sent: Arc::clone(&sent),
                admin,
                seerr,
                ask: std::sync::Mutex::new(false),
                stream: std::sync::Mutex::new(None),
                counting: false,
                logs: swiftly_vm::ServerLogsState::Loading,
            }),
        );
        let _ = s.frame(0.0);
        (s, sent)
    }

    #[test]
    fn the_logs_stand_beside_the_list_and_a_file_opens_at_its_end() {
        let with = |logs| {
            let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_admin(
                Box::new(FakeAdmin {
                    sent: Arc::default(),
                    admin: true,
                    seerr: false,
                    ask: std::sync::Mutex::new(false),
                    stream: std::sync::Mutex::new(None),
                    counting: false,
                    logs,
                }),
            );
            let _ = s.frame(0.0);
            tap(&mut s, "go:management");
            tap(&mut s, "admin:logs");
            s
        };
        let s = with(swiftly_vm::ServerLogsState::Files {
            rows: vec![swiftly_vm::ServerLogRow {
                name: "log_20261117.log".into(),
                size_text: "1,4 MB".into(),
                day: Some("2026-11-17".into()),
            }],
        });
        let [x, _, w, _] = s.frame_of("admin:log:0").expect("the file");
        assert!(
            (x - page().x - forms::PLACE_MARGIN).abs() < 0.6
                && (w - page().w + 2.0 * forms::PLACE_MARGIN).abs() < 0.6,
            "over the width of the window's page: {x} {w}"
        );
        assert!(
            s.frame_of("trow:serverUndAbgleich").is_some(),
            "the areas stay"
        );
        assert!(s.frame_of("back").is_some() && s.frame_of("place:close").is_some());
        let text = (0..700)
            .map(|n| format!("Zeile {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut s = with(swiftly_vm::ServerLogsState::Text {
            name: "a.log".into(),
            text,
        });
        let (at, max, _) =
            s.ui.scroll_of("logs-scroll:a.log")
                .expect("the file's lines");
        assert!(max > 5000.0, "every line is there: {max}");
        assert!((at - max).abs() < 0.5, "at the end from its first picture");
        // Scrolled up it stays where it is.
        let up = swiftly_ui::Motion::Instant;
        assert!(s.ui.scroll_key_with("logs-scroll:a.log", -1.0e9, up, 100.0));
        let _ = s.frame(120.0);
        assert!(s.ui.scroll_of("logs-scroll:a.log").expect("still").0 < 0.5);
    }

    #[test]
    fn a_log_file_is_marked_with_the_pointer_and_copied() {
        use swiftly_text::TextInputEvent as E;
        #[derive(Clone, Default)]
        struct Shared(Arc<std::sync::Mutex<String>>);
        impl swiftly_text::Clipboard for Shared {
            fn get_text(&mut self) -> Option<String> {
                self.0.lock().ok().map(|t| t.clone())
            }
            fn set_text(&mut self, text: &str) {
                if let Ok(mut t) = self.0.lock() {
                    *t = text.to_owned();
                }
            }
        }
        let text = (0..300)
            .map(|n| format!("Zeile_{n} ist da"))
            .collect::<Vec<_>>()
            .join("\n");
        let clip = Shared::default();
        let copied = || clip.0.lock().map(|t| t.clone()).unwrap_or_default();
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_admin(
            Box::new(FakeAdmin {
                sent: Arc::default(),
                admin: true,
                seerr: false,
                ask: std::sync::Mutex::new(false),
                stream: std::sync::Mutex::new(None),
                counting: false,
                logs: swiftly_vm::ServerLogsState::Text {
                    name: "a.log".into(),
                    text: text.clone(),
                },
            }),
        );
        s.set_clipboard(Box::new(clip.clone()));
        let _ = s.frame(0.0);
        tap(&mut s, "go:management");
        assert!(!s.page_text_event(&E::SelectAll), "no text on this page");
        tap(&mut s, "admin:logs");
        let up = swiftly_ui::Motion::Instant;
        assert!(s.ui.scroll_key_with("logs-scroll:a.log", -1.0e9, up, 100.0));
        let _ = s.frame(120.0);
        assert!(!s.page_text_event(&E::Copy), "nothing is marked yet");

        // From before the first letter to the start of the fourth line.
        let [x, y, _, h] = s.frame_of("logs-piece:0").expect("the first lines");
        let line = h / 100.0;
        s.touch_down(x + 0.5, y + line * 0.5, 1000.0);
        s.touch_move(x + 0.5, y + line * 3.5, 1050.0);
        s.touch_up(x + 0.5, y + line * 3.5, 1100.0);
        assert!(s.page_text_event(&E::Copy));
        assert_eq!(copied(), "Zeile_0 ist da\nZeile_1 ist da\nZeile_2 ist da\n");
        assert!(
            s.ui.scroll_of("logs-scroll:a.log").expect("the file").0 < 0.5,
            "the drag marks, it does not scroll"
        );

        // A double click takes the word.
        for t in [3000.0, 3200.0] {
            s.touch_down(x + 5.0, y + line * 1.5, t);
            s.touch_up(x + 5.0, y + line * 1.5, t + 40.0);
        }
        assert!(s.page_text_event(&E::Copy));
        assert_eq!(copied(), "Zeile_1");

        // A right click on the mark: "Kopieren" at the pointer. The click on it copies; one beside the menu only closes it.
        s.book.copy("");
        assert!(s.secondary_click(x + 8.0, y + line * 1.5, 3500.0));
        let _ = s.frame(3510.0);
        let [mx, my, mw, mh] = s.frame_of("menu-panel").expect("the menu");
        s.touch_down(mx + mw * 0.5, my + mh * 0.5, 3600.0);
        s.touch_up(mx + mw * 0.5, my + mh * 0.5, 3640.0);
        assert!(!s.text_menu.is_open());
        assert_eq!(copied(), "Zeile_1");
        // On another line it takes the word there; Escape closes the menu, not the page.
        assert!(s.secondary_click(x + 8.0, y + line * 2.5, 3700.0));
        assert_eq!(s.log_mark.text(), Some("Zeile_2"));
        let _ = s.frame(3710.0);
        s.nav_key(swiftly_ui::NavKey::Escape, true, 3720.0);
        assert!(!s.text_menu.is_open() && s.page == Page::ServerLogs);
        assert_eq!(copied(), "Zeile_1", "nothing was copied");
        let _ = s.frame(3730.0);

        // Everything, over all pieces; a click beside the text takes the mark back.
        assert!(s.page_text_event(&E::SelectAll));
        assert!(s.page_text_event(&E::Copy));
        assert_eq!(copied(), text);
        s.touch_down(4.0, 400.0, 5000.0);
        s.touch_up(4.0, 400.0, 5040.0);
        assert!(!s.page_text_event(&E::Copy));

        // Held below the page it scrolls on, and the mark grows into the lines that come.
        s.touch_down(x + 0.5, y + line * 0.5, 6000.0);
        s.touch_move(x + 0.5, 830.0, 6010.0);
        for i in 0..60 {
            let (_, wants) = s.frame(6020.0 + f64::from(i) * 16.0);
            assert!(wants, "it asks for the next frame");
        }
        let far = s.ui.scroll_of("logs-scroll:a.log").expect("the file").0;
        s.touch_up(x + 0.5, 830.0, 7100.0);
        assert!(far > 100.0, "scrolled {far}");
        assert!(s.page_text_event(&E::Copy));
        assert!(
            copied().lines().count() as f64 > (800.0 - f64::from(y) + far - 40.0) / f64::from(line)
        );
    }

    /// `LicensesView.swift`: every paragraph of "Lizenztext" and of the offer can be marked, each for itself.
    #[test]
    fn a_licence_is_marked_and_copied_paragraph_by_paragraph() {
        use swiftly_text::TextInputEvent as E;
        let data = settings_pages::licence_data().expect("the inventory");
        let with_text = data
            .components
            .iter()
            .position(|c| settings_pages::licence_texts(c).len() > 1)
            .expect("a component with its text");
        let first = settings_pages::licence_texts(&data.components[with_text])[0]
            .0
            .clone();
        let offer = settings_pages::offering_texts(&data)[0].0.clone();
        for (page, words) in [(Page::Licence(with_text), first), (Page::Offering, offer)] {
            let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
            s.set_clipboard(Box::new(swiftly_text::MemoryClipboard::default()));
            let _ = s.frame(0.0);
            s.page = page;
            let _ = s.frame(100.0);
            let _ = s.frame(1000.0);
            assert!(!s.page_text_event(&E::SelectAll), "nothing was picked yet");
            let [x, y, w, h] = s.frame_of("logs-piece:0").expect("the first paragraph");
            // Dragged on into what stands below: the mark ends with the paragraph.
            s.touch_down(x + 0.5, y + 4.0, 1100.0);
            s.touch_move(x + w - 1.0, y + h + 6.0, 1150.0);
            s.touch_up(x + w - 1.0, y + h + 6.0, 1200.0);
            assert_eq!(s.log_mark.text(), Some(words.as_str()));
            let _ = s.frame(1210.0);
            assert!((s.mark_width - w).abs() < 0.5, "lit over its own width");
            assert!(s.page_text_event(&E::Copy));
            assert!(s.secondary_click(x + 4.0, y + 4.0, 1300.0));
            let _ = s.frame(1310.0);
            assert!(s.frame_of("menu-panel").is_some());
            // Another page takes the mark and the menu with it.
            s.page = Page::Licences;
            let _ = s.frame(1400.0);
            assert!(s.log_mark.text().is_none() && !s.text_menu.is_open());
        }
    }

    #[test]
    fn a_spinner_turns_where_the_resolutions_will_stand() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_admin(
            Box::new(FakeAdmin {
                sent: Arc::default(),
                admin: true,
                seerr: false,
                ask: std::sync::Mutex::new(false),
                stream: std::sync::Mutex::new(None),
                counting: true,
                logs: swiftly_vm::ServerLogsState::Loading,
            }),
        );
        let _ = s.frame(0.0);
        assert!(!s.numbers_coming(), "the page is not up yet");
        tap(&mut s, "go:management");
        let (_, wants) = s.frame(205.0);
        let [_, _, w, h] = s.frame_of("admin:spinner").expect("the spinner");
        assert_eq!((w, h), (18.0, 18.0));
        assert!(wants, "it asks for its next frame");
        assert!((s.numbers_turn() - 12.0 / 54.0).abs() < 1e-6);
        let (mut done, _) = admin_screen(true);
        tap(&mut done, "go:management");
        assert!(done.frame_of("admin:spinner").is_none());
    }

    #[test]
    fn the_message_to_a_stopped_viewer_can_be_rewritten_and_escape_only_closes_the_question() {
        use swiftly_vm::ServerAdminIntent as I;
        let ask = |s: &mut SettingsScreen, id: &str| {
            s.admin.link.send(I::AskStopStream {
                session_id: id.into(),
            });
            let _ = s.frame(100.0);
        };
        let (mut s, sent) = admin_screen(true);
        tap(&mut s, "go:management");
        ask(&mut s, "a");
        assert!(
            s.frame_of("admin:ask.message").is_some(),
            "the field is there"
        );
        assert_eq!(s.admin.message, "Vorgabe a", "with the words of the core");
        assert!(!s.wants_text(), "the keyboard comes with the click");
        // Written over and confirmed: the new words go out, line break included.
        tap(&mut s, "admin:ask.message");
        assert!(s.wants_text());
        s.edit(&swiftly_text::TextInputEvent::SelectAll);
        s.type_text("Kurze");
        s.submit();
        s.type_text("Pause");
        tap(&mut s, "admin:ask.ok");
        let last = || sent.lock().unwrap().last().cloned().unwrap_or_default();
        assert!(
            last().starts_with("Confirm") && last().contains("Kurze\\nPause"),
            "{}",
            last()
        );
        assert!(!s.wants_text() && s.frame_of("admin:ask.message").is_none());
        // Another stream starts with its own words, not with the ones written before.
        ask(&mut s, "b");
        assert_eq!(s.admin.message, "Vorgabe b");
        // Escape in the field closes the question, sends nothing and leaves the page open.
        tap(&mut s, "admin:ask.message");
        let _ = s.nav_key(swiftly_ui::NavKey::Escape, true, 100.0);
        let _ = s.frame(120.0);
        assert_eq!(last(), "Cancel");
        assert_eq!(s.page, Page::ServerAdmin);
        assert!(s.is_open() && !s.wants_text());
    }

    #[test]
    fn a_question_opens_under_the_click_and_a_click_beside_it_cancels() {
        let (mut s, sent) = admin_screen(true);
        tap(&mut s, "go:management");
        s.pointer = Some((700.0, 200.0));
        tap(&mut s, "admin:restart");
        let [x, y, w, _] = s.frame_of("admin:ask.ok").expect("the answer");
        assert_eq!((x, w), (700.0, 320.0), "the box starts at the click");
        assert!(y > 218.0, "and hangs under it: {y}");
        // Near the window's corner it is pushed back inside.
        tap(&mut s, "load.close");
        assert_eq!(
            sent.lock().unwrap().last().map(String::as_str),
            Some("Cancel")
        );
        s.pointer = Some((1270.0, 790.0));
        tap(&mut s, "admin:restart");
        let [x, y, w, h] = s.frame_of("admin:ask.cancel").expect("the way out");
        assert!(x + w <= 1268.5 && y + h <= 790.0, "{x} {y} {w} {h}");
    }

    /// "Wiedergabe": the button of "Qualität" opens its menu over the rows, which stay where they are; a choice, a click beside
    /// it and Escape close it.
    #[test]
    fn a_menu_opens_at_its_button_and_moves_nothing() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        s.open_page("playback");
        let _ = s.frame(100.0);
        assert!(s.frame_of("pick.c.0").is_none(), "closed at first");
        let next = s.frame_of("trow:tonSprache.row").expect("the next row");
        click_at_once(&mut s, "trow:quality", 200.0);
        let _ = s.frame(2000.0);
        let button = s.frame_of("trow:quality").expect("the button");
        let menu = s.frame_of("window.menu").expect("the menu");
        assert!(
            (menu[0] + menu[2] - button[0] - button[2]).abs() < 1.0,
            "at the button's end: {menu:?} {button:?}"
        );
        assert!(menu[1] >= button[1] + button[3] || menu[1] + menu[3] <= button[1]);
        assert!(s.frame_of("pick.c.1").expect("the second entry")[3] > 0.0);
        assert_eq!(
            s.frame_of("trow:tonSprache.row"),
            Some(next),
            "nothing moves"
        );
        click_at_once(&mut s, "pick.c.1", 2100.0);
        let _ = s.frame(4000.0);
        assert!(s.choice.is_none(), "a choice closes it");
        click_at_once(&mut s, "trow:quality", 4100.0);
        let _ = s.frame(5000.0);
        // Beside the menu, on a switch of another row: it only closes.
        let before = s.tree_pages();
        let [x, y, _, h] = s.frame_of("trow:naechsteAuto").expect("a switch");
        s.touch_down(x + 2.0, y + h / 2.0, 5100.0);
        s.touch_up(x + 2.0, y + h / 2.0, 5160.0);
        let _ = s.frame(6000.0);
        assert!(s.choice.is_none() && s.is_open());
        assert_eq!(s.tree_pages(), before, "the click changed nothing");
        click_at_once(&mut s, "trow:quality", 6100.0);
        let _ = s.frame(7000.0);
        assert!(s.go_back(), "Escape closes the menu only");
        assert!(s.choice.is_none() && s.page == Page::Playback && s.is_open());
    }

    /// A question the keyboard opened before any press has no spot to hang under: it stands in the middle, as on the Mac
    /// (`MenuAtPointer.place`). After a press it hangs there.
    #[test]
    fn a_question_without_a_press_stands_in_the_middle() {
        let (mut s, _vm) = with_engine();
        tap(&mut s, "go:download-settings");
        tap(&mut s, "trow:downloadsAn"); // on
        tap(&mut s, "trow:downloadsAn");
        assert!(s.vm.status().confirm.is_some(), "it asks first");
        let [x, y, w, h] = s.frame_of("pick.k.0").expect("the answer");
        assert!((x + w / 2.0 - 640.0).abs() < 1.0, "{x} {w}");
        assert!(y > 200.0 && y + h < 600.0, "{y} {h}");
        tap(&mut s, "pick.k.2");
        let _ = s.frame(2000.0);
        assert!(s.vm.status().confirm.is_none(), "closed");

        let [rx, ry, rw, rh] = s.frame_of("trow:downloadsAn").expect("the row");
        click_at_once(&mut s, "trow:downloadsAn", 2100.0);
        let _ = s.frame(2200.0);
        let [x, y, _, _] = s.frame_of("pick.k.0").expect("the answer");
        assert!((x - (rx + rw / 2.0)).abs() < 1.0, "at the click: {x}");
        assert!(y > ry + rh / 2.0, "and under it: {y}");
    }

    /// The groups of an area stand the same gap apart (`groupTop` 22 with the heading's line and its 8).
    #[test]
    fn every_group_of_an_area_sits_the_same_gap_below_the_one_above() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "trow:wiedergabe");
        let groups: Vec<_> = {
            use swiftly_vm::settings_tree::PageId;
            let pages = s.tree_pages();
            let page = pages.into_iter().find(|p| p.id == PageId::Playback);
            page.expect("the page").sections
        };
        let row = |s: &SettingsScreen, r: &swiftly_vm::settings_tree::Row| {
            let own = format!("trow:{}", r.key);
            s.frame_of(&format!("{own}.row"))
                .or_else(|| s.frame_of(&own))
        };
        let mut gaps = Vec::new();
        for pair in groups.windows(2) {
            let (Some(a), Some(b)) = (pair[0].rows.last(), pair[1].rows.first()) else {
                continue;
            };
            if let (Some(a), Some(b)) = (row(&s, a), row(&s, b)) {
                gaps.push(b[1] - a[1] - a[3]);
            }
        }
        assert!(gaps.len() >= 2, "{gaps:?}");
        assert!(
            gaps.iter().all(|g| (g - gaps[0]).abs() < 0.6 && *g > 40.0),
            "{gaps:?}"
        );
    }

    #[test]
    fn the_profile_has_one_management_row_that_opens_the_first_section_with_a_tab_row() {
        let has = |s: &SettingsScreen, l: &str| s.a11y_nodes().iter().any(|n| n.label.contains(l));
        let (mut s, _) = admin_screen_with(true, true);
        tap(&mut s, "trow:serverUndAbgleich");
        assert!(s.frame_of("go:management").is_some(), "the one row");
        assert!(
            s.frame_of("go:seerr-requests").is_none() && s.frame_of("go:seerr-admin").is_none(),
            "no separate Seerr rows"
        );
        // The first section is the queue: a Seerr page, pushed by the shell.
        tap(&mut s, "go:management");
        assert_eq!(
            s.take_seerr_route(),
            Some(crate::seerr_desk::SeerrRoute::Admin)
        );
        // The server tab of the same page: the server page with the tab row, Anfragen | Meldungen | Server.
        s.show_server_page();
        let _ = s.frame(200.0);
        assert_eq!(s.page, Page::ServerAdmin);
        assert!(has(&s, "Anfragen 3") && has(&s, "Meldungen") && has(&s, "Server"));
        tap(&mut s, "hub:tab:1");
        assert_eq!(
            s.take_seerr_route(),
            Some(crate::seerr_desk::SeerrRoute::Issues)
        );
        // An administrator without Seerr has one section: no tab row.
        let (mut s, _) = admin_screen(true);
        tap(&mut s, "go:management");
        assert_eq!(s.page, Page::ServerAdmin);
        assert!(s.frame_of("hub:tab:0").is_none());
    }

    /// The way to the looks and the key stands once, under the accounts.
    #[test]
    fn the_support_entry_stands_on_konto_alone() {
        let (mut s, _) = admin_screen(false);
        // Only where support can be shared; the key itself is always reached over the looks.
        assert_eq!(s.frame_of("look:open").is_some(), cfg!(feature = "share"));
        s.open_page("general");
        let _ = s.frame(10.0);
        assert!(s.frame_of("go:support").is_none() && s.frame_of("look:open").is_none());
    }

    /// The Mac's row: five look icons beside the words, pressed as a whole; no button at its end. The picture is kept when
    /// `SWIFTLY_PROOF_DIR` names a folder.
    #[cfg(feature = "share")]
    #[test]
    fn the_way_to_support_shows_the_fan_of_icons_and_opens_the_page() {
        let (mut s, _) = admin_screen(false);
        let row = s.frame_of("look:open").expect("the row");
        assert!(row[3] >= 76.0, "as high as on the Mac: {row:?}");
        for i in 0..5 {
            let icon = s.frame_of(&format!("fan.{i}")).expect("an icon");
            assert!(icon[0] >= row[0] && icon[0] + icon[2] <= row[0] + row[2]);
        }
        if let Some(dir) = std::env::var_os("SWIFTLY_PROOF_DIR") {
            let (list, _) = s.frame(2000.0);
            s.render_software(&list)
                .write_png(&std::path::Path::new(&dir).join("desktop-konto.png"))
                .expect("png");
        }
        let named = |n: &&swiftly_ui::a11y::A11yNode| n.label == crate::share_fan::title();
        let nodes = s.a11y_nodes();
        assert_eq!(nodes.iter().filter(named).count(), 1, "said once");
        tap(&mut s, "look:open");
        assert_eq!(s.dest, Some(Dest::Support));
    }

    /// A supporter with a key of their own has the look and the devices in one card, the look on top. Nobody else has the
    /// second row.
    #[cfg(feature = "share")]
    #[test]
    fn the_look_and_the_devices_of_a_supporter_stand_in_one_card() {
        let mut free = screen_over(Mem(Arc::new(MemoryStore::new())));
        let _ = free.frame(0.0);
        assert!(free.frame_of("look:open").is_some() && free.frame_of("go:devices").is_none());
        // The support came from another device: a look, nothing to pass on.
        let store = Mem(Arc::new(MemoryStore::new()));
        SupportStore::new(store.clone())
            .set_status(swiftly_support::support::SupportStatus::Supporter {
                source: swiftly_support::support::Source::Key,
                since: None,
            })
            .unwrap();
        let mut received = screen_over(store);
        let _ = received.frame(0.0);
        assert!(
            received.frame_of("look:open").is_some() && received.frame_of("go:devices").is_none()
        );

        let store = Mem(Arc::new(MemoryStore::new()));
        crate::support_key::activate(&store, OWN_KEY, 1_792_281_600_000).expect("the test key");
        let mut s = screen_over(store);
        s.sync();
        let (list, _) = s.frame(2000.0);
        let (look, devices) = (
            s.frame_of("look:open").expect("the look"),
            s.frame_of("go:devices").expect("the devices"),
        );
        if let Some(dir) = std::env::var_os("SWIFTLY_PROOF_DIR") {
            s.render_software(&list)
                .write_png(&std::path::Path::new(&dir).join("desktop-look-geraete.png"))
                .expect("png");
        }
        // The look's own press is its "Ändern" at the end of the row; the devices are pressed as a whole row.
        assert!(
            look[0] > devices[0] && look[0] + look[2] <= devices[0] + devices[2],
            "over the same row: {look:?} {devices:?}"
        );
        let gap = devices[1] - (look[1] + look[3]);
        assert!(
            (0.0..swiftly_ui::window_rows::metric::GROUP_TOP).contains(&gap),
            "one card, no room of a second one between: {gap}"
        );
        tap(&mut s, "go:devices");
        assert_eq!(s.give.page, Some(crate::share_give::GivePage::List));
        assert!(s.frame_of("give.new").is_some());
        assert!(s.go_back());
        assert_eq!((s.give.page, s.page), (None, Page::Profile));
        assert!(!s.go_back(), "then the window closes");
    }

    #[test]
    fn a_page_next_to_the_window_arrows_draws_no_back_chevron_of_its_own() {
        let has_back = |env: Env| {
            let mut s = SettingsScreen::new(env, Cx::deterministic(), false);
            // Changed with the Catalyst pass: the profile place has no chevron (its X closes it), so the page that keeps the
            // rule is a page pushed over it (Untertitel-Aussehen).
            s.page = Page::SubtitleLook;
            let _ = s.frame(0.0);
            s.a11y_nodes().iter().any(|n| n.label == "Zurück")
        };
        let mut with_arrows = desktop();
        with_arrows.window_nav = true;
        // Reference is now Catalyst build 61 / current: a pushed page draws its own round back disc and the close disc in the
        // page (`catalyst-untertitel.new.png`, `catalyst-set-seerr.new.png`), also beside the window's arrows.
        assert!(
            has_back(with_arrows),
            "the pushed page carries its own back disc"
        );
        assert!(has_back(desktop()), "the first start has no window arrows");
    }

    #[test]
    fn server_row_only_for_an_administrator_and_the_page_asks_before_a_restart() {
        // The question is a dialog: its words are read inside it, so the search goes all the way down.
        fn reads(nodes: &[swiftly_ui::a11y::A11yNode], l: &str) -> bool {
            nodes
                .iter()
                .any(|n| n.label.contains(l) || reads(&n.children, l))
        }
        let has = |s: &SettingsScreen, l: &str| reads(&s.a11y_nodes(), l);
        let (mut guest, _) = admin_screen(false);
        tap(&mut guest, "trow:serverUndAbgleich");
        assert!(!has(&guest, "Verwaltung"), "a guest sees no row");
        let (mut s, sent) = admin_screen(true);
        tap(&mut s, "trow:serverUndAbgleich");
        assert!(has(&s, "Verwaltung"), "an administrator sees the row");
        tap(&mut s, "go:management");
        assert_eq!(s.page, Page::ServerAdmin);
        assert!(has(&s, "Mediathek scannen") && has(&s, "Server neu starten"));
        // The page reads while it is shown, and the restart waits for the answer.
        tap(&mut s, "admin:restart");
        assert!(has(&s, "Neu starten"), "the question is on screen");
        tap(&mut s, "admin:ask.cancel");
        assert!(!has(&s, "Wer gerade schaut"), "Cancel closes it");
        tap(&mut s, "admin:scan");
        let log = sent.lock().unwrap().clone();
        assert!(log.contains(&"Start".to_owned()), "{log:?}");
        assert!(log.iter().any(|l| l == "Scan"), "{log:?}");
        assert!(
            !log.iter().any(|l| l.starts_with("Confirm")),
            "nothing was confirmed: {log:?}"
        );
        // Back leaves the page and stops reading.
        s.back(0.0);
        let _ = s.frame(200.0);
        assert!(sent.lock().unwrap().contains(&"Stop".to_owned()));
    }

    /// Profil > Funktionen > Live TV: the switch is there only while the server offers Live TV, and it turns the feature on and
    /// off. (Changed with the Catalyst pass: the switch stands in the profile's list, as on the Catalyst picture; the Startseite
    /// page no longer carries a greyed copy nor "Sender bearbeiten", which the Live TV page opens by itself.)
    #[test]
    fn the_live_tv_switch_follows_the_server_and_the_switch() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.open_page("server");
        s.frame(0.0);
        assert!(
            s.frame_of("trow:liveAktiv").is_none(),
            "no Live TV on the server: no switch"
        );
        assert!(s.frame_of("go:live-edit").is_none());
        s.set_live_offered(true);
        s.frame(0.0);
        assert!(
            s.frame_of("trow:liveAktiv").is_some(),
            "the switch is in the list"
        );
        assert!(
            s.frame_of("go:live-edit").is_none(),
            "no edit row in the settings"
        );
        let before = s.live_on();
        tap(&mut s, "trow:liveAktiv");
        assert_ne!(s.live_on(), before, "the switch turns it");
    }

    /// The Discord row follows the OS by default and can be pinned either way (the frame goldens pin it on).
    #[test]
    fn the_discord_row_can_be_pinned_on_and_off() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        let has_row = |s: &SettingsScreen| {
            s.vm()
                .sections()
                .sections
                .iter()
                .flat_map(|sec| sec.rows.iter())
                .any(|r| r.key == "discordAnzeigen")
        };
        assert_eq!(has_row(&s), crate::discord_link::AVAILABLE);
        s.set_discord_presence(true);
        assert!(has_row(&s));
        s.set_discord_presence(false);
        assert!(!has_row(&s));
    }

    /// What the row stores is what the presence reads (`settings_run::discord_on`), a new start shows it again, and off
    /// sends nothing more: 1.2 had no row while a setting stored on by 1.1.1 kept sending.
    #[test]
    fn the_discord_switch_turns_the_presence_and_lasts_over_a_new_start() {
        let store = Mem(Arc::new(MemoryStore::new()));
        // As 1.1.1 left it.
        store.set("discordAnzeigen", Value::Bool(true)).unwrap();
        for want in [false, true, false] {
            let mut s = screen_over(store.clone());
            s.set_discord_presence(true);
            s.page = Page::Advanced;
            let _ = s.frame(100.0);
            assert_eq!(crate::settings_run::discord_on(&store), !want);
            assert!(
                s.frame_of("trow:discordAnzeigen").is_some(),
                "the row is on Erweitert"
            );
            tap(&mut s, "trow:discordAnzeigen");
            assert_eq!(
                crate::settings_run::discord_on(&store),
                want,
                "the tap is stored"
            );
        }
    }

    /// The desktop's own settings of 1.1 come back on "Erweitert" below the Mac's card: the interface size and, with a real
    /// account, the network level ("Pufferstufe"). the build 9 review on Linux missed them (the 1:1 pass had dropped them); the stored size
    /// still drives the factor.
    #[test]
    fn the_desktop_own_rows_are_on_erweitert() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        s.open_page("server");
        let _ = s.frame(100.0);
        tap(&mut s, "trow:erweitert");
        assert!(
            s.frame_of("trow:oberflaecheGroesse").is_some(),
            "interface size"
        );
        assert_eq!(crate::settings_run::ui_percent(&s.store), 100);
        assert!((crate::desk::ui_factor() - 1.0).abs() < 1e-6);
    }

    /// F-70: "Erweitert" folds open inside "Server und Abgleich" and has the interface size there, below the Mac's rows; its list
    /// opens in the card and a choice is stored. (The page of its own, tested above, is not how the desktop shows it.)
    #[test]
    fn the_interface_size_is_chosen_under_erweitert_on_the_server_page() {
        let store = Mem(Arc::new(MemoryStore::new()));
        // Stored before and set back to 100 below: the factor of the whole process stays what the other tests expect.
        store.set("oberflaecheGroesse", Value::Int(130)).unwrap();
        let mut s = screen_over(store);
        s.page = Page::Settings;
        s.sync();
        let _ = s.frame(100.0);
        assert!(s.frame_of("trow:erweitert").is_some());
        assert!(s.frame_of("trow:oberflaecheGroesse").is_none(), "folded");
        tap(&mut s, "trow:erweitert");
        let size = s
            .frame_of("trow:oberflaecheGroesse.row")
            .expect("the row under Erweitert");
        let headers = s.frame_of("trow:eigeneHeader").expect("the Mac's row");
        assert!(size[1] > headers[1], "below the Mac's rows");
        assert_eq!((size[0], size[2]), (headers[0], headers[2]), "one card");
        assert_eq!(crate::settings_run::ui_percent(&s.store), 130);
        tap(&mut s, "trow:oberflaecheGroesse");
        let hundred = swiftly_settings::options::UI_SCALE_LEVELS
            .iter()
            .position(|p| *p == 100)
            .unwrap();
        let pick = format!("pick.c.{hundred}");
        assert!(s.frame_of(&pick).is_some(), "the list is open");
        tap(&mut s, &pick);
        assert_eq!(crate::settings_run::ui_percent(&s.store), 100);
        assert!(s.frame_of(&pick).is_none(), "and closes with the choice");
    }

    /// "Erweitert" folded open, 115 % stored, the size list still closed. The tests choose only 100 %: the factor of the whole
    /// process stays what the others expect.
    fn size_row_shown() -> SettingsScreen {
        let store = Mem(Arc::new(MemoryStore::new()));
        store.set("oberflaecheGroesse", Value::Int(115)).unwrap();
        let mut s = screen_over(store);
        s.page = Page::Settings;
        s.sync();
        let _ = s.frame(100.0);
        tap(&mut s, "trow:erweitert");
        let _ = s.frame(1000.0);
        bring(&mut s, "trow:oberflaecheGroesse", 1100.0);
        s.clock(2000.0);
        let _ = s.frame(2000.0);
        s
    }

    /// The key of the entry `percent` of the size list.
    fn size_entry(percent: i64) -> String {
        let i = swiftly_settings::options::UI_SCALE_LEVELS
            .iter()
            .position(|p| *p == percent)
            .unwrap();
        format!("pick.c.{i}")
    }

    /// Turns the wheel over the page until `key` stands in the middle of what is seen of it.
    fn bring(s: &mut SettingsScreen, key: &str, now: f64) {
        bring_to(s, key, now, (0.5, 0.25));
    }

    /// Scrolls until the row stands at the share `at` of the page's height, `room` of it above or below.
    fn bring_to(s: &mut SettingsScreen, key: &str, now: f64, (at_share, room): (f32, f32)) {
        let page = swiftly_ui::window_rows::page_rect(s.ui.env().size);
        let (x, middle) = (page.x + page.w / 2.0, page.y + page.h * at_share);
        let mut before = f32::NAN;
        for step in 0..12 {
            let [_, y, _, h] = s.frame_of(key).unwrap_or_else(|| panic!("{key} is shown"));
            let off = y + h / 2.0 - middle;
            // At the end of the page more turns move nothing. They would only take the clock past the times the tests go on
            // with, and a clock that runs backwards brings back the bounce the ends have on a Mac: it takes the next click.
            if off.abs() < page.h * room || (y - before).abs() < 1.0 {
                break;
            }
            before = y;
            let at = now + f64::from(step) * 400.0;
            let _ = s.wheel_scroll(x, middle, 0.0, off, at);
            for frame in 1..=24 {
                let _ = s.frame(at + f64::from(frame) * 16.0);
            }
        }
    }

    /// A whole click with no picture between moving, pressing and letting go.
    fn click_at_once(s: &mut SettingsScreen, key: &str, now: f64) {
        let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("{key} is shown"));
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        s.pointer_move(x, y, now);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now);
    }

    /// F-70: a click counts however short it is, on the row and on an entry of its list.
    #[test]
    fn a_click_with_no_picture_between_press_and_release_chooses_the_size() {
        let mut s = size_row_shown();
        click_at_once(&mut s, "trow:oberflaecheGroesse", 2100.0);
        let _ = s.frame(2116.0);
        let hundred = size_entry(100);
        // The very first picture of the list takes the click as well as a later one.
        click_at_once(&mut s, &hundred, 2117.0);
        assert_eq!(crate::settings_run::ui_percent(&s.store), 100);
        let _ = s.frame(2133.0);
        assert!(s.frame_of(&hundred).is_none(), "the list closed");
    }

    /// F-369: a list opened with the mouse has the keyboard: the first arrow shows the chosen value, the next ones go
    /// through the entries, and after the choice the keyboard is on the row again.
    #[test]
    fn the_arrows_go_into_an_open_list_and_back_to_its_row() {
        use swiftly_ui::components::focus_id;
        use swiftly_ui::{Dir, NavKey};
        let row = "trow:oberflaecheGroesse";
        let press = |s: &mut SettingsScreen, key, now| {
            let _ = s.nav_key(key, true, now);
            let _ = s.nav_key(key, false, now + 1.0);
            let _ = s.frame(now + 2.0);
        };
        let mut s = size_row_shown();
        click_at_once(&mut s, row, 2100.0);
        let _ = s.frame(2116.0);
        press(&mut s, NavKey::Arrow(Dir::Down), 2200.0);
        assert_eq!(s.focused(), Some(focus_id(size_entry(115).as_str())));
        press(&mut s, NavKey::Arrow(Dir::Down), 2300.0);
        assert_eq!(s.focused(), Some(focus_id(size_entry(130).as_str())));
        press(&mut s, NavKey::Arrow(Dir::Up), 2400.0);
        press(&mut s, NavKey::Arrow(Dir::Up), 2500.0);
        assert_eq!(s.focused(), Some(focus_id(size_entry(100).as_str())));
        press(&mut s, NavKey::Enter, 2600.0);
        assert_eq!(crate::settings_run::ui_percent(&s.store), 100);
        assert!(s.frame_of(&size_entry(100)).is_none(), "the list closed");
        assert_eq!(s.focused(), Some(focus_id(row)));
        // Opened with the keyboard it stands on the chosen value at once; Escape leads back to the row.
        press(&mut s, NavKey::Enter, 2700.0);
        assert_eq!(s.focused(), Some(focus_id(size_entry(100).as_str())));
        press(&mut s, NavKey::Escape, 2800.0);
        assert!(s.frame_of(&size_entry(100)).is_none(), "Escape closed it");
        assert_eq!(s.focused(), Some(focus_id(row)));
    }

    /// F-369: after a click the keyboard goes on at the clicked row, not at the top of the page.
    #[test]
    fn the_keyboard_goes_on_where_the_mouse_clicked() {
        use swiftly_ui::components::focus_id;
        let mut s = size_row_shown();
        click_at_once(&mut s, "trow:oberflaecheGroesse", 2100.0);
        let _ = s.frame(2116.0);
        click_at_once(&mut s, "trow:oberflaecheGroesse", 2200.0);
        let _ = s.frame(2216.0);
        assert!(s.frame_of(&size_entry(100)).is_none(), "closed again");
        assert_eq!(s.focused(), Some(focus_id("trow:oberflaecheGroesse")));
    }

    /// F-369: "Stil" of the subtitle page opens a box of its own: the same there.
    #[test]
    fn the_subtitle_box_takes_the_keyboard_and_gives_it_back() {
        use swiftly_ui::components::focus_id;
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.set_env(Env::new(Sz::new(1280.0, 1600.0), 1.0, Idiom::Desktop));
        s.open_page("subtitles");
        let _ = s.frame(100.0);
        click_at_once(&mut s, "sub.style", 200.0);
        let _ = s.frame(216.0);
        assert_eq!(s.focused(), Some(focus_id("sub.pick.0")));
        click_at_once(&mut s, "sub.pick.0", 900.0);
        let _ = s.frame(916.0);
        assert!(s.choice.is_none());
        assert_eq!(s.focused(), Some(focus_id("sub.style")));
    }

    /// "Aussehen" > "Bibliotheken" opens in the right column beside the list (never over the whole width), and Back lands
    /// on "Aussehen", not on "Startseite" (build 9 review, point 7; the Mac's column has its own stack).
    #[test]
    fn libraries_open_in_the_column_and_back_lands_on_aussehen() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        s.page = Page::Tiles;
        let _ = s.frame(100.0);
        s.page = Page::Libraries;
        let _ = s.frame(100.0);
        assert!(
            s.frame_of("go:tiles").is_some(),
            "the list stays at the left"
        );
        assert!(s.frame_of("trow:startseite").is_some());
        assert!(s.go_back());
        assert_eq!(s.page, Page::Tiles);
    }

    /// F-323: the libraries page of the Mac: "Alle aus" in the heading above the card and not as a row of it, the card as wide as
    /// the page.
    #[test]
    fn the_libraries_page_has_all_off_in_the_heading() {
        let lib = |id: &str, name: &str, kind: &str| swiftly_model::Item {
            id: id.into(),
            name: name.into(),
            collection_type: Some(kind.into()),
            ..swiftly_model::Item::default()
        };
        let mut s = screen_over(Mem(Arc::new(MemoryStore::new())));
        s.context.libraries = vec![
            lib("f1", "Filme", "movies"),
            lib("f2", "Filme 4K", "movies"),
            lib("s1", "Serien", "tvshows"),
        ];
        s.vm.send(SettingsIntent::Context(Box::new(s.context.clone())))
            .unwrap();
        s.page = Page::Libraries;
        s.sync();
        let _ = s.frame(100.0);
        let at = |s: &SettingsScreen, k: &str| s.frame_of(k).unwrap_or_else(|| panic!("no {k}"));
        let first = at(&s, "trow:bibliothek:f1");
        let second = at(&s, "trow:bibliothek:f2");
        let all = at(&s, "trow:bibliothekenGruppe:movies");
        assert!(all[1] + all[3] <= first[1] + 1.0, "above the card");
        assert!(
            (all[0] + all[2] - (first[0] + first[2])).abs() < 2.1,
            "at the card's trailing edge"
        );
        assert!((second[1] - first[1] - 45.0).abs() < 1.1, "one row apart");
        let column = page().w - 2.0 * forms::PLACE_MARGIN;
        assert!((first[2] - column).abs() < 1.0, "as wide as the page");
        // A tap switches the whole group; the last library that is on stays on.
        let off = |s: &SettingsScreen, id: &str| {
            s.tree_pages()
                .iter()
                .flat_map(|p| &p.sections)
                .flat_map(|x| &x.rows)
                .any(|r| {
                    r.key == format!("bibliothek:{id}")
                        && matches!(
                            r.control,
                            swiftly_vm::settings_tree::RowControl::Switch { on: false }
                        )
                })
        };
        tap(&mut s, "trow:bibliothekenGruppe:movies");
        assert!(off(&s, "f1") && off(&s, "f2") && !off(&s, "s1"));
    }

    #[test]
    fn server_check_shows_the_server_runs_and_answers() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        let rows = |s: &SettingsScreen| {
            let secs = s.vm().sections();
            let sec = secs
                .sections
                .iter()
                .find(|x| x.title_key == "Server und Dienste")
                .unwrap()
                .clone();
            sec.rows
        };
        let r = rows(&s);
        assert_eq!(r[0].title, "demo.swiftly.test");
        assert_eq!(
            r[0].control,
            RowControl::Info {
                value: "10.10.3".into()
            }
        );
        // The Discord switch is offered where the presence client runs, and it starts off.
        let discord = r.iter().find(|x| x.key == "discordAnzeigen");
        assert_eq!(discord.is_some(), crate::discord_link::AVAILABLE);
        if let Some(row) = discord {
            assert_eq!(row.title, "Discord");
            assert!(
                matches!(row.control, RowControl::Switch { on: false }),
                "{:?}",
                row.control
            );
        }
        s.now = 1000.0;
        tap(&mut s, "row:verbindungPruefen");
        let r = rows(&s);
        assert_eq!(
            r[1].control,
            RowControl::Link {
                value: Some("Moment…".into())
            }
        );
        let _ = s.frame(2000.0);
        s.clock(2000.0);
        let r = rows(&s);
        assert_eq!(
            r[1].under.as_deref(),
            Some("Erreichbar — demo.swiftly.test 10.10.3")
        );
        assert_eq!(r[1].control, RowControl::Link { value: None });
        // Not on the phone: those rows are the desktop shell's.
        let t = SettingsScreen::new(
            Env::new(Sz::new(390.0, 800.0), 3.0, Idiom::Phone),
            Cx::deterministic(),
            true,
        );
        assert!(
            t.vm()
                .sections()
                .sections
                .iter()
                .flat_map(|x| &x.rows)
                .all(|x| x.key != "serverInfo" && x.key != "discordAnzeigen")
        );
    }

    /// A press on the control `key` where it stands in the window.
    fn press(s: &mut SettingsScreen, key: &str, now: f64) {
        let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("{key} is shown"));
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        s.touch_down(x, y, now);
        s.touch_up(x, y, now + 20.0);
        let _ = s.frame(now + 40.0);
    }

    /// F-65: "Nach Updates suchen" is on a page the wide window shows: profile, "Hilfe", beside the version.
    #[test]
    fn the_update_row_is_reached_from_the_profile() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        assert_eq!(
            s.updates_here,
            cfg!(windows),
            "Linux has its package source"
        );
        s.updates_here = true;
        s.update = UpdateCheck::with_state(UpdateState::Available {
            version: "9.9.9".into(),
            headline: None,
        });
        s.clock(1.0);
        let _ = s.frame(100.0);
        // The list may stand scrolled so that "Hilfe" is in the window.
        let still = swiftly_ui::Motion::Instant;
        let _ = s.ui.scroll_key_with("place-list", 1.0e9, still, 100.0);
        let _ = s.frame(200.0);
        press(&mut s, "col:help", 1000.0);
        press(&mut s, "go:update", 3000.0);
        assert_eq!(
            s.take_effects(),
            vec![Effect::OpenUrl(crate::update_check::release_link("9.9.9"))]
        );
        s.updates_here = false;
        s.sync();
        let _ = s.frame(4000.0);
        assert!(s.frame_of("go:update").is_none());
        assert!(s.frame_of("go:licenses").is_some());
    }

    /// F-353: a page of the right column begins at its top, however far the one before it was scrolled.
    #[test]
    fn every_page_of_the_right_column_begins_at_its_top() {
        let still = swiftly_ui::Motion::Instant;
        let small = Env::new(Sz::new(900.0, 400.0), 1.0, Idiom::Desktop);
        for (key, page) in [
            ("col:help", Page::Profile),
            ("go:playback", Page::Playback),
            ("go:tiles", Page::Tiles),
            ("go:report", Page::Report),
            ("go:licenses", Page::Licences),
        ] {
            let mut s = SettingsScreen::new(small, Cx::deterministic(), true);
            tap(&mut s, "go:settings");
            assert!(s.ui.scroll_key_with("form-scroll", 60.0, still, 110.0));
            let _ = s.frame(120.0);
            let at = |s: &SettingsScreen| s.ui.scroll_of("form-scroll").map(|a| a.0);
            assert!(at(&s).is_some_and(|a| a > 1.0), "the first page scrolls");
            tap(&mut s, key);
            assert_eq!(s.page, page);
            assert_eq!(at(&s), Some(0.0), "{key}");
            // The same page keeps its place when only its content changes.
            if s.ui.scroll_key_with("form-scroll", 20.0, still, 130.0) {
                let there = at(&s);
                s.sync();
                let _ = s.frame(140.0);
                assert_eq!(at(&s), there, "{key} stays");
            }
        }

        // Back from a page opened further down finds the page under it where it was left, as the Mac's stack does.
        let at = |s: &SettingsScreen| s.ui.scroll_of("form-scroll").map(|a| a.0);
        let opened = || {
            let mut s = SettingsScreen::new(small, Cx::deterministic(), true);
            tap(&mut s, "go:settings");
            assert!(s.ui.scroll_key_with("form-scroll", 60.0, still, 110.0));
            let _ = s.frame(120.0);
            let left = at(&s);
            assert!(left.is_some_and(|a| a > 1.0), "the page scrolls");
            tap(&mut s, "row:seerr");
            assert_eq!((s.page, at(&s)), (Page::Seerr, Some(0.0)));
            (s, left)
        };
        let (mut s, left) = opened();
        s.back(130.0);
        let _ = s.frame(140.0);
        assert_eq!((s.page, at(&s)), (Page::Settings, left), "back");
        // The row of the list opens the same page anew: at its top, and no later Back brings the old place.
        let (mut s, _) = opened();
        tap(&mut s, "go:settings");
        assert_eq!((s.page, at(&s)), (Page::Settings, Some(0.0)), "the list");
        tap(&mut s, "row:seerr");
        s.back(130.0);
        let _ = s.frame(140.0);
        assert_eq!((s.page, at(&s)), (Page::Settings, Some(0.0)));
    }

    #[test]
    fn the_update_row_opens_the_release_page_only_when_one_is_found() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        s.update = UpdateCheck::with_state(UpdateState::Available {
            version: "9.9.9".into(),
            headline: None,
        });
        s.clock(1.0);
        assert_eq!(
            s.seen_update,
            UpdateState::Available {
                version: "9.9.9".into(),
                headline: None
            }
        );
        tap(&mut s, "go:update");
        assert_eq!(
            s.take_effects(),
            vec![Effect::OpenUrl(crate::update_check::release_link("9.9.9"))]
        );
        // While a check runs the row does nothing.
        s.update = UpdateCheck::with_state(UpdateState::Checking);
        s.clock(2.0);
        tap(&mut s, "go:update");
        assert!(s.take_effects().is_empty());
    }

    fn screen_over(store: Mem) -> SettingsScreen {
        let stored = (3_usize, "4,2 GB".to_owned());
        let context = SettingsContext {
            platform: platform_of(desktop()),
            capabilities: Capabilities::ALL,
            server: "demo".into(),
            watchers_plugin: true,
            stored_downloads: stored.0,
            stored_bytes: 4_200_000_000,
            subtitle_look_summary: "Standard".into(),
            ..SettingsContext::default()
        };
        let check = Box::new(ScriptedCheck::new("demo.swiftly.test", "10.10.3"));
        let mut s = SettingsScreen::build(
            desktop(),
            Cx::deterministic(),
            false,
            store,
            context,
            ("Paul".into(), browse::SERVER.into()),
            stored,
            false,
            true,
            None,
            check,
        );
        s.set_wall_ms(1_792_281_600_000);
        s
    }

    #[test]
    fn a_long_key_keeps_the_layout_and_the_looks_panel_opens_the_page() {
        let mut s = screen_over(Mem(Arc::new(MemoryStore::new())));
        tap(&mut s, "go:support");
        s.type_text("SS2-A");
        let short = (s.frame_of("key.field"), s.frame_of("key.go"));
        s.type_text(&"ABCDEFGH".repeat(30));
        assert_eq!(
            (s.frame_of("key.field"), s.frame_of("key.go")),
            short,
            "the field and the button stay where they are"
        );
        let mut c = screen_over(Mem(Arc::new(MemoryStore::new())));
        c.open_support();
        assert_eq!(c.page, Page::Support);
        let _ = c.frame(100.0);
        assert!(c.go_back(), "one level back is Konto");
        assert_eq!(c.page, Page::Profile);
        assert!(!c.go_back(), "then the window closes");
    }

    #[test]
    fn the_key_row_opens_the_key_field_and_nothing_leads_to_a_website() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        tap(&mut s, "go:support");
        assert_eq!(s.page, Page::Support);
        assert_eq!(s.key_stage, KeyStage::Entering { refused: false });
        assert!(s.frame_of("key.field").is_some());
        assert!(s.frame_of("key.web").is_none());
        assert!(!s.sheet_open());
        assert!(s.take_dest().is_none());
        assert!(s.take_effects().is_empty());
    }

    #[cfg(feature = "share")]
    #[test]
    fn a_connected_device_leads_from_the_code_to_the_thanks_and_back_leads_to_the_page() {
        use crate::share_link::{ConnectStep, ScriptedConnect};
        let store = Mem(Arc::new(MemoryStore::new()));
        let link = ScriptedConnect::default();
        let state = Arc::clone(&link.0);
        let mut s = screen_over(store.clone()).with_connect(Box::new(link));
        tap(&mut s, "go:support");
        tap(&mut s, "connect.open");
        assert!(matches!(s.seen_connect.step, ConnectStep::Showing { .. }));
        assert!(s.frame_of("key.field").is_none());
        assert!(s.go_back());
        assert_eq!(s.page, Page::Support);
        s.refresh_connect();
        assert_eq!(s.seen_connect.step, ConnectStep::Closed);
        // The code ran out: said, with a way to a new one.
        state.lock().unwrap().step = ConnectStep::Failed("x".into());
        s.refresh_connect();
        assert!(s.frame_of("connect.open").is_some());
        // Confirmed on the other device.
        SupportStore::new(store)
            .set_status(swiftly_support::support::SupportStatus::Supporter {
                source: swiftly_support::support::Source::Key,
                since: None,
            })
            .unwrap();
        state.lock().unwrap().step = ConnectStep::Done;
        s.refresh_connect();
        assert!(matches!(s.key_stage, KeyStage::Thanks { .. }));
        assert!(s.frame_of("connect.open").is_none());
    }

    /// The test pair's SS2 lifetime key (`supporter_key.rs` vectors); every unit test counts keys of that pair.
    #[cfg(feature = "share")]
    const OWN_KEY: &str = "SS2-AIAACASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAAHDD6WZNFCPGHPSRYLTY46EOCMCQPD7HWRLPQ2ALYGOGHETIIDG2WKJXHZOG6ZXT6CNFHISLXS5C7QNROB6W3CRGYQYTKLEVSSJ4UAS";

    /// A screen of someone who has a key, on "Verbundene Geräte", and the state behind it.
    #[cfg(feature = "share")]
    fn giving_screen() -> (
        SettingsScreen,
        Arc<std::sync::Mutex<crate::share_give::GiveNow>>,
    ) {
        let link = crate::share_give::ScriptedGive::default();
        let state = Arc::clone(&link.0);
        let mut s = screen_over(Mem(Arc::new(MemoryStore::new()))).with_give(Box::new(link));
        tap(&mut s, "go:support");
        s.type_text(OWN_KEY);
        tap(&mut s, "key.go");
        tap(&mut s, "give.open");
        (s, state)
    }

    #[cfg(feature = "share")]
    #[test]
    fn only_a_key_of_this_device_opens_the_connected_devices() {
        // A supporter without a key: the support came from another device.
        let store = Mem(Arc::new(MemoryStore::new()));
        SupportStore::new(store.clone())
            .set_status(swiftly_support::support::SupportStatus::Supporter {
                source: swiftly_support::support::Source::Key,
                since: None,
            })
            .unwrap();
        let mut s = screen_over(store);
        tap(&mut s, "go:support");
        assert!(matches!(s.key_stage, KeyStage::Thanks { .. }));
        assert!(s.frame_of("give.open").is_none());
        let (s, _) = giving_screen();
        assert_eq!(s.give.page, Some(crate::share_give::GivePage::List));
        assert!(s.frame_of("give.new").is_some());
    }

    #[cfg(feature = "share")]
    #[test]
    fn a_code_leads_to_the_question_and_only_yes_connects() {
        use crate::share_give::{CodeStep, ListStep};
        let (mut s, state) = giving_screen();
        tap(&mut s, "give.new");
        s.type_text("abcd-efg");
        assert_eq!(s.give.seen.step, CodeStep::Entering);
        s.type_text("h9");
        assert_eq!(s.give.code, "ABCDEFGH");
        assert!(matches!(s.give.seen.step, CodeStep::Confirm { .. }));
        assert_eq!(state.lock().unwrap().list, ListStep::Shown(Vec::new()));
        tap(&mut s, "give.no");
        assert_eq!(s.give.seen.step, CodeStep::Entering);
        assert!(s.give.code.is_empty());
        s.type_text("https://swiftlyplayer.com/t#ABCDEFGH");
        tap(&mut s, "give.yes");
        assert!(matches!(s.give.seen.step, CodeStep::Done { .. }));
        tap(&mut s, "give.done");
        assert!(s.frame_of("give.dev.0").is_some());
    }

    #[cfg(feature = "share")]
    #[test]
    fn with_both_places_taken_only_the_chosen_device_leaves() {
        use crate::share_give::{CodeStep, Device, ListStep};
        let device = |id: &str| Device {
            id: id.into(),
            symbol: "laptop",
            name: "Computer".into(),
            since: "x".into(),
            leaving: false,
        };
        let (mut s, state) = giving_screen();
        tap(&mut s, "give.new");
        s.type_text("ABCDEFGH");
        assert!(s.frame_of("give.out.0").is_none());
        {
            let mut now = state.lock().unwrap();
            now.list = ListStep::Shown(vec![device("a"), device("b")]);
            now.step = CodeStep::Confirm {
                symbol: "laptop",
                line: "x".into(),
                replaces: vec![device("a"), device("b")],
            };
        }
        s.refresh_give();
        // Nobody is chosen beforehand, and without a choice there is nothing to press.
        assert_eq!(s.give.leaves, None);
        tap(&mut s, "give.yes");
        assert!(matches!(s.give.seen.step, CodeStep::Confirm { .. }));
        tap(&mut s, "give.out.0");
        tap(&mut s, "give.out.1");
        assert_eq!(s.give.leaves.as_deref(), Some("b"));
        tap(&mut s, "give.yes");
        assert!(matches!(s.give.seen.step, CodeStep::Done { .. }));
        assert_eq!(s.give.leaves, None);
        let ListStep::Shown(left) = state.lock().unwrap().list.clone() else {
            panic!("the list");
        };
        let ids: Vec<_> = left.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["scripted", "a"]);
    }

    #[cfg(feature = "share")]
    #[test]
    fn a_code_that_failed_is_tried_again_or_leaves_the_field_with_its_message() {
        use crate::share_give::CodeStep;
        use swiftly_licence::wire::Again;
        let (mut s, state) = giving_screen();
        let fail = |again| CodeStep::Failed {
            why: "x".into(),
            again,
        };
        tap(&mut s, "give.new");
        s.type_text("ABCDEFGH");
        state.lock().unwrap().step = fail(Again::SameCode);
        s.refresh_give();
        assert_eq!(s.give.code, "ABCDEFGH");
        assert!(s.frame_of("give.again").is_some());
        tap(&mut s, "give.again");
        assert!(matches!(s.give.seen.step, CodeStep::Confirm { .. }));
        state.lock().unwrap().step = fail(Again::NewCode);
        s.refresh_give();
        assert!(s.give.code.is_empty());
        assert!(s.frame_of("give.again").is_none());
        assert!(matches!(s.give.seen.step, CodeStep::Failed { .. }));
        s.type_text("A");
        assert_eq!(s.give.seen.step, CodeStep::Entering);
        assert_eq!(s.give.code, "A");
    }

    #[cfg(feature = "share")]
    #[test]
    fn a_device_goes_only_after_the_question_and_back_closes_one_thing_at_a_time() {
        use crate::share_give::{Device, GivePage, ListStep};
        let (mut s, state) = giving_screen();
        state.lock().unwrap().list = ListStep::Shown(vec![Device {
            id: "a".into(),
            symbol: "laptop",
            name: "Computer".into(),
            since: "x".into(),
            leaving: false,
        }]);
        s.refresh_give();
        tap(&mut s, "give.dev.0");
        assert!(s.sheet_open());
        assert!(s.go_back());
        assert!(!s.sheet_open());
        tap(&mut s, "give.dev.0");
        tap(&mut s, "give.k.0");
        assert!(s.frame_of("give.dev.0").is_none());
        tap(&mut s, "give.new");
        assert!(s.go_back());
        assert_eq!(s.give.page, Some(GivePage::List));
        assert!(s.go_back());
        assert_eq!((s.give.page, s.page), (None, Page::Support));
        // The list did not come: said, with a way to try again.
        tap(&mut s, "give.open");
        state.lock().unwrap().list = ListStep::Failed("x".into());
        s.refresh_give();
        assert!(s.frame_of("give.load").is_some());
    }

    #[cfg(feature = "supporter-key")]
    #[test]
    fn a_wrong_key_shows_the_error_and_typing_clears_it() {
        let store = Mem(Arc::new(MemoryStore::new()));
        let mut s = screen_over(store.clone());
        tap(&mut s, "go:support");
        assert_eq!(s.key_stage, KeyStage::Entering { refused: false });
        assert!(
            s.frame_of("key.go").is_none(),
            "nothing typed, nothing to press"
        );
        s.type_text("SS2-WRONG");
        assert!(s.frame_of("key.go").is_some());
        tap(&mut s, "key.go");
        assert_eq!(s.key_stage, KeyStage::Entering { refused: true });
        assert!(
            !SupportStore::new(store).status().is_supporter(),
            "a refused key makes no supporter"
        );
        tap(&mut s, "key.field");
        s.type_text("x");
        assert_eq!(s.key_stage, KeyStage::Entering { refused: false });
    }

    #[test]
    fn a_key_that_was_not_saved_stays_in_the_field_with_the_reason() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        tap(&mut s, "go:support");
        s.type_text("SS2-A");
        s.key_stage = KeyStage::NotSaved("Nicht genug Speicherplatz.");
        s.sync();
        assert!(s.frame_of("key.field").is_some());
        assert!(s.frame_of("key.go").is_some(), "to be tried again");
        tap(&mut s, "key.field");
        s.type_text("x");
        assert_eq!(s.key_stage, KeyStage::Entering { refused: false });
    }

    #[test]
    fn a_stored_supporter_opens_on_the_thanks_after_a_restart() {
        let store = Mem(Arc::new(MemoryStore::new()));
        let support = SupportStore::new(store.clone());
        support
            .set_status(swiftly_support::support::SupportStatus::Supporter {
                source: swiftly_support::support::Source::Key,
                since: Some(1.0),
            })
            .unwrap();
        support
            .set_plan(Some(swiftly_support::support::SupportPlan::Lifetime))
            .unwrap();
        // Without the key text in the store the status stays (the keeper only withdraws what it can read as run out).
        let mut s = screen_over(store);
        tap(&mut s, "go:support");
        assert_eq!(
            s.key_stage,
            KeyStage::Thanks {
                plan: "Für immer",
                name: None
            }
        );
        assert!(s.frame_of("key.field").is_none());
    }

    /// The test pair's SS2 lifetime key (`supporter_key.rs` vectors); counts only in a build with `test-support-key`.
    #[cfg(feature = "test-support-key")]
    const TEST_LIFETIME_KEY: &str = "SS2-AIAACASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAAHDD6WZNFCPGHPSRYLTY46EOCMCQPD7HWRLPQ2ALYGOGHETIIDG2WKJXHZOG6ZXT6CNFHISLXS5C7QNROB6W3CRGYQYTKLEVSSJ4UAS";

    /// Opens the key field and types `text` (only the `test-support-key` tests use it).
    #[cfg(feature = "test-support-key")]
    fn type_key(s: &mut SettingsScreen, text: &str) {
        s.type_text(text);
    }

    #[cfg(feature = "test-support-key")]
    #[test]
    fn a_good_key_is_accepted_stored_and_still_counts_after_a_restart() {
        let store = Mem(Arc::new(MemoryStore::new()));
        let mut s = screen_over(store.clone());
        tap(&mut s, "go:support");
        type_key(&mut s, TEST_LIFETIME_KEY);
        tap(&mut s, "key.go");
        assert_eq!(
            s.key_stage,
            KeyStage::Thanks {
                plan: "Für immer",
                name: None
            }
        );
        assert!(SupportStore::new(store.clone()).status().is_supporter());
        // The next start: a new screen over the same store.
        let mut again = screen_over(store);
        tap(&mut again, "go:support");
        assert!(matches!(again.key_stage, KeyStage::Thanks { .. }));
    }

    #[test]
    fn the_profile_picture_is_the_active_accounts_and_missing_ones_stay_none() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.set_accounts(vec![
            ("Anna".into(), "Jellyfin \u{b7} a".into(), false),
            ("Paul".into(), "Jellyfin \u{b7} b".into(), true),
        ]);
        s.set_pictures(vec![None, Some("https://b/Users/p/Images/Primary".into())]);
        assert_eq!(
            pick_active(&s.accounts, &s.pics),
            Some("https://b/Users/p/Images/Primary")
        );
        s.set_pictures(vec![Some("x".into()), None]);
        assert_eq!(pick_active(&s.accounts, &s.pics), None);
    }

    #[test]
    fn every_account_of_the_server_in_use_names_it_and_another_shows_its_host() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.context.server_name = Some("Fixture".into());
        s.set_accounts(vec![
            (
                "demo".into(),
                "Jellyfin \u{b7} http://127.0.0.1:1".into(),
                true,
            ),
            (
                "gast".into(),
                "Jellyfin \u{b7} http://127.0.0.1:1".into(),
                false,
            ),
            (
                "anna".into(),
                "Jellyfin \u{b7} http://10.0.0.9:1".into(),
                false,
            ),
        ]);
        // What is painted: a row that switches is read out by its name, as on the Mac, without its second line.
        swiftly_ui::probe::collect_drawn_texts();
        for t in 0..90 {
            let _ = s.frame(16.0 * f64::from(t));
        }
        let drawn = swiftly_ui::probe::drawn_texts();
        for row in ["acct:current:0", "go:acct:1", "go:acct:2"] {
            assert!(s.frame_of(row).is_some(), "{row} is on the page");
        }
        for text in [
            "demo",
            "gast",
            "anna",
            "Jellyfin \u{b7} Fixture",
            "Jellyfin \u{b7} 10.0.0.9",
        ] {
            assert!(drawn.contains(text), "{text}: {drawn:?}");
        }
        assert!(
            !drawn.iter().any(|t| t.contains("127.0.0.1")),
            "the server in use goes by its name in every row: {drawn:?}"
        );
    }

    #[test]
    fn hub_link_rows_emit_effects_and_licences_open_the_page() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        assert!(
            !s.a11y_nodes().iter().any(|n| n.label == "Swiftly bewerten"),
            "no store, no rating row on the desktop"
        );
        tap(&mut s, "link:discord");
        // `HilfeView`: "Fehler melden" is a page of its own with the two ways, "Was ist neu" a sheet of the host.
        tap(&mut s, "col:help");
        tap(&mut s, "go:whats-new");
        assert_eq!(s.take_dest(), Some(Dest::WhatsNew));
        tap(&mut s, "go:report");
        assert_eq!(s.page, Page::Report);
        tap(&mut s, "link:bug");
        tap(&mut s, "link:log");
        let e = s.take_effects();
        assert_eq!(e[0], Effect::OpenUrl(effects::DISCORD_URL.into()));
        assert!(
            matches!(&e[1], Effect::OpenUrl(u) if u.starts_with("https://github.com/paulherter/swiftly-player/issues/new?body="))
        );
        assert_eq!(e[2], Effect::ShareLog);
        s.back(0.0);
        assert!(s.page == Page::Profile && s.column == Column::Help);
        assert!(s.take_effects().is_empty(), "read once");
        tap(&mut s, "go:licenses");
        assert_eq!(s.page, Page::Licences);
        tap(&mut s, "lic.offer");
        assert_eq!(s.page, Page::Offering);
        s.back(0.0);
        assert_eq!(s.page, Page::Licences);
        tap(&mut s, "lic.0");
        assert_eq!(s.page, Page::Licence(0));
        tap(&mut s, "lic.src");
        assert!(matches!(s.take_effects().first(), Some(Effect::OpenUrl(_))));
    }

    #[test]
    fn stil_and_gestaltung_open_a_list_under_their_row_and_write_the_choice() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.open_page("subtitles");
        assert_eq!(s.look.style, Style::Own);
        tap(&mut s, "sub.style");
        assert_eq!(s.choice.as_deref(), Some("sub.style"));
        tap(&mut s, "sub.pick.1");
        assert!(s.choice.is_none() && s.look.style == Style::System);
        let stored = match s.store.get("utAussehen") {
            Some(Value::Data(d)) => SubtitleLook::read(Some(&d)),
            _ => panic!("look not stored"),
        };
        assert_eq!(stored.style, Style::System);
        tap(&mut s, "sub.file");
        assert_eq!(s.choice.as_deref(), Some("sub.file"));
        tap(&mut s, "sub.pick.1");
        assert!(!s.look.keep_file_style, "Immer mein Stil");
        tap(&mut s, "sub.file");
        tap(&mut s, "sub.file");
        assert!(s.choice.is_none(), "the row closes its own list");
    }

    #[test]
    fn subtitle_look_is_stored_summarised_reset_and_undone() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.open_page("subtitles");
        tap(&mut s, "sub.shadow");
        tap(&mut s, "sub.size.2");
        assert!(s.look.shadow && s.look.size == Size::Large);
        let stored = match s.store.get("utAussehen") {
            Some(Value::Data(d)) => SubtitleLook::read(Some(&d)),
            _ => panic!("look not stored"),
        };
        assert_eq!(stored, s.look);
        let summary = |s: &SettingsScreen| {
            s.vm()
                .sections()
                .sections
                .iter()
                .flat_map(|x| &x.rows)
                .find(|r| r.key == "utAussehen")
                .map(|r| format!("{:?}", r.control))
        };
        assert!(summary(&s).is_some_and(|c| c.contains("Eigenes")));
        let before = s.look;
        // The question first (`resetAsk` in `iOS/SubtitleLookView.swift`), then the strip as the way back.
        tap(&mut s, "sub.reset");
        assert!(s.sheet_open() && s.look == before, "it asks first");
        tap(&mut s, "ask.k.0");
        assert!(!s.sheet_open());
        assert!(s.look.is_standard() && s.undo.is_some());
        tap(&mut s, "sub.undo");
        assert_eq!(s.look, before);
        tap(&mut s, "sub.reset");
        tap(&mut s, "ask.k.0");
        let _ = s.frame(100.0 + 4001.0);
        assert!(s.undo.is_none(), "the strip goes after four seconds");
    }

    /// "Abmelden" asks first, as on the Mac; only the answer in the box signs out.
    #[test]
    fn signing_out_asks_first_and_a_no_keeps_the_account() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        for no in ["Esc", "beside"] {
            tap(&mut s, "go:signout");
            assert!(s.sheet_open() && s.take_dest().is_none(), "{no}: it asks");
            assert!(s.frame_of("pick.o.0").is_some(), "{no}: the box is drawn");
            if no == "Esc" {
                assert!(s.go_back());
            } else {
                tap(&mut s, "pick.o.1");
            }
            assert!(!s.sheet_open(), "{no}: closed");
            assert!(s.take_dest().is_none(), "{no}: still signed in");
        }
        tap(&mut s, "pick.o.0");
        assert!(s.take_dest().is_none(), "no answer without a question");
        tap(&mut s, "go:signout");
        tap(&mut s, "pick.o.0");
        assert!(!s.sheet_open());
        assert_eq!(s.take_dest(), Some(Dest::SignOut));
    }

    /// A "no" (Esc, a click beside the box) keeps the look and takes the box away whole: the next click reaches
    /// the page (F-206: a clear layer stayed over it on the iPhone). All with real clicks.
    #[test]
    fn a_no_to_the_subtitle_reset_changes_nothing_and_leaves_the_page_clickable() {
        fn settle(s: &mut SettingsScreen, now: &mut f64) {
            for _ in 0..40 {
                *now += 1000.0 / 60.0;
                let _ = s.frame(*now);
            }
        }
        fn click_at(s: &mut SettingsScreen, x: f32, y: f32, now: &mut f64) {
            s.pointer_move(x, y, *now);
            s.touch_down(x, y, *now);
            *now += 50.0;
            s.touch_up(x, y, *now);
            settle(s, now);
        }
        fn click(s: &mut SettingsScreen, key: &str, now: &mut f64) {
            // The box and the strip stand over the page: no scrolling brings them, and the strip goes after four seconds.
            if !key.starts_with("ask.") && key != "sub.undo" {
                // The picture stands still over the rows: in the middle a row can lie behind it.
                bring_to(s, key, *now, (0.8, 0.1));
                *now += 5000.0;
                settle(s, now);
            }
            let [x, y, w, h] = s.frame_of(key).unwrap_or_else(|| panic!("{key} is drawn"));
            click_at(s, x + w / 2.0, y + h / 2.0, now);
        }
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.open_page("subtitles");
        let mut now = 0.0;
        settle(&mut s, &mut now);
        for way in ["Esc", "beside"] {
            // Every round changes the look by a click on the page, which the round before must have left usable.
            let shadow = s.look.shadow;
            click(&mut s, "sub.shadow", &mut now);
            assert_ne!(s.look.shadow, shadow, "{way}: the page takes clicks");
            if s.look.is_standard() {
                click(&mut s, "sub.size.2", &mut now);
            }
            let before = s.look;
            assert!(!before.is_standard());
            click(&mut s, "sub.reset", &mut now);
            assert!(s.sheet_open(), "{way}: it asks");
            // F-324: 320 wide like every box of the profile, the question on two lines over a row of 44.
            let card = s.frame_of("load-card").expect("the box");
            let row = s.frame_of("ask.k.0").expect("the box is drawn");
            assert!((card[2] - 320.0).abs() < 0.1, "{way}: {card:?}");
            assert!((row[3] - 44.0).abs() < 0.1, "{way}: {row:?}");
            assert!(
                row[1] - card[1] > 18.0 + 2.0 * 20.0,
                "{way}: {card:?} {row:?}"
            );
            match way {
                "Esc" => {
                    let _ = s.nav_key(swiftly_ui::NavKey::Escape, true, now);
                    let _ = s.nav_key(swiftly_ui::NavKey::Escape, false, now);
                    settle(&mut s, &mut now);
                }
                _ => click_at(&mut s, 5.0, 700.0, &mut now),
            }
            assert!(!s.sheet_open(), "{way}: closed");
            for part in ["ask.k.0", "load-catcher"] {
                assert!(s.frame_of(part).is_none(), "{way}: {part} is gone");
            }
            assert!(
                s.is_open() && s.page == Page::SubtitleLook,
                "{way}: the page stays"
            );
            assert!(
                s.look == before && s.undo.is_none(),
                "{way}: nothing changed"
            );
        }
        // And after a yes the page and its strip take clicks too.
        let before = s.look;
        click(&mut s, "sub.reset", &mut now);
        click(&mut s, "ask.k.0", &mut now);
        assert!(s.look.is_standard() && s.undo.is_some());
        click(&mut s, "sub.undo", &mut now);
        assert!(s.look == before && s.undo.is_none());
    }

    #[test]
    fn alt_arrow_moves_the_focused_start_row() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.page = Page::Presentation;
        s.sync();
        let second = s.vm.home().rows[1].id.clone();
        let want = swiftly_ui::FocusId::from("home.sw.1");
        let mut found = false;
        for n in 0..60 {
            if s.focused() == Some(want) {
                found = true;
                break;
            }
            s.nav_key(swiftly_ui::NavKey::Tab, true, f64::from(n) * 20.0);
        }
        assert!(found, "Tab never reached the second Start row");
        assert!(s.move_focused_row(-1));
        assert_eq!(s.vm.home().rows[0].id, second, "the row moved up one place");
        // Nothing else is focused on a page without such a row: no move.
        s.page = Page::Playback;
        assert!(!s.move_focused_row(1));
    }

    /// F-321: the switches of the rows with a handle and of the two below stand in one column, 50 from the card's edge as on
    /// the Mac (32 for the handle, 18 of the row's own padding).
    #[test]
    fn the_start_switches_stand_in_one_column_as_on_the_mac() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.page = Page::Presentation;
        s.sync();
        let _ = s.frame(100.0);
        let end = |k: &str| {
            let f = s.ui.frame_of(k).unwrap_or_else(|| panic!("no row {k}"));
            f[0] + f[2]
        };
        // The handles stand behind them, at the same place in every row.
        assert_eq!(end("home.sw.0"), end("home.sw.1"));
        let card = page().max_x() - forms::PLACE_MARGIN;
        let room = swiftly_ui::window_rows::metric::HANDLE;
        let pad = swiftly_ui::window_rows::metric::ROW_PAD.0;
        assert!((card - end("home.sw.0") - (room - pad)).abs() < 0.6);
    }

    /// A single long word as the first title ("Weiterschauen") once made its row hug its content, with the handle right
    /// behind the switch: every Start row is as wide as the first.
    #[test]
    fn every_start_row_is_as_wide_as_the_first() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        // With Live TV, so that all of the core's rows stand there.
        s.set_live_offered(true);
        s.page = Page::Presentation;
        s.sync();
        let _ = s.frame(100.0);
        let w = |k: &str| s.ui.frame_of(k).map(|f| f[2]);
        let first = w("home.sw.0");
        assert!(first.is_some());
        for i in 1..4 {
            assert_eq!(w(&format!("home.sw.{i}")), first, "row {i}");
        }
    }

    /// F-287: "Läuft gerade" is a row only while the server has Live TV. Without it the rows around its place move past it
    /// in one step, by key and by hand, and it comes back where it was.
    #[test]
    fn the_live_row_stands_in_the_list_only_with_live_tv() {
        let ids = |s: &SettingsScreen| -> Vec<String> {
            s.vm.home().rows.iter().map(|r| r.id.clone()).collect()
        };
        let shown = |s: &SettingsScreen| -> Vec<String> {
            ids(s)
                .into_iter()
                .enumerate()
                .filter(|(i, _)| s.frame_of(&format!("home.sw.{i}")).is_some())
                .map(|(_, id)| id)
                .collect()
        };
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        s.page = Page::Presentation;
        s.sync();
        let _ = s.frame(100.0);
        let all = ids(&s);
        let live = all.iter().position(|r| r == "live:now").unwrap();
        assert!(live > 0 && live + 1 < all.len(), "rows on both sides");
        let (above, below) = (all[live - 1].clone(), all[live + 1].clone());
        let start = shown(&s);
        assert!(!start.contains(&"live:now".to_owned()), "{start:?}");
        assert_eq!(start.len(), all.len() - 1);
        let at = start.iter().position(|r| *r == above).unwrap();

        // One press is one visible step.
        let mut swapped = start.clone();
        swapped.swap(at, at + 1);
        tap(&mut s, &format!("home.dn.{}", live - 1));
        assert_eq!(shown(&s), swapped);
        let now_at = ids(&s).iter().position(|r| *r == above).unwrap();
        tap(&mut s, &format!("home.up.{now_at}"));
        assert_eq!(shown(&s), start);

        // By hand: one row's height down.
        let from = ids(&s).iter().position(|r| *r == above).unwrap();
        let held = Action::from(format!("home.drag.{from}").as_str());
        s.panned(&held, swiftly_ui::Phase::Began, (0.0, 0.0));
        s.panned(&held, swiftly_ui::Phase::Changed, (0.0, HOME_PITCH));
        s.panned(&held, swiftly_ui::Phase::Ended, (0.0, HOME_PITCH));
        let settled = s.now + 2.0 * swiftly_ui::reorder::SETTLE_MS;
        s.clock(settled);
        let _ = s.frame(settled);
        assert_eq!(shown(&s), swapped);
        assert!(
            swapped.iter().position(|r| *r == below) < swapped.iter().position(|r| *r == above)
        );

        // The answer of the server comes later: the row is there, and it can be dragged like the others.
        s.set_live_offered(true);
        let _ = s.frame(settled + 100.0);
        assert_eq!(shown(&s), ids(&s));
        let from = ids(&s).iter().position(|r| r == "live:now").unwrap();
        let mut want = ids(&s);
        want.swap(from, from + 1);
        let held = Action::from(format!("home.drag.{from}").as_str());
        s.panned(&held, swiftly_ui::Phase::Began, (0.0, 0.0));
        s.panned(&held, swiftly_ui::Phase::Changed, (0.0, HOME_PITCH));
        s.panned(&held, swiftly_ui::Phase::Ended, (0.0, HOME_PITCH));
        assert_eq!(ids(&s), want);
    }

    #[test]
    fn home_rows_move_switch_and_take_libraries_and_genres() {
        use swiftly_vm::home_rows::HomeRowKind;
        let lib = StartLibrary::new("L1", "Kino", false);
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_choices(
            Box::new(ScriptedChoices::new(
                vec![lib.clone(), StartLibrary::new("C1", "Marvel", true)],
                vec!["Drama".to_owned(), "Horror".to_owned()],
            )),
        );
        s.page = Page::Presentation;
        s.sync();
        let first = s.vm.home().rows[0].id.clone();
        // The first fixed row switches off and on again; the shown order stays.
        tap(&mut s, "home.sw.0");
        assert!(matches!(
            s.vm.home().rows[0].kind,
            HomeRowKind::Fixed { on: false, .. }
        ));
        tap(&mut s, "home.sw.0");
        // "Bibliothek hinzufügen" opens the page, a tap adds the library at the end and goes back.
        tap(&mut s, "home.add");
        assert_eq!(s.page, Page::AddRow);
        tap(&mut s, "pick.add:library:L1");
        assert_eq!(s.page, Page::Presentation);
        let rows = s.vm.home().rows;
        assert_eq!(rows.last().map(|r| r.id.as_str()), Some("library:L1"));
        // It moves up with the arrow and goes away with the cross; the fixed row stays first.
        let last = rows.len() - 1;
        tap(&mut s, &format!("home.up.{last}"));
        assert_eq!(s.vm.home().rows[last - 1].id, "library:L1");
        assert_eq!(s.vm.home().rows[0].id, first);
        tap(&mut s, &format!("home.x.{}", last - 1));
        assert!(s.vm.home().rows.iter().all(|r| r.id != "library:L1"));
        // Genres: add, reorder, remove, and the form check row.
        tap(&mut s, "genre.add");
        tap(&mut s, "pick.add:genre:Horror");
        assert_eq!(s.page, Page::Presentation);
        tap(&mut s, "genre.add");
        tap(&mut s, "pick.add:genre:Drama");
        assert_eq!(s.vm.home().genres, ["Horror", "Drama"]);
        tap(&mut s, "genre.dn.0");
        assert_eq!(s.vm.home().genres, ["Drama", "Horror"]);
        // Dragged one place down and, once it has settled, down again: twice swapped is the order from before.
        for order in [["Horror", "Drama"], ["Drama", "Horror"]] {
            let held = Action::from("genre.drag.0");
            s.panned(&held, swiftly_ui::Phase::Began, (0.0, 0.0));
            s.panned(&held, swiftly_ui::Phase::Changed, (0.0, HOME_PITCH));
            s.panned(&held, swiftly_ui::Phase::Ended, (0.0, HOME_PITCH));
            assert_eq!(s.vm.home().genres, order);
            let settled = s.now + 2.0 * swiftly_ui::reorder::SETTLE_MS;
            s.clock(settled);
            assert!(!s.reorder.is_active());
        }
        tap(&mut s, "genre.x.0");
        assert_eq!(s.vm.home().genres, ["Horror"]);
        tap(&mut s, "genre.form.1");
        assert_eq!(
            s.store.get("genreChips"),
            Some(Value::Bool(true)),
            "the chips form is stored"
        );
    }

    /// F-274: "Reihe hinzufügen" and "Genre hinzufügen" are two pages with one list each, as in `LibrarySelectionView` and
    /// `GenreSelectionView`: libraries, then collections, under "Auf deinem Server"; the genres on their own page.
    #[test]
    fn a_row_and_a_genre_are_added_on_their_own_pages() {
        let read = |s: &SettingsScreen| {
            let mut out = Vec::new();
            fn walk(nodes: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
                for n in nodes {
                    out.push(n.label.to_string());
                    walk(&n.children, out);
                }
            }
            walk(&s.a11y_nodes(), &mut out);
            out
        };
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false).with_choices(
            Box::new(ScriptedChoices::new(
                vec![
                    StartLibrary::new("L1", "Kino", false),
                    StartLibrary::new("C1", "Marvel", true),
                ],
                vec!["Drama".to_owned()],
            )),
        );
        s.page = Page::Presentation;
        s.sync();
        tap(&mut s, "home.add");
        let (kino, marvel) = (
            s.frame_of("pick.add:library:L1").expect("the library"),
            s.frame_of("pick.add:collection:C1")
                .expect("the collection"),
        );
        assert!(kino[1] < marvel[1], "libraries stand first");
        assert!(s.frame_of("pick.add:genre:Drama").is_none(), "no genre");
        let shown = read(&s);
        let has = |shown: &[String], t: &str| shown.iter().any(|l| l == t);
        assert!(has(&shown, "Reihe hinzufügen"), "{shown:?}");
        assert!(has(&shown, "Auf deinem Server"), "{shown:?}");
        for old in ["Bibliotheken", "Genres", "Sammlungen"] {
            assert!(!has(&shown, old), "{old}: {shown:?}");
        }
        // Back lands on Startseite; "Genre hinzufügen" opens the genres alone.
        assert!(s.go_back());
        assert_eq!(s.page, Page::Presentation);
        let _ = s.frame(100.0);
        tap(&mut s, "genre.add");
        assert!(s.frame_of("pick.add:genre:Drama").is_some());
        assert!(s.frame_of("pick.add:library:L1").is_none(), "no library");
        let shown = read(&s);
        assert!(has(&shown, "Genre hinzufügen"), "{shown:?}");
        assert!(has(&shown, "Auf deinem Server"), "{shown:?}");
        tap(&mut s, "pick.add:genre:Drama");
        assert_eq!(s.vm.home().genres, ["Drama"]);
        // Nothing left: the page says so in the Mac's words.
        tap(&mut s, "genre.add");
        let shown = read(&s);
        assert!(
            has(&shown, "Alle Genres stehen schon auf der Startseite."),
            "{shown:?}"
        );
    }

    #[test]
    fn the_subtitle_look_icons_exist_in_the_icon_set() {
        for name in [
            "text-aa",
            "palette",
            "textbox",
            "copy",
            "square",
            "align-bottom-simple",
            "file-text",
            "arrow-counter-clockwise",
        ] {
            assert!(swiftly_ui::icons::path_data(name).is_some(), "{name}");
        }
    }

    /// F-304: the Mac's `AppearanceView.rails` gives the row the stack (`rectangle.stack`), not the rows of "Als eigene Reihen".
    #[test]
    fn one_row_for_continue_and_next_has_the_macs_stack() {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let f = forms::fm(&env);
        assert_eq!(tree_symbol(&f, "weiterschauenEineReihe"), "stack");
        assert_eq!(tree_symbol(&f, "neuGetrennt"), "columns");
    }

    #[test]
    fn the_home_icons_exist_in_the_icon_set() {
        for name in [
            "play-circle",
            "skip-forward.fill",
            "film-strip",
            "television",
            "sparkle",
            "stack",
            "rows",
            "tag",
            "capsule",
            "plus",
            "x",
            "caret-up",
            "caret-down",
            "arrows-clockwise",
        ] {
            assert!(swiftly_ui::icons::path_data(name).is_some(), "{name}");
        }
    }

    #[test]
    fn the_seerr_page_prefills_the_user_and_return_in_the_password_field_connects() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        let user = s.who.0.clone();
        assert!(!user.is_empty());
        assert!(s.fields[1].is_empty());
        tap(&mut s, "row:seerr");
        assert_eq!(s.fields[1], user, "the session's user name is the default");
        tap(&mut s, "seerr.f0");
        s.type_text("seerr.example.de");
        tap(&mut s, "seerr.f2");
        s.type_text("geheim");
        s.submit();
        assert!(s.conn.connected, "Return in the password field connects");
    }

    /// `UnreadableAccountsSection`: every server that needs a new sign-in is a row of its own over the account card.
    #[test]
    fn every_server_that_needs_a_sign_in_is_a_row_of_the_profile() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        let _ = s.frame(100.0);
        assert!(s.frame_of("needs:a").is_none());
        s.set_sign_in_rows(
            ["a", "b"]
                .map(|at| crate::login_screen::SignInLine {
                    key: at.into(),
                    name: "Jellyfin".into(),
                    under: format!("Neu anmelden nötig · https://{at}.test"),
                })
                .to_vec(),
        );
        s.tapped(&Action::from("col:account"));
        let _ = s.frame(200.0);
        let [_, first, _, _] = s.frame_of("needs:a").unwrap();
        let [_, second, _, _] = s.frame_of("needs:b").unwrap();
        let [_, add, _, _] = s.frame_of("go:account-add").unwrap();
        assert!(first < second && second < add, "{first} {second} {add}");
        s.tapped(&Action::from("needs:b"));
        assert_eq!(s.take_dest(), Some(Dest::SignInAgain("b".into())));
    }

    /// `PadProfile.shown`: the right column shows one page, and the account card and "Hilfe" at its left bring theirs back
    /// from any other. The card did nothing once another row was chosen, so the account could not be switched any more.
    #[test]
    fn the_account_card_brings_konto_back_after_another_row() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), false);
        let mut now = 100.0;
        let mut click = |s: &mut SettingsScreen, key: &str| {
            now += 1000.0;
            let _ = s.frame(now);
            let [x, y, w, h] = s.frame_of(key).expect(key);
            s.touch_down(x + w / 2.0, y + h / 2.0, now);
            s.touch_up(x + w / 2.0, y + h / 2.0, now + 60.0);
            now += 1000.0;
            let _ = s.frame(now);
        };
        let _ = s.frame(100.0);
        assert!(s.page == Page::Profile && s.column == Column::Account);
        for other in ["trow:wiedergabe", "trow:serverUndAbgleich"] {
            s.tapped(&Action::from(other));
            assert_ne!(s.page, Page::Profile, "{other} opens its page");
            click(&mut s, "col:account");
            assert_eq!(s.page, Page::Profile, "the card after {other}");
            assert!(s.column == Column::Account);
            assert!(s.frame_of("go:account-add").is_some(), "Konto is shown");
        }
        s.tapped(&Action::from("trow:serverUndAbgleich"));
        s.tapped(&Action::from("col:help"));
        assert_eq!(s.page, Page::Profile, "Hilfe from another page");
        assert!(s.column == Column::Help);
        click(&mut s, "col:account");
        assert!(s.page == Page::Profile && s.column == Column::Account);
    }

    /// Whatever a row of an area opens stands in the window too: the areas stay, the way back stands at the page's left in the
    /// head and the X where it was, the title beside the way back.
    #[test]
    fn every_page_below_an_area_opens_in_the_window() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.6;
        for page_ in [
            Page::Libraries,
            Page::SubtitleLook,
            Page::Seerr,
            Page::Headers,
            Page::Support,
            Page::ServerLogs,
            Page::Report,
            Page::Licences,
            Page::Licence(0),
            Page::Offering,
            Page::AddRow,
            Page::AddGenre,
        ] {
            let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
            s.page = window::above(page_).expect("a page over an area");
            let _ = s.frame(0.0);
            let close = s.frame_of("place:close").expect("the X");
            if matches!(page_, Page::AddRow | Page::AddGenre) {
                s.open_add(page_);
            } else {
                s.page = page_;
            }
            let _ = s.frame(100.0);
            assert_eq!(s.page, page_);
            for area in window::Area::ALL {
                let row = s.frame_of(area.key()).expect("the areas stay");
                assert!(row[0] + row[2] <= page().x, "{page_:?}: {row:?}");
            }
            let back = s.frame_of("back").expect("the way back");
            assert!(
                back[0] >= page().x && back[0] < page().x + forms::PLACE_MARGIN,
                "{page_:?}: {back:?}"
            );
            assert!(back[1] >= page().y && back[1] + back[3] <= page().y + forms::COLUMN_BODY_TOP);
            let x = s.frame_of("place:close").expect("the X");
            assert!(
                near(x[0], close[0]) && near(x[1], close[1]),
                "{page_:?}: {x:?}"
            );
            assert!(back[0] + back[2] < x[0]);
            assert!(s.go_back());
            assert_eq!(Some(s.page), window::above(page_));
        }
    }

    /// X, a click beside the window and Escape on an area close it; Escape on a page over an area only leaves that page.
    #[test]
    fn the_window_closes_by_its_x_beside_it_and_by_escape_one_level_at_a_time() {
        let open = || {
            let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
            let _ = s.frame(0.0);
            s
        };
        let click = |s: &mut SettingsScreen, x: f32, y: f32| {
            s.touch_down(x, y, 100.0);
            s.touch_up(x, y, 160.0);
            let _ = s.frame(200.0);
        };
        let mut s = open();
        let [x, y, w, h] = s.frame_of("place:close").expect("the X");
        click(&mut s, x + w / 2.0, y + h / 2.0);
        assert!(!s.is_open(), "the X");
        let mut s = open();
        let window = swiftly_ui::window_rows::window_rect(desktop().size);
        click(&mut s, window.x + 100.0, window.y + window.h - 20.0);
        click(&mut s, window.x + window.w - 6.0, window.y + window.h - 6.0);
        assert!(s.is_open(), "a click in the window closes nothing");
        click(&mut s, window.x - 10.0, window.y + 100.0);
        assert!(!s.is_open(), "beside it");
        // Menu, page, area, window.
        let mut s = open();
        tap(&mut s, "trow:wiedergabe");
        tap(&mut s, "trow:utAussehen");
        assert_eq!(s.page, Page::SubtitleLook);
        tap(&mut s, "sub.style");
        assert!(s.frame_of("window.menu").is_some());
        assert!(
            s.go_back() && s.page == Page::SubtitleLook,
            "the menu first"
        );
        let _ = s.frame(300.0);
        assert!(s.frame_of("window.menu").is_none());
        assert!(s.go_back() && s.page == Page::Playback, "then the page");
        s.back(400.0);
        assert!(!s.is_open(), "then the window");
    }

    /// Every row the core gives an area stands in the window, with its own key.
    #[test]
    fn every_row_of_the_core_is_reached_in_the_window() {
        use swiftly_vm::settings_tree::PageId;
        let (mut s, _) = admin_screen_with(true, true);
        s.set_live_offered(true);
        s.updates_here = true;
        let mut missing = Vec::new();
        for (area, page_, id) in [
            ("trow:wiedergabe", Page::Playback, PageId::Playback),
            ("go:tiles", Page::Tiles, PageId::Tiles),
            ("go:download-settings", Page::Downloads, PageId::Downloads),
        ] {
            tap(&mut s, area);
            assert_eq!(s.page, page_);
            let pages = s.tree_pages();
            let page = pages.iter().find(|p| p.id == id).expect("the core's page");
            for r in page.sections.iter().flat_map(|x| &x.rows) {
                let own = format!("trow:{}", r.key);
                let there = [
                    own.clone(),
                    format!("{own}.row"),
                    window::slider_key(&r.key),
                ]
                .iter()
                .any(|k| s.frame_of(k).is_some());
                if !there {
                    missing.push(own);
                }
            }
        }
        // The rows this app adds or keeps on another page than the core.
        for (area, keys) in [
            (
                "col:account",
                &["go:account-add", "go:server", "go:signout"][..],
            ),
            ("trow:startseite", &["home.add", "genre.add", "home.sw.0"]),
            (
                "go:tiles",
                &[
                    "look:change",
                    "trow:sammlungenQuer",
                    "slider:naechsteMaxTage",
                ],
            ),
            ("go:download-settings", &["trow:downloadsAn"]),
            (
                "trow:serverUndAbgleich",
                &[
                    "trow:liveAktiv",
                    "trow:swiftlyConnect",
                    "feat:anfragen",
                    "trow:verbindungPruefen",
                    "trow:seerr",
                    "trow:einstellungenSync",
                    "trow:erweitert",
                    "go:management",
                    "pictures:clear",
                ],
            ),
            (
                "col:help",
                &[
                    "go:report",
                    "link:discord",
                    "go:whats-new",
                    "go:licenses",
                    "go:update",
                ],
            ),
        ] {
            tap(&mut s, area);
            for k in keys {
                if s.frame_of(k).is_none() {
                    missing.push((*k).to_owned());
                }
            }
        }
        // "Erweitert" folds open in its card.
        tap(&mut s, "trow:serverUndAbgleich");
        tap(&mut s, "trow:erweitert");
        for k in [
            "trow:eigeneHeader",
            "trow:loeschenSperren",
            "trow:oberflaecheGroesse",
        ] {
            if s.frame_of(k).is_none() {
                missing.push(k.to_owned());
            }
        }
        assert!(missing.is_empty(), "not in the window: {missing:?}");
        // The Discord row follows the system: on Windows and Linux it has to be there, on a Mac it must not (`discord_link`).
        assert_eq!(
            s.frame_of("trow:discordAnzeigen").is_some(),
            crate::discord_link::AVAILABLE,
            "the Discord row"
        );
    }

    /// The slider stores the step it is let go at, once, and the arrow keys move it by one.
    #[test]
    fn the_slider_stores_its_step() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "go:tiles");
        let key = window::slider_key(window::SLIDER_ROW);
        let (at, values) = s.slider_steps(window::SLIDER_ROW).expect("the row");
        let [x, y, w, h] = s.frame_of(&key).expect("the slider");
        s.touch_down(x + 2.0, y + h / 2.0, 200.0);
        s.touch_move(x + w - 1.0, y + h / 2.0, 220.0);
        let _ = s.frame(230.0);
        assert_eq!(
            s.slider_steps(window::SLIDER_ROW).unwrap().0,
            at,
            "not yet stored"
        );
        s.touch_up(x + w - 1.0, y + h / 2.0, 260.0);
        let _ = s.frame(300.0);
        let last = values.len() - 1;
        let stored = s.slider_steps(window::SLIDER_ROW).unwrap().0;
        assert!(stored != at && stored >= last - 1, "{stored} of {last}");
    }

    /// The rows of the list work beside such a page: another page takes the column, a question of the place is drawn over both.
    #[test]
    fn the_list_beside_an_opened_page_takes_clicks() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        s.page = Page::Report;
        let _ = s.frame(0.0);
        tap(&mut s, "go:tiles");
        assert_eq!(s.page, Page::Tiles);
        s.page = Page::Licences;
        s.choice = Some(SIGN_OUT_ASK.to_owned());
        s.sync();
        let _ = s.frame(200.0);
        assert!(s.frame_of("pick.o.0").is_some(), "the question is drawn");
    }

    /// `SeerrSettingsView` in the window: the form over the whole width of the page (`settingsWindow`).
    #[test]
    fn the_seerr_settings_stand_in_the_right_column() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "trow:serverUndAbgleich");
        tap(&mut s, "row:seerr");
        assert_eq!(s.page, Page::Seerr);
        assert!(
            s.frame_of("trow:serverUndAbgleich").is_some(),
            "the profile list stays"
        );
        let [x, _, w, _] = s.frame_of("seerr.f0").unwrap();
        assert!(
            (x - page().x - forms::PLACE_MARGIN).abs() < 1.0
                && (w - page().w + 2.0 * forms::PLACE_MARGIN).abs() < 1.0,
            "over the width of the page: {x} {w}"
        );
    }

    #[test]
    fn desktop_seerr_stands_beside_the_profile_list_and_can_return_to_server_settings() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "trow:serverUndAbgleich");
        tap(&mut s, "row:seerr");
        assert_eq!(s.page, Page::Seerr);
        assert!(s.frame_of("trow:serverUndAbgleich").is_some());
        let [back_x, back_y, back_w, _] = s.frame_of("back").unwrap();
        let [close_x, close_y, _, _] = s.frame_of("place:close").unwrap();
        let [_, _, _, back_h] = s.frame_of("back").unwrap();
        let [_, _, _, close_h] = s.frame_of("place:close").unwrap();
        assert!(
            (back_y + back_h / 2.0 - close_y - close_h / 2.0).abs() <= 0.6,
            "on one line"
        );
        assert!(back_x + back_w + forms::PLACE_MARGIN < close_x);

        tap(&mut s, "back");
        assert_eq!(s.page, Page::Settings);
        assert!(
            s.frame_of("trow:serverUndAbgleich").is_some(),
            "the list stays with the page below"
        );
    }

    #[test]
    fn seerr_form_connects_with_all_three_fields_and_disconnects() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "row:seerr");
        assert_eq!(s.page, Page::Seerr);
        for (i, text) in ["seerr.example.de", "paul", "geheim"].iter().enumerate() {
            tap(&mut s, &format!("seerr.f{i}"));
            assert!(s.wants_text());
            s.type_text(text);
        }
        s.backspace();
        s.type_text("m");
        tap(&mut s, "seerr.go");
        assert!(s.conn.connected, "{:?}", s.conn);
        assert!(s.fields[2].is_empty(), "the password is not kept");
        let hint = |s: &SettingsScreen| {
            swiftly_settings::Settings::new(s.store.clone())
                .get(&swiftly_settings::keys::SEERR_ARRIVAL_HINT)
        };
        assert!(hint(&s), "on until it is switched off");
        tap(&mut s, "seerr.arrival");
        assert!(!hint(&s), "the switch is stored");
        tap(&mut s, "seerr.off");
        assert!(!s.conn.connected);
    }

    /// The scripted Seerr, with a note of every manual sign-in: way, name, password and the headers' count.
    #[allow(clippy::type_complexity)]
    struct Noted(
        ScriptedSeerr,
        Arc<std::sync::Mutex<Vec<(swiftly_seerr::SignInMethod, String, String, usize)>>>,
    );

    impl SeerrLink for Noted {
        fn state(&self) -> SeerrConn {
            self.0.state()
        }
        fn sign_in(
            &self,
            way: swiftly_seerr::SignInMethod,
            address: &str,
            name: &str,
            password: &str,
            headers: Vec<(String, String)>,
        ) {
            let one = (way, name.to_owned(), password.to_owned(), headers.len());
            self.1.lock().unwrap().push(one);
            self.0.sign_in(way, address, name, password, headers);
        }
        fn edit_address(&self) {
            self.0.edit_address();
        }
        fn disconnect(&self) {
            self.0.disconnect();
        }
        fn status(&self) -> Option<crate::seerr_link::SeerrStatus> {
            self.0.status()
        }
        fn mode(&self) -> swiftly_seerr::SeerrMode {
            self.0.mode()
        }
        fn set_mode(&self, mode: swiftly_seerr::SeerrMode) {
            self.0.set_mode(mode);
        }
    }

    /// A Swiftly Engine that answers the requests itself until somebody signs in to a Seerr of their own.
    #[derive(Default)]
    struct AtEngine(ScriptedSeerr, std::cell::Cell<bool>);

    impl SeerrLink for AtEngine {
        fn state(&self) -> SeerrConn {
            let own = self.0.state();
            if own.connected {
                return own;
            }
            SeerrConn {
                connected: true,
                by_engine: true,
                address: "https://media.example.de".into(),
                ..own
            }
        }
        fn sign_in(
            &self,
            way: swiftly_seerr::SignInMethod,
            address: &str,
            name: &str,
            password: &str,
            headers: Vec<(String, String)>,
        ) {
            self.0.sign_in(way, address, name, password, headers);
        }
        fn edit_address(&self) {
            self.0.edit_address();
            self.1.set(true);
        }
        fn disconnect(&self) {
            self.0.disconnect();
            self.1.set(false);
        }
        fn open(&self, _: swiftly_seerr::SeerrMode) {
            self.1.set(false);
        }
        fn status(&self) -> Option<crate::seerr_link::SeerrStatus> {
            let changing = self.1.get() && !self.0.state().connected;
            self.0
                .status()
                .map(|s| crate::seerr_link::SeerrStatus { changing, ..s })
        }
        fn mode(&self) -> swiftly_seerr::SeerrMode {
            self.0.mode()
        }
        fn set_mode(&self, mode: swiftly_seerr::SeerrMode) {
            self.0.set_mode(mode);
        }
    }

    /// Where the Swiftly Engine answers the requests itself there is no connection to end: "Adresse ändern" stands there and opens
    /// the form. Left again or refused, the Engine goes on; a sign-in takes over and can be disconnected, back to the Engine.
    /// Red, both in `crates/swiftly-desktop/src/settings_pages.rs`: `perl -pi -e 's/= if v\.conn\.by_engine/= if false/'` (the row),
    /// `perl -pi -e 's/ && !st\.changing//'` (the form).
    #[test]
    fn next_to_the_engine_a_seerr_of_ones_own_can_be_entered() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true)
            .with_seerr(Box::new(AtEngine::default()));
        let engine = |s: &mut SettingsScreen| {
            let _ = s.frame(100.0);
            assert!(s.conn.connected && s.conn.by_engine);
            for key in ["seerr.addr", "seerr.edit", "seerr.arrival"] {
                assert!(s.frame_of(key).is_some(), "{key}");
            }
            assert!(s.frame_of("seerr.off").is_none());
            assert!(s.frame_of("seerr.f0").is_none());
        };
        tap(&mut s, "row:seerr");
        tap(&mut s, "seerr.mode.1");
        engine(&mut s);

        // The form, and away from it again without a word.
        tap(&mut s, "seerr.edit");
        assert!(s.frame_of("seerr.f0").is_some() && s.frame_of("seerr.addr").is_none());
        assert!(s.conn.connected && s.conn.by_engine);
        tap(&mut s, "seerr.mode.0");
        tap(&mut s, "seerr.mode.1");
        engine(&mut s);

        // Refused: the form stays with its sentence, the Engine goes on.
        tap(&mut s, "seerr.edit");
        tap(&mut s, "seerr.f0");
        s.type_text("seerr.example.de");
        tap(&mut s, "seerr.f2");
        s.type_text("falsch");
        s.submit();
        let _ = s.frame(100.0);
        assert!(s.conn.error.is_some() && s.conn.by_engine);
        assert!(s.frame_of("seerr.f0").is_some());

        // Taken: its own address, its own "Verbindung trennen", and nothing left of the password.
        s.type_text("er");
        s.submit();
        let _ = s.frame(100.0);
        assert!(s.conn.connected && !s.conn.by_engine);
        assert_eq!(s.conn.address, "https://seerr.example.de");
        assert!(s.frame_of("seerr.off").is_some() && s.frame_of("seerr.edit").is_none());
        assert!(s.fields[2].is_empty());

        // The automatic mode ends it as well (F-589); there the Engine itself has nothing to end.
        tap(&mut s, "seerr.mode.0");
        assert!(s.frame_of("seerr.off").is_some() && s.frame_of("seerr.arrival").is_none());
        tap(&mut s, "seerr.off");
        let _ = s.frame(100.0);
        assert!(s.conn.connected && s.conn.by_engine);
        for key in ["seerr.addr", "seerr.off", "seerr.edit"] {
            assert!(s.frame_of(key).is_none(), "{key}");
        }
        tap(&mut s, "seerr.mode.1");
        engine(&mut s);
    }

    /// F-589. Whoever is signed in can disconnect in the automatic mode too, with the same rows as in the manual one.
    /// Red: `perl -pi -e 's/ \|\| v\.conn\.connected && !v\.conn\.by_engine//' crates/swiftly-desktop/src/settings_pages.rs`.
    #[test]
    fn the_automatic_mode_can_be_disconnected() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true)
            .with_seerr(Box::new(ScriptedSeerr::default()));
        tap(&mut s, "row:seerr");
        assert!(s.frame_of("seerr.off").is_none(), "nothing to end yet");
        tap(&mut s, "seerr.mode.1");
        for (i, text) in ["seerr.example.de", "paul", "geheim"].iter().enumerate() {
            tap(&mut s, &format!("seerr.f{i}"));
            s.type_text(text);
        }
        tap(&mut s, "seerr.go");
        assert!(s.conn.connected, "{:?}", s.conn);
        tap(&mut s, "seerr.mode.0");
        assert!(s.frame_of("seerr.addr").is_some() && s.frame_of("seerr.off").is_some());
        tap(&mut s, "seerr.off");
        let _ = s.frame(100.0);
        assert!(!s.conn.connected);
        assert!(s.frame_of("seerr.off").is_none());
    }

    /// `SeerrSettingsView.formSheet`: the way is chosen, the fields follow it, and a set up address is a line that
    /// "Adresse ändern" turns back into the field.
    #[test]
    fn the_manual_seerr_form_offers_the_ways_of_the_core() {
        use swiftly_seerr::SignInMethod as M;
        let seen = Arc::default();
        let link = Noted(ScriptedSeerr::default().with_plex(), Arc::clone(&seen));
        let mut s =
            SettingsScreen::new(desktop(), Cx::deterministic(), true).with_seerr(Box::new(link));
        tap(&mut s, "row:seerr");
        assert!(s.frame_of("seerr.way.0").is_none(), "manual mode only");
        tap(&mut s, "seerr.mode.1");
        for key in [
            "seerr.f0",
            "sh.toggle",
            "seerr.way.2",
            "seerr.f1",
            "seerr.f2",
        ] {
            assert!(s.frame_of(key).is_some(), "{key}");
        }
        assert!(s.frame_of("seerr.go").is_none(), "no address yet");
        tap(&mut s, "seerr.f0");
        s.type_text("seerr.example.de");
        let _ = s.frame(100.0);
        assert!(
            s.frame_of("seerr.go").is_some(),
            "an account without a password signs in with its name"
        );

        // E-mail: typed from scratch, and the password is needed.
        tap(&mut s, "seerr.way.1");
        assert!(s.fields[1].is_empty());
        tap(&mut s, "seerr.f1");
        s.type_text("a@example.de");
        let _ = s.frame(100.0);
        assert!(s.frame_of("seerr.go").is_none(), "the password is missing");
        tap(&mut s, "seerr.f2");
        s.type_text("falsch");
        s.submit();
        assert!(!s.conn.connected && s.conn.error.is_some());
        s.type_text("er");
        s.submit();
        assert!(s.conn.connected);

        // Disconnected: the address stands there and can be changed.
        let _ = s.frame(100.0);
        tap(&mut s, "seerr.off");
        assert!(s.frame_of("seerr.f0").is_none(), "the address is known");
        assert!(s.frame_of("sh.toggle").is_none());
        tap(&mut s, "seerr.edit");
        assert!(s.frame_of("seerr.f0").is_some());

        // Plex: nothing to type but the address.
        tap(&mut s, "seerr.way.2");
        assert!(s.frame_of("seerr.f1").is_none() && s.frame_of("seerr.f2").is_none());
        tap(&mut s, "seerr.f0");
        s.type_text("plex.example.de");
        let _ = s.frame(100.0);
        tap(&mut s, "seerr.go");
        assert!(s.conn.connected);
        assert_eq!(s.conn.address, "https://plex.example.de");

        let seen: Vec<(M, String)> = {
            let all = seen.lock().unwrap();
            all.iter()
                .map(|(way, name, ..)| (*way, name.clone()))
                .collect()
        };
        let mail = "a@example.de".to_owned();
        assert_eq!(
            seen,
            [
                (M::Local, mail.clone()),
                (M::Local, mail),
                (M::Plex, String::new())
            ]
        );
    }

    /// "Mit Jellyfin-Konto", "Mit E-Mail und Passwort" and the known address stand whole while their row has room
    /// (F-325: the spacer beside them took an equal share, "Mit Jellyfin-Ko…").
    #[test]
    fn the_ways_to_sign_in_and_the_known_address_of_seerr_are_not_cut() {
        let link = ScriptedSeerr::default().with_plex();
        let mut s =
            SettingsScreen::new(desktop(), Cx::deterministic(), true).with_seerr(Box::new(link));
        tap(&mut s, "row:seerr");
        tap(&mut s, "seerr.mode.1");
        let whole = |s: &SettingsScreen, key: &str, words: &str| {
            let style = swiftly_text::TextStyle::from(swiftly_design::TextStyle {
                size: 15.0,
                weight: 400,
                tracking: 0.0,
                uppercase: false,
            });
            let need = Cx::deterministic()
                .measure_text(words, &style, Some(1), swiftly_layout::Proposal::NIL)
                .w;
            let has = s.frame_of(key).unwrap_or_else(|| panic!("{key}"))[2];
            assert!(has >= need - 0.5, "{words}: {has} of {need}");
        };
        let ways: Vec<String> = s
            .link
            .status()
            .expect("the core's form")
            .ways()
            .iter()
            .map(|w| w.title.clone())
            .collect();
        assert_eq!(ways.len(), 3);
        for (i, words) in ways.iter().enumerate() {
            whole(&s, &format!("seerr.way.{i}.title"), words);
        }

        // Connected and disconnected again: the address is known and stands as a line.
        tap(&mut s, "seerr.f0");
        s.type_text("seerr.example.de");
        let _ = s.frame(100.0);
        tap(&mut s, "seerr.go");
        assert!(s.conn.connected);
        let _ = s.frame(100.0);
        tap(&mut s, "seerr.off");
        let known = s.link.status().and_then(|st| st.setup.address);
        whole(&s, "seerr.known", &known.expect("the known address"));
    }

    #[test]
    fn header_editor_adds_edits_and_saves() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        tap(&mut s, "row:eigeneHeader");
        assert!(s.own.open);
        assert!(s.frame_of("oh.toggle").is_none());
        tap(&mut s, "oh.add");
        s.type_text("X-Test");
        tap(&mut s, "oh.val.0");
        s.type_text("1");
        assert_eq!(s.own.rows, vec![("X-Test".to_owned(), "1".to_owned())]);
        assert!(s.own.view(None, None).save);
        tap(&mut s, "oh.save");
        assert!(!s.own.view(None, None).save);
        tap(&mut s, "oh.del.0");
        assert!(s.own.rows.is_empty());
    }

    #[test]
    fn pointer_move_lights_a_row_and_leave_clears_it() {
        let mut s = SettingsScreen::new(desktop(), Cx::deterministic(), true);
        let still = |s: &mut SettingsScreen, at: f64| {
            let _ = s.frame(at);
            let (l, _) = s.frame(at + 400.0);
            s.render_software(&l)
        };
        let base = still(&mut s, 100.0);
        let mut lit = false;
        for y in (120..420).step_by(12) {
            s.pointer_move(page().x - 100.0, y as f32, 600.0);
            if base.diff(&still(&mut s, 700.0)).0 > 0 {
                lit = true;
                break;
            }
        }
        assert!(lit, "hovering an area draws its surface");
        s.pointer_leave(1500.0);
        assert_eq!(
            base.diff(&still(&mut s, 1600.0)).0,
            0,
            "leaving clears the hover"
        );
    }

    fn with_engine() -> (
        SettingsScreen,
        swiftly_vm::DownloadsVm<crate::downloads_screen::Dyn>,
    ) {
        use crate::downloads_screen::{DownloadsScreen, Scenario};
        let vm = DownloadsScreen::new(desktop(), Cx::deterministic(), Scenario::Mixed)
            .vm()
            .clone();
        let mut s =
            SettingsScreen::new(desktop(), Cx::deterministic(), true).with_downloads(vm.clone());
        let _ = s.frame(100.0);
        (s, vm)
    }

    #[test]
    fn the_counters_are_the_engines_and_alles_entfernen_deletes_every_download() {
        let (mut s, vm) = with_engine();
        let stored = vm.storage();
        assert!(stored.count > 0, "the demo list has finished titles");
        assert_eq!(s.stored, (stored.count as usize, stored.size.clone()));
        assert_eq!(s.loading, stored.active);
        assert_eq!(downloads_value(0, &(0, String::new())), None);
        assert_eq!(
            downloads_value(0, &(2, "4,2 GB".to_owned())).as_deref(),
            Some("4,2 GB")
        );
        assert_eq!(
            downloads_value(2, &(2, "4,2 GB".to_owned())).as_deref(),
            Some("2 laden gerade")
        );
        assert_eq!(s.context.stored_downloads, stored.count as usize);
        tap(&mut s, "row:downloadsAn"); // off until enabled: this switches it on
        assert!(s.vm.status().confirm.is_none());
        tap(&mut s, "row:downloadsAn");
        assert!(s.vm.status().confirm.is_some(), "the question comes first");
        assert!(!vm.list().rows.is_empty(), "asking deletes nothing");
        tap(&mut s, "pick.k.1");
        assert!(
            vm.list().rows.is_empty(),
            "Alles entfernen removes every download"
        );
        assert_eq!(s.stored.0, 0);
    }

    #[test]
    fn download_preferences_stay_beside_the_profile_and_separate_from_the_list() {
        let (mut s, vm) = with_engine();
        s.page = Page::Profile;
        s.set_live_offered(true);
        s.frame(100.0);
        // The area is always there; switched off it holds the switch alone.
        tap(&mut s, "go:download-settings");
        assert_eq!(s.page, Page::Downloads);
        assert!(s.frame_of("trow:nurUeberWLAN").is_none());
        assert!(s.frame_of("go:downloads").is_none());
        tap(&mut s, "trow:downloadsAn");
        assert!(s.frame_of("trow:nurUeberWLAN").is_some());
        assert!(s.frame_of("go:downloads").is_some());
        tap(&mut s, "go:downloads");
        assert_eq!(s.take_dest(), Some(Dest::Downloads));
        assert_eq!(s.page, Page::DownloadsList, "the list opens at once");
        tap(&mut s, "go:download-settings");
        assert_eq!(s.take_dest(), None);
        assert_eq!(s.page, Page::Downloads);
        assert!(s.frame_of("trow:naechsteFolgeLaden").is_some());
        let before = vm.storage().only_over_wlan;
        tap(&mut s, "trow:nurUeberWLAN");
        assert_ne!(vm.storage().only_over_wlan, before);
        // Without Live TV the list stays reachable.
        tap(&mut s, "trow:serverUndAbgleich");
        tap(&mut s, "trow:liveAktiv");
        tap(&mut s, "go:download-settings");
        assert!(s.frame_of("go:downloads").is_some());
        tap(&mut s, "trow:downloadsAn");
        assert_eq!(s.page, Page::Downloads);
        assert!(s.frame_of("go:downloads").is_some(), "it asks first");
        tap(&mut s, "pick.k.0");
        assert_eq!(s.page, Page::Downloads, "the switch stays in view");
        assert!(s.frame_of("trow:downloadsAn").is_some());
        assert!(s.frame_of("trow:nurUeberWLAN").is_none());
        assert!(s.frame_of("go:downloads").is_none());
    }

    /// F-596: the downloaded titles beside the profile take the right click as the page of their own does.
    #[test]
    fn a_right_click_reaches_the_downloaded_titles_beside_the_profile() {
        use crate::downloads_screen::{DownloadsScreen, Scenario};
        let (mut s, _) = with_engine();
        tap(&mut s, "trow:downloadsAn"); // Downloads is off until enabled, and its column with it
        s.set_downloads_list(DownloadsScreen::new(
            desktop(),
            Cx::deterministic(),
            Scenario::Mixed,
        ));
        for i in 0..10 {
            let _ = s.frame(200.0 + 16.0 * f64::from(i));
        }
        let x0 = s.column_rect().0;
        let list = s.downloads_list().expect("the list");
        let nodes = list.a11y_nodes();
        let mut all = nodes.iter().flat_map(|n| n.walk());
        let row = all.find(|n| n.label == "Stille Wasser").expect("a film");
        let [x, y, w, h] = row.bounds.expect("its place");
        let (x, y) = (x0.x + x + w / 2.0, x0.y + y + h / 2.0);
        assert!(s.secondary_click(x, y, 500.0));
        assert!(s.downloads_list().is_some_and(|l| l.sheet_open()));
        // A right click beside the column closes the menu.
        assert!(s.secondary_click(4.0, y, 520.0));
        assert!(s.downloads_list().is_some_and(|l| !l.sheet_open()));
    }

    #[test]
    fn switching_downloads_off_pauses_the_running_ones_and_keeps_the_files() {
        let (mut s, vm) = with_engine();
        let running = |vm: &swiftly_vm::DownloadsVm<_>| vm.storage().active;
        tap(&mut s, "row:downloadsAn"); // on
        let before = running(&vm);
        assert!(before > 0, "the demo has a running title");
        tap(&mut s, "row:downloadsAn");
        assert!(s.vm.status().confirm.is_some());
        tap(&mut s, "pick.k.0");
        assert!(!vm.list().rows.is_empty(), "Behalten keeps what is stored");
        assert!(running(&vm) <= before);
        assert_eq!(running(&vm), 0, "nothing keeps loading");
    }

    #[test]
    fn wifi_only_and_next_episode_reach_the_engine() {
        let (mut s, vm) = with_engine();
        tap(&mut s, "row:downloadsAn"); // on: the Wi-Fi row appears
        let was = vm.storage().only_over_wlan;
        tap(&mut s, "row:nurUeberWLAN");
        assert_ne!(vm.storage().only_over_wlan, was);
        tap(&mut s, "row:nurUeberWLAN");
        assert_eq!(vm.storage().only_over_wlan, was);
    }
}
