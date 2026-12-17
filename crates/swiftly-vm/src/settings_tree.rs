//! The whole settings structure as records: pages, sections, rows, controls (CORE-PLAN §2).
//!
//! A shell never knows a key; it draws rows by their [`RowControl`] and sends intents back. The builders here read
//! the store and the host facts ([`TreeInput`]) and emit one [`Page`] each. A row that does not exist on the
//! platform, server kind or capability is left out; [`Row::shows_on`] says on which device families it exists.

pub mod derived;

// l10n:key-fns row* switch* link* action* choice* section* page* pick* t_package

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::{Arg, Translator};
use swiftly_rules::playback_levels::MOBILE_LIMIT_FOLLOWS_WIFI;
use swiftly_rules::playback_selection::{BITRATE_LEVELS, audio_language_selection};
use swiftly_settings::options::BufferLevel;
use swiftly_settings::{KeyValueStore, Settings, keys};
use swiftly_support::subtitle::{BoxOpacity, Colour, Outline, Position, Size, SubtitleLook};

use self::derived::{
    Quality, QualityKeys, RewatchChoice, RewatchKeys, SkipPair, SubtitleChoice, SubtitleKeys,
};
use crate::downloads_vm::{decimal_separator, size_text};
use crate::seerr_setup::{SeerrSetupInfo, SetupPhase};
pub use crate::settings_vm::ChoiceOption;
use crate::settings_vm::{Capabilities, Platform, SettingsContext};

/// Every page of the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    /// The overview.
    Profile,
    /// Home rows, display, next episode.
    Home,
    /// The sheet that adds a Home row.
    HomeAddRow,
    /// One switch per library.
    HomeLibraries,
    /// Quality, sound, subtitles, flow, player.
    Playback,
    /// Subtitle size, colour, outline, shadow, background, position.
    SubtitleLook,
    /// Tiles and lists.
    Tiles,
    /// Downloads rules, storage (the switch itself is the group "Funktionen" at the top of the profile).
    Downloads,
    /// The list of downloaded titles (drawn by the shell).
    DownloadsList,
    /// Server, sync, Seerr, advanced.
    ServerSync,
    /// Headers, network, extras.
    Advanced,
    /// The editor of the own request headers (drawn by the shell).
    Headers,
    /// Seerr.
    Seerr,
    /// Looks sheet (drawn by the shell).
    Looks,
    /// Administration (drawn by the shell).
    Management,
}

impl PageId {
    /// The row key of a link to this page.
    pub fn key(self) -> &'static str {
        match self {
            Self::Profile => "profil",
            Self::Home => "startseite",
            Self::HomeAddRow => "reiheHinzufuegen",
            Self::HomeLibraries => "bibliotheken",
            Self::Playback => "wiedergabe",
            Self::SubtitleLook => "utAussehen",
            Self::Tiles => "kachelnUndListen",
            Self::Downloads => "downloads",
            Self::DownloadsList => "downloadsListe",
            Self::ServerSync => "serverUndAbgleich",
            Self::Advanced => "erweitert",
            Self::Headers => "eigeneHeader",
            Self::Seerr => "seerr",
            Self::Looks => "looks",
            Self::Management => "verwaltung",
        }
    }
}

/// What a page shows while its server lists (languages, libraries, genres) come in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageLoad {
    /// All there.
    Ready,
    /// Lists still coming: skeleton rows.
    Loading,
    /// No network: cached lists, nothing blocks.
    Offline,
    /// Nothing to show: one line.
    Empty {
        /// The line.
        text: String,
    },
}

/// What happens to a page's server lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageLoadEvent {
    /// The page is (re)opened; `lists_missing` when the lists it needs are not there yet.
    Reload {
        /// Languages, libraries or genres still have to come.
        lists_missing: bool,
    },
    /// The lists arrived; `empty` is the line to show when there is nothing to offer.
    ListsArrived {
        /// The empty line, or `None` when there is something to show.
        empty: Option<String>,
    },
    /// The lists could not be fetched (no network).
    NetError,
}

/// The one place `PageLoad` changes (CORE-PLAN 3.1). Cached options stay usable in every state; nothing blocks.
pub fn reduce_page_load(state: PageLoad, event: PageLoadEvent) -> PageLoad {
    match (state, event) {
        (
            _,
            PageLoadEvent::Reload {
                lists_missing: true,
            },
        ) => PageLoad::Loading,
        (
            state,
            PageLoadEvent::Reload {
                lists_missing: false,
            },
        ) => state,
        (_, PageLoadEvent::ListsArrived { empty: Some(text) }) => PageLoad::Empty { text },
        (_, PageLoadEvent::ListsArrived { empty: None }) => PageLoad::Ready,
        (empty @ PageLoad::Empty { .. }, PageLoadEvent::NetError) => empty,
        (_, PageLoadEvent::NetError) => PageLoad::Offline,
    }
}

/// One page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Which page.
    pub id: PageId,
    /// German key of the title.
    pub title_key: &'static str,
    /// Title text.
    pub title: String,
    /// The active server's name when two or more servers are signed in.
    pub subtitle: Option<String>,
    /// The sections in order; empty ones are left out.
    pub sections: Vec<Section>,
    /// Load state.
    pub load: PageLoad,
}

/// A group of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// German key of the heading ("" = none).
    pub title_key: &'static str,
    /// Heading text.
    pub title: String,
    /// The rows.
    pub rows: Vec<Row>,
    /// Text under the group.
    pub footer: Option<String>,
    /// A count beside the heading.
    pub badge: Option<i64>,
}

/// The device families a row exists on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShowsOn {
    /// Phones.
    pub phone: bool,
    /// Tablets.
    pub tablet: bool,
    /// Mac, Windows, Linux.
    pub desktop: bool,
    /// Apple TV, Android TV.
    pub tv: bool,
}

impl ShowsOn {
    /// Everywhere.
    pub const ALL: Self = Self {
        phone: true,
        tablet: true,
        desktop: true,
        tv: true,
    };
    /// Not on a TV.
    pub const NOT_TV: Self = Self {
        phone: true,
        tablet: true,
        desktop: true,
        tv: false,
    };
    /// Phone and tablet.
    pub const HANDHELD: Self = Self {
        phone: true,
        tablet: true,
        desktop: false,
        tv: false,
    };
    /// Phone only.
    pub const PHONE: Self = Self {
        phone: true,
        tablet: false,
        desktop: false,
        tv: false,
    };
    /// TV only.
    pub const TV: Self = Self {
        phone: false,
        tablet: false,
        desktop: false,
        tv: true,
    };
    /// Desktop only.
    pub const DESKTOP: Self = Self {
        phone: false,
        tablet: false,
        desktop: true,
        tv: false,
    };
    /// Nowhere.
    pub const NONE: Self = Self {
        phone: false,
        tablet: false,
        desktop: false,
        tv: false,
    };

    /// Whether the family of `platform` is in.
    pub fn includes(self, platform: Platform) -> bool {
        match platform {
            Platform::Phone => self.phone,
            Platform::Tablet => self.tablet,
            Platform::Desktop => self.desktop,
            Platform::Tv => self.tv,
        }
    }

    /// Where the Seerr entry exists: servers that carry it (Jellyfin and Plex, as `PlexFeatures.swift`; Emby does not).
    pub fn for_seerr(kind: ServerKind, caps: Capabilities) -> Self {
        if caps.seerr && kind != ServerKind::Emby {
            Self::ALL
        } else {
            Self::NONE
        }
    }
}

/// A question the shell puts before an action runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Turning Downloads off while titles are stored: "Behalten / Alles entfernen".
    DisableDownloads,
    /// Reset the Home rows.
    ResetHome,
    /// Reset the subtitle look to the standard.
    ResetSubtitleLook,
    /// Reset every setting; accounts stay signed in.
    ResetAll,
    /// Disconnect Seerr.
    DisconnectSeerr,
    /// Sign out.
    SignOut,
    /// Remove an account.
    RemoveAccount,
}

/// The dot of a status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusDot {
    /// Working.
    Good,
    /// Busy.
    Busy,
    /// Not working.
    Bad,
    /// Neutral.
    Quiet,
}

/// One entry of the Home row list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReorderItem {
    /// Id in the combined order.
    pub id: String,
    /// Shown name.
    pub title: String,
    /// Switched on.
    pub on: bool,
    /// Swipe removes it (chosen libraries and collections).
    pub removable: bool,
}

/// The account card on the profile page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCardPart {
    /// The profile's name.
    pub name: String,
    /// The server's name.
    pub server: String,
    /// The kind of server.
    pub kind: ServerKind,
}

/// The look card on the profile page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LookCardPart {
    /// No look: "Wähl deinen Look".
    #[default]
    NoLook,
    /// A look is on.
    Look {
        /// Its name.
        name: String,
    },
    /// A supporter.
    Supporter,
}

/// Which look the preview row shows.
pub type LookCard = LookCardPart;

/// What a row does.
#[derive(Debug, Clone, PartialEq)]
pub enum RowControl {
    /// A switch.
    Switch {
        /// State.
        on: bool,
    },
    /// A pick list.
    Choice {
        /// Stored value of the current option.
        selected: String,
        /// Its text.
        shown: String,
        /// The options.
        options: Vec<ChoiceOption>,
    },
    /// A value that cannot be changed.
    Info {
        /// The value.
        value: String,
    },
    /// Opens a page.
    Link {
        /// The page.
        page: PageId,
        /// Value beside the chevron.
        value: Option<String>,
        /// A count.
        badge: Option<i64>,
    },
    /// Does something when tapped.
    Action {
        /// Ask first.
        confirm: Option<ConfirmKind>,
        /// Text beside the row ("Moment…").
        value: Option<String>,
    },
    /// A bar: how much of the device is used.
    Meter {
        /// Bytes used by Swiftly.
        used_bytes: i64,
        /// Bytes of the volume; 0 = unknown.
        total_bytes: i64,
        /// The text.
        text: String,
    },
    /// A line with a dot.
    Status {
        /// The dot.
        state: StatusDot,
        /// The text.
        text: String,
    },
    /// The sortable Home rows.
    Reorder {
        /// The rows.
        items: Vec<ReorderItem>,
    },
    /// The account card.
    AccountCard(AccountCardPart),
    /// The look card.
    LookCard(LookCardPart),
    /// The version line.
    Version {
        /// The text.
        text: String,
        /// Shows the supporter heart.
        supporter: bool,
    },
}

/// One row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Stable id: the stored key for switches, a name for the rest.
    pub key: String,
    /// German key of the title ("" when the title is data, like a server name).
    pub title_key: &'static str,
    /// Title text.
    pub title: String,
    /// Second line.
    pub under: Option<String>,
    /// Symbolic icon name (the names the Swift views use; the shell maps them to its icon set).
    pub icon: Option<&'static str>,
    /// The control.
    pub control: RowControl,
    /// Dimmed rows show their value but cannot be changed.
    pub enabled: bool,
    /// The families the row exists on.
    pub shows_on: ShowsOn,
    /// Drawn in the destructive colour.
    pub destructive: bool,
}

/// How the sync line reads (the wave that owns the sync state maps its state onto this).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SyncFooter {
    /// Off.
    #[default]
    Off,
    /// A run is going.
    Running,
    /// Idle; the age text ("vor 2 Min.").
    Idle(Option<String>),
    /// The last run failed (network).
    Failed,
    /// The server cannot keep display preferences.
    NoServerSupport,
    /// The account may not write.
    ReadOnly,
    /// The cloud is switched off.
    CloudOff,
}

/// Rows that can be added to Home.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddableRows {
    /// The lists arrived.
    pub loaded: bool,
    /// No network.
    pub offline: bool,
    /// Libraries not on Home yet, `(id, name)`.
    pub libraries: Vec<(String, String)>,
    /// Genres not on Home yet.
    pub genres: Vec<String>,
    /// Collections not on Home yet, `(id, name)`.
    pub collections: Vec<(String, String)>,
}

/// How the profile page is ordered. The host chooses; `Old` stays the default so hosts that have not moved do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProfileLayout {
    /// The grown order (account actions on top, untitled blocks).
    #[default]
    Old,
    /// Element 10: account card, look card, Funktionen, Einstellungen, then account actions and help.
    New,
}

/// What the builders need besides the store.
#[derive(Debug, Clone)]
pub struct TreeInput {
    /// The profile page's order.
    pub layout: ProfileLayout,
    /// The host facts.
    pub ctx: SettingsContext,
    /// Kind of the active server.
    pub kind: ServerKind,
    /// The server offers Live TV (with the setting `liveAktiv` on, Downloads moves to the top of the profile).
    pub live_tv: bool,
    /// The look card.
    pub look: LookCardPart,
    /// The profile's name.
    pub account_name: String,
    /// The administration entry is offered (Jellyfin administrators and request users).
    pub show_admin: bool,
    /// Count beside the administration entry.
    pub admin_badge: Option<i64>,
    /// The entry is the account's own "Meine Anfragen" (no administration rights), not "Verwaltung".
    pub management_mine: bool,
    /// Downloads running now.
    pub downloads_running: Option<i64>,
    /// "Swiftly Player 1.1.2".
    pub version: String,
    /// The supporter heart on the version line.
    pub supporter: bool,
    /// A cloud for Plex settings exists on this device (iCloud, Google).
    pub cloud_available: bool,
    /// The sync line.
    pub sync: SyncFooter,
    /// Rows that can be added to Home.
    pub addable: AddableRows,
    /// Seerr's sign-in state, when known.
    pub seerr: Option<SeerrSetupInfo>,
    /// Bytes of the volume the downloads live on; 0 = unknown.
    pub disk_total_bytes: i64,
    /// Two or more servers are signed in: pages carry the server's name.
    pub several_servers: bool,
}

impl Default for TreeInput {
    fn default() -> Self {
        Self {
            layout: ProfileLayout::Old,
            ctx: SettingsContext::default(),
            kind: ServerKind::Jellyfin,
            live_tv: false,
            look: LookCardPart::NoLook,
            account_name: String::new(),
            show_admin: false,
            admin_badge: None,
            management_mine: false,
            downloads_running: None,
            version: String::new(),
            supporter: false,
            cloud_available: true,
            sync: SyncFooter::Off,
            addable: AddableRows {
                loaded: true,
                ..AddableRows::default()
            },
            seerr: None,
            disk_total_bytes: 0,
            several_servers: false,
        }
    }
}

/// Every page that has a builder, in tree order. Looks, Management and the downloads list are drawn by the shell.
pub fn build_tree<S: KeyValueStore>(s: &Settings<S>, t: &Translator, i: &TreeInput) -> Vec<Page> {
    let b = Builder { s, t, i };
    let mut pages = vec![
        b.profile(),
        b.home(),
        b.home_add_row(),
        b.playback(),
        b.subtitle_look(),
        b.tiles(),
    ];
    pages.extend(b.downloads());
    pages.push(b.server_sync());
    pages.push(b.advanced());
    pages.extend(b.seerr());
    pages
}

/// The symbol of a row by its key: the table of `SettingsRowsFeed.symbols` in the Swift app.
pub fn icon_of(key: &str) -> Option<&'static str> {
    Some(match key {
        "bibliotheken" => "rectangle.stack",
        "immerDirectPlay" => "play",
        "bitratenGrenze" => "speedometer",
        "bitratenGrenzeMobil" => "antenna.radiowaves.left.and.right",
        "tonSprache" => "speaker.wave.2",
        "utSprache" => "captions.bubble",
        "utAuto" => "text.alignleft",
        "utAussehen" => "textformat.size",
        "naechsteAuto" => "forward.end",
        "introAbspannAuto" => "forward",
        "naechsteKnopfAus" => "eye.slash",
        "naechsteWiederschauen" => "arrow.counterclockwise",
        "naechsteMaxTage" => "calendar",
        "zurueckSek" => "gobackward",
        "vorSek" => "goforward",
        "querformatFest" => "rectangle.on.rectangle",
        "technikschild" => "waveform.badge.magnifyingglass",
        "endzeitImPlayer" => "clock",
        "fortschritt" => "chart.bar",
        "merklisteAn" => "bookmark",
        "gesehenVonAn" => "eye",
        "alphabetAn" => "textformat.abc",
        "titelAlsLogo" => "textformat",
        "leereSerienAusblenden" => "rectangle.stack.badge.minus",
        "fehlendeFolgenAn" => "rectangle.dashed",
        "weiterschauenEineReihe" => "rectangle.stack",
        "folgenbildInListen" => "photo",
        "sammlungenQuer" => "rectangle.landscape.rotate",
        "downloadsAn" => "arrow.down.circle",
        "liveAktiv" => "tv",
        "nurUeberWLAN" => "wifi",
        "naechsteFolgeLaden" => "play.square.stack",
        "downloadsSpeicher" => "internaldrive",
        "eigeneHeader" => "key",
        "seerr" => "sparkle.magnifyingglass",
        "einstellungenSync" => "arrow.triangle.2.circlepath",
        "loeschenSperren" => "trash.slash",
        // Rows the old screens drew without an entry of the table (they fell back to the gear): named here.
        "quality" => "slider.horizontal.3",
        "subtitles" => "captions.bubble",
        "skip" => "gobackward",
        "reiheHinzufuegen" => "plus.circle",
        "neuGetrennt" => "square.split.2x1",
        "genreChips" => "rectangle.grid.1x2",
        // The subtitle-look page (`MacSubtitleLook`).
        "utGroesse" => "textformat.size",
        "utFarbe" => "paintpalette",
        "utRand" => "character.textbox",
        "utSchatten" => "shadow",
        "utHintergrund" => "rectangle.inset.filled",
        "utHintergrundStaerke" => "circle.lefthalf.filled",
        "utPosition" => "align.vertical.bottom",
        "utDateiStil" => "doc.richtext",
        // The two reset rows.
        "startZuruecksetzen" | "utZuruecksetzen" => "arrow.counterclockwise",
        // The profile page.
        "downloadsListe" | "downloads" => "arrow.down.circle",
        "kontoWechseln" => "person.2",
        "kontoHinzufuegen" => "plus.circle",
        "serverHinzufuegen" => "server.rack",
        "quickConnect" => "link",
        "abmelden" => "rectangle.portrait.and.arrow.right",
        "verwaltung" => "gearshape",
        "startseite" => "house",
        "wiedergabe" => "play",
        "kachelnUndListen" => "square.grid.2x2",
        "serverUndAbgleich" => "externaldrive.connected.to.line.below",
        "unterstuetzen" => "heart",
        "bewerten" => "star",
        "discord" => "bubble.left.and.bubble.right",
        "fehlerMelden" => "ladybug",
        "protokollTeilen" => "doc.text",
        "lizenzen" => "text.book.closed",
        _ => return None,
    })
}

/// Builds one page; `None` where the page does not exist for this input.
pub fn build_page<S: KeyValueStore>(
    id: PageId,
    s: &Settings<S>,
    t: &Translator,
    i: &TreeInput,
) -> Option<Page> {
    let b = Builder { s, t, i };
    match id {
        PageId::Profile => Some(b.profile()),
        PageId::Home => Some(b.home()),
        PageId::HomeAddRow => Some(b.home_add_row()),
        PageId::Playback => Some(b.playback()),
        PageId::SubtitleLook => Some(b.subtitle_look()),
        PageId::Tiles => Some(b.tiles()),
        PageId::Downloads => b.downloads(),
        PageId::ServerSync => Some(b.server_sync()),
        PageId::Advanced => Some(b.advanced()),
        PageId::Seerr => b.seerr(),
        PageId::HomeLibraries => b.home_libraries(),
        PageId::Headers | PageId::DownloadsList | PageId::Looks | PageId::Management => None,
    }
}

struct Builder<'a, S: KeyValueStore> {
    s: &'a Settings<S>,
    t: &'a Translator,
    i: &'a TreeInput,
}

impl<S: KeyValueStore> Builder<'_, S> {
    fn platform(&self) -> Platform {
        self.i.ctx.platform
    }

    fn server(&self) -> &str {
        &self.i.ctx.server
    }

    fn row(&self, key: &str, title_key: &'static str, control: RowControl) -> Row {
        Row {
            key: key.to_owned(),
            title_key,
            title: if title_key.is_empty() {
                String::new()
            } else {
                self.t.t(title_key)
            },
            under: None,
            icon: icon_of(key),
            control,
            enabled: true,
            shows_on: ShowsOn::ALL,
            destructive: false,
        }
    }

    fn switch(&self, key: &str, title_key: &'static str, on: bool) -> Row {
        self.row(key, title_key, RowControl::Switch { on })
    }

    fn link(&self, page: PageId, title_key: &'static str, value: Option<String>) -> Row {
        self.row(
            page.key(),
            title_key,
            RowControl::Link {
                page,
                value,
                badge: None,
            },
        )
    }

    fn action(&self, key: &str, title_key: &'static str, confirm: Option<ConfirmKind>) -> Row {
        self.row(
            key,
            title_key,
            RowControl::Action {
                confirm,
                value: None,
            },
        )
    }

    fn choice(
        &self,
        key: &str,
        title_key: &'static str,
        options: Vec<ChoiceOption>,
        selected: &str,
    ) -> Row {
        let shown = options
            .iter()
            .find(|o| o.value == selected)
            .map(|o| o.label.clone())
            .unwrap_or_default();
        self.row(
            key,
            title_key,
            RowControl::Choice {
                selected: selected.to_owned(),
                shown,
                options,
            },
        )
    }

    fn opt(value: impl Into<String>, label: impl Into<String>) -> ChoiceOption {
        ChoiceOption {
            value: value.into(),
            label: label.into(),
        }
    }

    fn mbit(&self, n: i64) -> String {
        self.t.t_args("%lld Mbit/s", &[Arg::Int(n)])
    }

    fn section(&self, title_key: &'static str, rows: Vec<Row>) -> Section {
        // A TV row is one line: no second line (`SettingsWording.tv`), except the reason of a greyed row
        // ("Dieser Server hat kein Live TV.") and the Seerr row ("Anfragen, was noch nicht da ist"), which the TV
        // design shows with a second line.
        let tv = self.platform() == Platform::Tv;
        let rows = rows
            .into_iter()
            .filter(|r| r.shows_on.includes(self.platform()))
            .map(|mut r| {
                if tv && r.enabled && r.key != PageId::Seerr.key() {
                    r.under = None;
                }
                r
            })
            .collect();
        Section {
            title_key,
            title: if title_key.is_empty() {
                String::new()
            } else {
                self.t.t(title_key)
            },
            rows,
            footer: None,
            badge: None,
        }
    }

    fn page(&self, id: PageId, title_key: &'static str, sections: Vec<Section>) -> Page {
        Page {
            id,
            title_key,
            title: self.t.t(title_key),
            subtitle: (self.i.several_servers)
                .then(|| self.i.ctx.server_name.clone())
                .flatten(),
            sections: sections
                .into_iter()
                .filter(|s| !s.rows.is_empty())
                .collect(),
            load: PageLoad::Ready,
        }
    }

    fn scope_profile(&self) {
        let c = &self.i.ctx;
        if !c.account.is_empty() && !c.server.is_empty() {
            crate::scope_profile_slots(self.s.store(), &c.server, &c.account);
        }
    }

    // ---- derived values ----

    fn quality_keys(&self) -> QualityKeys {
        QualityKeys {
            direct_play: self
                .s
                .get_for_server(&keys::IMMER_DIRECT_PLAY, self.server()),
            limit_mbit: self.s.get_for_server(&keys::BITRATEN_GRENZE, self.server()),
        }
    }

    fn quality(&self) -> Quality {
        Quality::from_keys_for(&self.quality_keys(), self.i.ctx.can_convert)
    }

    fn quality_label(&self, q: Quality) -> String {
        match q {
            Quality::Original => self.t.t("Original"),
            Quality::Automatic => self.t.t("Automatisch"),
            Quality::Mbit(n) => self.mbit(n),
        }
    }

    // ---- Profile ----

    fn profile(&self) -> Page {
        let i = self.i;
        let c = &i.ctx;
        let downloads_on = c.capabilities.downloads
            && self.s.get(&keys::DOWNLOADS_AN)
            && c.platform != Platform::Tv;
        if i.layout == ProfileLayout::New {
            return self.profile_new(downloads_on);
        }
        let top = i.live_tv && self.s.get(&keys::LIVE_AKTIV) && downloads_on;
        let mut sections = Vec::new();

        if top {
            let mut r = self.link(PageId::Downloads, "Downloads", None);
            r.control = RowControl::Link {
                page: PageId::DownloadsList,
                value: None,
                badge: i.downloads_running,
            };
            r.key = "downloadsListe".to_owned();
            sections.push(self.section("", vec![r]));
        }

        let mut account = vec![self.row(
            "konto",
            "Profil",
            RowControl::AccountCard(AccountCardPart {
                name: i.account_name.clone(),
                server: c.server_name.clone().unwrap_or_default(),
                kind: i.kind,
            }),
        )];
        account.push(self.action("kontoWechseln", "Konto wechseln", None));
        account.push(self.action("kontoHinzufuegen", "Konto hinzufügen", None));
        account.push(self.action("serverHinzufuegen", "Server hinzufügen", None));
        if i.kind.is_jellyfin_wire() {
            account.push(self.action("quickConnect", "Quick Connect", None));
        }
        let mut out = self.action("abmelden", "Abmelden", Some(ConfirmKind::SignOut));
        out.destructive = true;
        account.push(out);
        sections.push(self.section("", account));
        sections.push(self.features_section());

        let mut look = self.row("look", "Dein Look", RowControl::LookCard(i.look.clone()));
        look.shows_on = ShowsOn::NOT_TV;
        sections.push(self.section("", vec![look]));

        if i.show_admin {
            let mut r = self.link(
                PageId::Management,
                if i.management_mine {
                    "Meine Anfragen"
                } else {
                    "Verwaltung"
                },
                None,
            );
            r.control = RowControl::Link {
                page: PageId::Management,
                value: None,
                badge: i.admin_badge,
            };
            sections.push(self.section("", vec![r]));
        }

        let downloads_value = if downloads_on {
            Some(size_text(
                c.stored_bytes,
                decimal_separator(self.t.locale().language()),
            ))
        } else {
            Some(self.t.t("Aus"))
        };
        let mut links = vec![
            self.link(PageId::Home, "Startseite", Some(self.home_rows_value())),
            self.link(
                PageId::Playback,
                "Wiedergabe",
                Some(self.quality_label(self.quality())),
            ),
            self.link(PageId::Tiles, "Kacheln und Listen", None),
        ];
        // Downloads has its own entry only while the feature is on; switching it on happens in the group "Funktionen".
        if downloads_on && !top {
            let mut d = self.link(PageId::Downloads, "Downloads", downloads_value);
            d.shows_on = ShowsOn::NOT_TV;
            links.push(d);
        }
        let mut server = self.link(PageId::ServerSync, "Server und Abgleich", None);
        server.under = c.server_name.clone();
        links.push(server);
        sections.push(self.section("", links));

        let mut swiftly = vec![
            self.action("unterstuetzen", "Swiftly unterstützen", None),
            self.action("bewerten", "Swiftly bewerten", None),
            self.action("discord", "Discord beitreten", None),
            self.action("fehlerMelden", "Fehler melden", None),
            self.action("protokollTeilen", "Protokoll teilen", None),
            self.link(PageId::Profile, "Open-Source-Lizenzen", None),
        ];
        swiftly[5].key = "lizenzen".to_owned();
        swiftly[5].icon = icon_of("lizenzen");
        sections.push(self.section("Swiftly", swiftly));
        sections.push(self.section(
            "",
            vec![self.row(
                "version",
                "Version",
                RowControl::Version {
                    text: i.version.clone(),
                    supporter: i.supporter,
                },
            )],
        ));
        self.page(PageId::Profile, "Profil", sections)
    }

    /// Element 10: card, look card, "Funktionen", "Einstellungen", the account actions, help, version.
    fn profile_new(&self, downloads_on: bool) -> Page {
        let i = self.i;
        let c = &i.ctx;
        let mut sections = Vec::new();
        sections.push(self.section(
            "",
            vec![self.row(
                "konto",
                "Profil",
                RowControl::AccountCard(AccountCardPart {
                    name: i.account_name.clone(),
                    server: c.server_name.clone().unwrap_or_default(),
                    kind: i.kind,
                }),
            )],
        ));
        // Live TV takes the Downloads tab's slot on the narrow bar: the list opens from a row right under the account card, on
        // the phone and in the tablet's profile column alike (the tablet sidebar has no Downloads entry). The running count
        // stands as badge and line under the title; with nothing loading the value is the stored size.
        if i.live_tv && self.s.get(&keys::LIVE_AKTIV) && downloads_on {
            let running = i.downloads_running.filter(|n| *n > 0);
            let mut r = self.link(PageId::Downloads, "Downloads", None);
            r.control = RowControl::Link {
                page: PageId::DownloadsList,
                value: (running.is_none() && c.stored_downloads > 0).then(|| {
                    size_text(
                        c.stored_bytes,
                        decimal_separator(self.t.locale().language()),
                    )
                }),
                badge: i.downloads_running,
            };
            r.key = "downloadsListe".to_owned();
            r.under = running.map(|n| self.t.plural("%lld laden gerade", n, &[]));
            sections.push(self.section("", vec![r]));
        }
        let mut look = self.row("look", "Dein Look", RowControl::LookCard(i.look.clone()));
        look.shows_on = ShowsOn::NOT_TV;
        sections.push(self.section("", vec![look]));

        let mut features = self.features_section();
        if ShowsOn::for_seerr(i.kind, c.capabilities).includes(c.platform) {
            let value = c.seerr_connected.then(|| self.t.t("Verbunden"));
            features
                .rows
                .push(self.link(PageId::Seerr, "Anfragen (Bereich)", value));
        }
        sections.push(features);

        let downloads_value = Some(size_text(
            c.stored_bytes,
            decimal_separator(self.t.locale().language()),
        ));
        let mut links = vec![
            self.link(PageId::Home, "Startseite", Some(self.home_rows_value())),
            self.link(
                PageId::Playback,
                "Wiedergabe",
                Some(self.quality_label(self.quality())),
            ),
            self.link(PageId::Tiles, "Aussehen", None),
        ];
        if downloads_on {
            let mut d = self.link(PageId::Downloads, "Downloads", downloads_value);
            d.shows_on = ShowsOn::NOT_TV;
            links.push(d);
        }
        let mut server = self.link(PageId::ServerSync, "Server und Abgleich", None);
        server.under = c.server_name.clone();
        links.push(server);
        if i.show_admin {
            let mut r = self.link(
                PageId::Management,
                if i.management_mine {
                    "Meine Anfragen"
                } else {
                    "Verwaltung"
                },
                None,
            );
            r.control = RowControl::Link {
                page: PageId::Management,
                value: None,
                badge: i.admin_badge,
            };
            links.push(r);
        }
        sections.push(self.section("Einstellungen", links));

        let mut account = vec![
            self.action("kontoWechseln", "Konto wechseln", None),
            self.action("kontoHinzufuegen", "Konto hinzufügen", None),
            self.action("serverHinzufuegen", "Server hinzufügen", None),
        ];
        if i.kind.is_jellyfin_wire() {
            account.push(self.action("quickConnect", "Quick Connect", None));
        }
        let mut out = self.action("abmelden", "Abmelden", Some(ConfirmKind::SignOut));
        out.destructive = true;
        account.push(out);
        sections.push(self.section("Konto", account));

        let problem = vec![
            self.action("fehlerMelden", "Fehler melden", None),
            self.action("protokollTeilen", "Protokoll teilen", None),
            self.action("discord", "Discord beitreten", None),
        ];
        sections.push(self.section("Problem", problem));
        let mut licenses = self.link(PageId::Profile, "Open-Source-Lizenzen", None);
        licenses.key = "lizenzen".to_owned();
        licenses.icon = icon_of("lizenzen");
        sections.push(self.section(
            "Swiftly",
            vec![self.action("bewerten", "Swiftly bewerten", None), licenses],
        ));
        sections.push(self.section(
            "",
            vec![self.row(
                "version",
                "Version",
                RowControl::Version {
                    text: i.version.clone(),
                    supporter: i.supporter,
                },
            )],
        ));
        self.page(PageId::Profile, "Profil", sections)
    }

    // ---- Home ----

    fn home_items(&self) -> Vec<ReorderItem> {
        use crate::home_rows::HomeRowKind;
        self.scope_profile();
        let c = &self.i.ctx;
        let view = crate::home_rows::view(self.s, &c.server, c.seerr_connected, c.home_form());
        let scope = swiftly_library::LibraryScope::from_off(&c.libraries, &self.libraries_off());
        let genres = view.genres.clone();
        view.rows
            .into_iter()
            .filter_map(|e| match e.kind {
                HomeRowKind::Fixed { rail, on } => Some(ReorderItem {
                    id: e.id,
                    title: self.t.t(rail.lists_name()),
                    on,
                    removable: false,
                }),
                HomeRowKind::Seerr { section, on } => Some(ReorderItem {
                    id: e.id,
                    title: self.t.t(section.lists_name()),
                    on,
                    removable: false,
                }),
                HomeRowKind::Live { on } => Some(ReorderItem {
                    id: e.id,
                    title: self.t.t("Läuft gerade"),
                    on,
                    removable: false,
                }),
                HomeRowKind::Library { id, name, .. } => scope.shows(&id).then_some(ReorderItem {
                    id: e.id,
                    title: name,
                    on: true,
                    removable: true,
                }),
            })
            // The chosen genres come after the rows, each removable (`HomeEdit::RemoveGenre`).
            .chain(genres.into_iter().map(|g| ReorderItem {
                id: format!("genre:{g}"),
                title: g,
                on: true,
                removable: true,
            }))
            .collect()
    }

    fn libraries_off(&self) -> Vec<String> {
        self.scope_profile();
        self.s
            .get_for_server_only(&keys::BIBLIOTHEKEN_AUS, self.server())
    }

    fn days_label(&self, days: i64) -> String {
        match days {
            30 => self.t.t("30 Tage"),
            90 => self.t.t("90 Tage"),
            365 => self.t.t("1 Jahr"),
            RewatchChoice::NEVER_HIDE_DAYS => self.t.t("Nie"),
            n => self.t.plural("%lld Tage", n, &[]),
        }
    }

    /// "7 Reihen": the Home rows that are switched on.
    fn home_rows_value(&self) -> String {
        let on = self.home_items().iter().filter(|r| r.on).count();
        self.t
            .plural("%lld Reihen", i64::try_from(on).unwrap_or(i64::MAX), &[])
    }

    /// One switch per library, in groups; only where there is something to switch (two or more libraries).
    fn home_libraries(&self) -> Option<Page> {
        use swiftly_library::ScopeKind;
        let c = &self.i.ctx;
        if !swiftly_library::library_scope::offers_toggles(&c.libraries) {
            return None;
        }
        let groups =
            swiftly_library::library_scope::toggle_sections(&c.libraries, &self.libraries_off());
        let sections = groups
            .into_iter()
            .map(|g| {
                let (title_key, group) = match g.kind {
                    ScopeKind::Movies => ("Filme", "movies"), // l10n:keep (section title key, section() translates it)
                    ScopeKind::Shows => ("Serien", "shows"), // l10n:keep (section title key, section() translates it)
                    ScopeKind::Mixed => ("Gemischt", "mixed"), // l10n:keep (section title key, section() translates it)
                };
                let all_on = g.rows.iter().all(|r| r.on);
                let mut rows: Vec<Row> = g
                    .rows
                    .into_iter()
                    .map(|r| {
                        let mut row = self.switch(&format!("bibliothek:{}", r.id), "", r.on);
                        row.title = r.name;
                        row.enabled = r.enabled;
                        row.icon = Some("rectangle.stack");
                        row
                    })
                    .collect();
                let mut all = self.action(
                    &format!("bibliothekenGruppe:{group}"),
                    if all_on { "Alle aus" } else { "Alle ein" },
                    None,
                );
                all.icon = None;
                rows.push(all);
                self.section(title_key, rows)
            })
            .collect();
        Some(self.page(PageId::HomeLibraries, "Bibliotheken", sections))
    }

    fn home(&self) -> Page {
        let c = &self.i.ctx;
        let mut sections = vec![{
            let mut s = self.section(
                "Reihen",
                vec![
                    self.row(
                        "reihen",
                        "Reihen",
                        RowControl::Reorder {
                            items: self.home_items(),
                        },
                    ),
                    self.link(PageId::HomeAddRow, "Reihe hinzufügen", None),
                ],
            );
            s.footer = None;
            s
        }];

        let chips = self.s.get(&keys::GENRE_CHIPS);
        let mut display = vec![
            self.switch(
                "neuGetrennt",
                "Neuzugänge trennen",
                self.s.get(&keys::NEU_GETRENNT),
            ),
            {
                let mut one = self.switch(
                    "weiterschauenEineReihe",
                    "Weiterschauen und Nächste Folge in einer Reihe",
                    self.s.get(&keys::WEITERSCHAUEN_EINE_REIHE),
                );
                one.under = Some(
                    self.t
                        .t("Erst, was du angefangen hast, dann die nächste Folge anderer Serien"),
                );
                one
            },
            {
                // Not on a TV: there the genres are always their own rows.
                let mut form = self.choice(
                    "genreChips",
                    "Genres zeigen als",
                    vec![
                        Self::opt("rails", self.t.t("Reihen")),
                        Self::opt("chips", self.t.t("Chips")),
                    ],
                    if chips { "chips" } else { "rails" },
                );
                form.shows_on = ShowsOn::NOT_TV;
                form
            },
        ];
        if swiftly_library::library_scope::offers_toggles(&c.libraries) {
            let all = swiftly_library::library_scope::eligible(&c.libraries);
            let value = match swiftly_library::LibraryScope::from_off(
                &c.libraries,
                &self.libraries_off(),
            ) {
                swiftly_library::LibraryScope::All => self.t.t("Alle"),
                swiftly_library::LibraryScope::Only { on, .. } => self.t.t_args(
                    "%lld von %lld",
                    &[Arg::Int(on.len() as i64), Arg::Int(all.len() as i64)],
                ),
            };
            let mut l = self.link(PageId::HomeLibraries, "Bibliotheken", Some(value));
            l.shows_on = ShowsOn::NOT_TV;
            display.push(l);
        }
        sections.push(self.section("Anzeige", display));

        let rewatch = RewatchChoice::from_keys(&RewatchKeys {
            offered: self.s.get(&keys::NAECHSTE_WIEDERSCHAUEN),
            max_days: self.s.get(&keys::NAECHSTE_MAX_TAGE),
        });
        let mut levels = vec![30, 90, 365, RewatchChoice::NEVER_HIDE_DAYS];
        if !levels.contains(&rewatch.days) {
            levels.push(rewatch.days);
            levels.sort_unstable();
        }
        sections.push(self.section(
            "Nächste Folge",
            vec![
                self.switch("naechsteWiederschauen", "Wiederholungen", rewatch.offered),
                self.choice(
                    "naechsteMaxTage",
                    "Ausblenden nach",
                    levels.iter().map(|d| Self::opt(d.to_string(), self.days_label(*d))).collect(),
                    &rewatch.days.to_string(),
                ),
            ],
        ));

        let mut reset = self.action(
            "startZuruecksetzen",
            "Zurücksetzen",
            Some(ConfirmKind::ResetHome),
        );
        reset.destructive = true;
        sections.push(self.section("", vec![reset]));
        self.page(PageId::Home, "Startseite", sections)
    }

    fn home_add_row(&self) -> Page {
        let a = &self.i.addable;
        let add = |kind: &str, id: &str, name: &str| {
            let mut r = self.row(
                &format!("add:{kind}:{id}"),
                "",
                RowControl::Action {
                    confirm: None,
                    value: None,
                },
            );
            r.title = name.to_owned();
            r
        };
        let mut page = self.page(
            PageId::HomeAddRow,
            "Reihe hinzufügen",
            vec![
                self.section(
                    "Bibliotheken",
                    a.libraries
                        .iter()
                        .map(|(id, n)| add("library", id, n))
                        .collect(),
                ),
                self.section(
                    "Genres",
                    a.genres.iter().map(|g| add("genre", g, g)).collect(),
                ),
                self.section(
                    "Sammlungen",
                    a.collections
                        .iter()
                        .map(|(id, n)| add("collection", id, n))
                        .collect(),
                ),
            ],
        );
        // The lists' state goes through the reducer; the input flags are the events that happened.
        let mut load = reduce_page_load(
            PageLoad::Ready,
            PageLoadEvent::Reload {
                lists_missing: !a.loaded,
            },
        );
        if a.loaded {
            let empty = page
                .sections
                .is_empty()
                .then(|| self.t.t("Nichts mehr zum Hinzufügen"));
            load = reduce_page_load(load, PageLoadEvent::ListsArrived { empty });
            if a.offline {
                load = reduce_page_load(load, PageLoadEvent::NetError);
            }
        }
        page.load = load;
        page
    }

    // ---- Playback ----

    fn subtitle_keys(&self) -> SubtitleKeys {
        SubtitleKeys {
            language: self.s.get(&keys::UT_SPRACHE),
            auto: self.s.get(&keys::UT_AUTO),
        }
    }

    fn playback(&self) -> Page {
        let c = &self.i.ctx;
        let tv = c.platform == Platform::Tv;

        let q = self.quality();
        let quality = self.choice(
            "quality",
            "Qualität",
            Quality::options_with(c.can_convert, q)
                .into_iter()
                .map(|o| Self::opt(o.value(), self.quality_label(o)))
                .collect(),
            &q.value(),
        );

        // The limit on mobile data: only on phone and tablet (desktop and TV always count as Wi-Fi), and only
        // where the server may convert at all. "As on Wi-Fi" keeps today's behaviour.
        let mobile: i64 = self
            .s
            .get_for_server(&keys::BITRATEN_GRENZE_MOBIL, self.server());
        let mut mobile_options = vec![Self::opt(
            MOBILE_LIMIT_FOLLOWS_WIFI.to_string(),
            self.t.t("Wie im WLAN"),
        )];
        mobile_options.extend(BITRATE_LEVELS.iter().map(|&v| {
            Self::opt(
                v.to_string(),
                if v == 0 {
                    self.t.t("Unbegrenzt")
                } else {
                    self.mbit(v)
                },
            )
        }));
        let mut quality_mobile = self.choice(
            "bitratenGrenzeMobil",
            "Höchste Bitrate mit mobilen Daten",
            mobile_options,
            &mobile.to_string(),
        );
        quality_mobile.shows_on = ShowsOn::HANDHELD;
        quality_mobile.enabled = c.can_convert && q != Quality::Original;

        let audio: String = self.s.get(&keys::TON_SPRACHE);
        let audio_options =
            audio_language_selection(&self.t.t("Automatisch"), &self.t.t("Originalsprache"))
                .into_iter()
                .map(|l| Self::opt(l.value, l.name))
                .collect();

        let sk = self.subtitle_keys();
        let current = SubtitleChoice::from_keys(&sk);
        let mut sub_options = vec![
            Self::opt(SubtitleChoice::Off.value(), self.t.t("Aus")),
            Self::opt(SubtitleChoice::Automatic.value(), self.t.t("Automatisch")),
        ];
        for l in crate::language_list::subtitle_selection(&self.t.t("Aus"), self.t.locale()) {
            if !l.value.is_empty() {
                sub_options.push(Self::opt(SubtitleChoice::Language(l.value).value(), l.name));
            }
        }
        if !sub_options.iter().any(|o| o.value == current.value()) {
            sub_options.push(Self::opt(current.value(), sk.language.clone()));
        }
        let subtitles = self.choice("subtitles", "Untertitel", sub_options, &current.value());

        let summary = if c.subtitle_look_summary.is_empty() {
            self.t
                .t(SubtitleLook::read(self.s.get(&keys::UT_AUSSEHEN).as_deref()).entry_value())
        } else {
            c.subtitle_look_summary.clone()
        };
        let mut look = self.link(PageId::SubtitleLook, "Untertitel-Aussehen", Some(summary));
        look.key = "utAussehen".to_owned();

        let next_auto = self
            .s
            .get(&keys::NAECHSTE_AUTO)
            .or(c.account_next_auto)
            .unwrap_or(true);
        let skip = SkipPair::from_keys(self.s.get(&keys::ZURUECK_SEK), self.s.get(&keys::VOR_SEK));
        let skip_row = self.choice(
            "skip",
            "Sprungweite",
            SkipPair::options_with(skip)
                .into_iter()
                .map(|p| Self::opt(p.value(), format!("{} / {} s", p.back, p.forward)))
                .collect(),
            &skip.value(),
        );

        let mut quer = self.switch(
            "querformatFest",
            "Querformat sperren",
            self.s.get(&keys::QUERFORMAT_FEST),
        );
        quer.shows_on = ShowsOn::PHONE;
        quer.enabled = c.landscape_lock_possible;
        let mut player = vec![
            quer,
            {
                let mut r = self.switch(
                    "technikschild",
                    "Technische Daten",
                    self.s.get(&keys::TECHNIKSCHILD),
                );
                r.shows_on = ShowsOn::NOT_TV;
                r.under = Some(self.t.t("Zeigt Format und Bitrate"));
                r
            },
            {
                let mut r = self.switch(
                    "endzeitImPlayer",
                    "Endzeit im Player",
                    self.s.get(&keys::ENDZEIT_IM_PLAYER),
                );
                r.under = Some(self.t.t("Zeigt, wann der Titel endet"));
                r
            },
        ];
        // Remove the phone-only row by its key, not by position: `drain(0..2)` once covered "Querformat sperren" plus the
        // upright row; after that row moved, it removed "Technische Daten" on iPad, Mac and desktop too.
        if !c.landscape_lock_possible {
            player.retain(|r| r.key != "querformatFest");
        }
        let mut frame_rate = self.switch(
            "bildrateAnpassen",
            "Bildrate an den Film anpassen",
            self.s.get(&keys::BILDRATE_ANPASSEN),
        );
        frame_rate.shows_on = ShowsOn::TV;
        if tv {
            player.push(frame_rate);
        }

        self.page(
            PageId::Playback,
            "Wiedergabe",
            vec![
                self.section(
                    "Bild und Ton",
                    vec![
                        quality,
                        quality_mobile,
                        self.choice("tonSprache", "Ton", audio_options, &audio),
                        subtitles,
                        look,
                    ],
                ),
                self.section(
                    "Ablauf",
                    vec![
                        self.switch("naechsteAuto", "Nächste Folge automatisch", next_auto),
                        {
                            let mut r = self.switch(
                                "introAbspannAuto",
                                "Intro und Abspann überspringen",
                                self.s.get(&keys::INTRO_ABSPANN_AUTO),
                            );
                            r.under = Some(self.t.t("Auch Werbung, wenn der Server sie kennt"));
                            r
                        },
                        {
                            let mut r = self.switch(
                                "naechsteKnopfAus",
                                "Nächste-Folge-Knopf ausblenden",
                                self.s.get(&keys::NAECHSTE_KNOPF_AUS),
                            );
                            r.under = Some(
                                self.t
                                    .t("Automatisch weiter bleibt, wie du es eingestellt hast"),
                            );
                            r
                        },
                        skip_row,
                    ],
                ),
                self.section("Im Player", player),
            ],
        )
    }

    fn subtitle_look(&self) -> Page {
        let look = SubtitleLook::read(self.s.get(&keys::UT_AUSSEHEN).as_deref());
        let pick = |key: &str,
                    title_key: &'static str,
                    options: Vec<(String, &'static str)>,
                    current: String| {
            self.choice(
                key,
                title_key,
                options
                    .into_iter()
                    .map(|(v, k)| Self::opt(v, self.t.t(k)))
                    .collect(),
                &current,
            )
        };
        let name = |v: &dyn std::fmt::Debug| format!("{v:?}").to_lowercase();
        let mut file_style = self.switch(
            "utDateiStil",
            "Gestaltung aus der Datei übernehmen",
            look.keep_file_style,
        );
        if self.i.kind == ServerKind::Plex {
            // Plex always takes the design from the file.
            file_style.enabled = false;
            file_style.under = Some(
                self.t
                    .t("Bei Plex kommt die Gestaltung immer aus der Datei."),
            );
        }
        let mut reset = self.action(
            "utZuruecksetzen",
            "Zurücksetzen",
            Some(ConfirmKind::ResetSubtitleLook),
        );
        reset.enabled = !look.is_standard();
        self.page(
            PageId::SubtitleLook,
            "Untertitel-Aussehen",
            vec![
                self.section(
                    "Aussehen",
                    vec![
                        pick(
                            "utGroesse",
                            "Größe",
                            Size::ALL.iter().map(|s| (name(s), s.name_key())).collect(),
                            name(&look.size),
                        ),
                        pick(
                            "utFarbe",
                            "Farbe",
                            Colour::ALL
                                .iter()
                                .map(|s| (name(s), s.name_key()))
                                .collect(),
                            name(&look.colour),
                        ),
                        pick(
                            "utRand",
                            "Rand",
                            Outline::ALL
                                .iter()
                                .map(|s| (name(s), s.name_key()))
                                .collect(),
                            name(&look.outline),
                        ),
                        self.switch("utSchatten", "Schatten", look.shadow),
                        self.switch("utHintergrund", "Dunkler Hintergrund", look.background),
                        {
                            let mut c = pick(
                                "utHintergrundStaerke",
                                "Deckkraft",
                                BoxOpacity::ALL
                                    .iter()
                                    .map(|s| (name(s), s.name_key()))
                                    .collect(),
                                name(&look.box_opacity),
                            );
                            c.enabled = look.background;
                            c
                        },
                        pick(
                            "utPosition",
                            "Position",
                            [Position::Bottom, Position::Raised]
                                .iter()
                                .map(|s| (name(s), s.name_key()))
                                .collect(),
                            name(&look.position),
                        ),
                    ],
                ),
                self.section("Aufwendige Untertitel", vec![file_style, reset]),
            ],
        )
    }

    // ---- Tiles and Downloads ----

    fn tiles(&self) -> Page {
        let c = &self.i.ctx;
        let mut logo = self.switch(
            "titelAlsLogo",
            "Titel als Logo",
            self.s.get(&keys::TITEL_ALS_LOGO),
        );
        logo.shows_on = ShowsOn {
            desktop: false,
            ..ShowsOn::ALL
        };
        let mut watchers = self.switch(
            "gesehenVonAn",
            "Gesehen von",
            self.s.get(&keys::GESEHEN_VON_AN),
        );
        watchers.under = Some(self.t.t("Wer es auf deinem Server schon gesehen hat"));
        let mut look = self.row(
            "look",
            "Dein Look",
            RowControl::LookCard(self.i.look.clone()),
        );
        look.shows_on = ShowsOn::TV;
        let mut rows = vec![
            look,
            self.switch(
                "fortschritt",
                "Fortschritt auf Kacheln",
                self.s.get(&keys::FORTSCHRITT),
            ),
            self.switch("merklisteAn", "Merkliste", self.s.get(&keys::MERKLISTE_AN)),
        ];
        if c.watchers_plugin {
            rows.push(watchers);
        }
        if c.title_logo_honoured {
            rows.push(logo);
        }
        let mut lists = vec![self.switch(
            "alphabetAn",
            "Alphabet in Listen",
            self.s.get(&keys::ALPHABET_AN),
        )];
        let mut empty = self.switch(
            "leereSerienAusblenden",
            "Leere Serien ausblenden",
            self.s.get(&keys::LEERE_SERIEN_AUSBLENDEN),
        );
        empty.shows_on = ShowsOn::NOT_TV;
        lists.push(empty);
        let mut missing = self.switch(
            "fehlendeFolgenAn",
            "Fehlende Folgen zeigen",
            self.s.get(&keys::FEHLENDE_FOLGEN_AN),
        );
        missing.under = Some(
            self.t
                .t("Folgen, die der Server kennt, die aber nicht da sind, bleiben ausgegraut"),
        );
        // Plex lists no placeholders, so the row is only there for the Jellyfin wire (Jellyfin and Emby).
        missing.shows_on = if self.i.kind.is_jellyfin_wire() {
            ShowsOn::ALL
        } else {
            ShowsOn::NONE
        };
        lists.push(missing);
        let mut episode_image = self.switch(
            "folgenbildInListen",
            "Folgenbild in Listen",
            self.s.get(&keys::FOLGENBILD_IN_LISTEN),
        );
        episode_image.under = Some(
            self.t
                .t("Folgen zeigen ihr eigenes Bild statt des Serienposters"),
        );
        lists.push(episode_image);
        lists.push(self.switch(
            "sammlungenQuer",
            "Sammlungen im Querformat",
            self.s.get(&keys::SAMMLUNGEN_QUER),
        ));
        self.page(
            PageId::Tiles,
            if self.i.layout == ProfileLayout::New {
                "Aussehen"
            } else {
                "Kacheln und Listen"
            },
            vec![self.section("Kacheln", rows), self.section("Listen", lists)],
        )
    }

    /// The group "Funktionen" at the top of the profile: the one place where an area is switched on or off. The Start page
    /// only arranges the rows of the areas that are on.
    fn features_section(&self) -> Section {
        let c = &self.i.ctx;
        let mut live = self.switch(
            "liveAktiv",
            "Live TV (Beta)",
            self.i.live_tv && self.s.get(&keys::LIVE_AKTIV),
        );
        if !self.i.live_tv {
            live.enabled = false;
            live.under = Some(self.t.t("Dieser Server hat kein Live TV."));
        }
        let mut rows = vec![live];
        if c.capabilities.downloads && c.platform != Platform::Tv {
            let mut d = self.switch("downloadsAn", "Downloads", self.s.get(&keys::DOWNLOADS_AN));
            d.under = Some(self.t.t("Titel offline schauen"));
            // First in the group: the one switch most people look for (B23, "Download-Einstellung sichtbarer").
            rows.insert(0, d);
        }
        self.section("Funktionen", rows)
    }

    fn downloads(&self) -> Option<Page> {
        let c = &self.i.ctx;
        if !c.capabilities.downloads || c.platform == Platform::Tv {
            return None;
        }
        let on = self.s.get(&keys::DOWNLOADS_AN);
        let mut rows = Vec::new();
        let mut sections = Vec::new();
        if on {
            rows.push(self.switch(
                "nurUeberWLAN",
                "Nur über WLAN",
                self.s.get(&keys::NUR_UEBER_WLAN),
            ));
            rows.push(self.switch(
                "naechsteFolgeLaden",
                "Nächste Folge vorab laden",
                self.s.get(&keys::NAECHSTE_FOLGE_LADEN),
            ));
            let count = i64::try_from(c.stored_downloads).unwrap_or(i64::MAX);
            let mut meter = self.row(
                "downloadsSpeicher",
                "Speicher",
                RowControl::Meter {
                    used_bytes: c.stored_bytes,
                    total_bytes: self.i.disk_total_bytes,
                    text: size_text(
                        c.stored_bytes,
                        decimal_separator(self.t.locale().language()),
                    ),
                },
            );
            meter.under = Some(self.t.plural("%lld Titel auf diesem Gerät", count, &[]));
            sections.push(self.section("Speicher", vec![meter]));
        }
        if !rows.is_empty() {
            sections.insert(0, self.section("", rows));
        }
        Some(self.page(PageId::Downloads, "Downloads", sections))
    }

    // ---- Server, Advanced, Seerr ----

    fn server_sync(&self) -> Page {
        let c = &self.i.ctx;
        let i = self.i;
        let mut server = self.row(
            "serverInfo",
            "",
            RowControl::Info {
                value: c.server_version.clone().unwrap_or_default(),
            },
        );
        server.title = c.server_name.clone().unwrap_or_else(|| self.t.t("Server"));
        let mut check = self.row(
            "verbindungPruefen",
            "Verbindung prüfen",
            RowControl::Action {
                confirm: None,
                value: c.checking.then(|| self.t.t("Moment…")),
            },
        );
        check.under = c.check_result.clone();
        check.enabled = !c.checking;

        let mut sections = vec![self.section("", vec![server, check])];

        // Sync: Plex without a cloud on this device keeps its settings on the device and shows no row.
        let hidden = i.kind == ServerKind::Plex && !i.cloud_available;
        if !hidden {
            let server_ok = c.capabilities.settings_sync || i.kind == ServerKind::Plex;
            let sync_on = self.s.get(&keys::EINSTELLUNGEN_SYNC);
            let mut row = self.switch(
                "einstellungenSync",
                "Auf allen Geräten gleich",
                sync_on && server_ok,
            );
            let footer = match (&i.sync, server_ok) {
                (_, false) | (SyncFooter::NoServerSupport, _) => {
                    row.enabled = false;
                    Some(self.t.t("Server kann nicht abgleichen"))
                }
                (SyncFooter::ReadOnly, _) => {
                    row.enabled = false;
                    Some(self.t.t("Dein Konto darf auf dem Server nichts speichern."))
                }
                (SyncFooter::CloudOff, _) => {
                    row.enabled = false;
                    Some(
                        self.t
                            .t("iCloud ist aus. Schalte es in den Systemeinstellungen ein."),
                    )
                }
                (SyncFooter::Failed, _) => Some(
                    self.t
                        .t("Konnte nicht abgleichen. Es gilt, was auf diesem Gerät steht."),
                ),
                (SyncFooter::Running, _) => Some(self.t.t("Moment…")),
                (SyncFooter::Idle(Some(age)), _) if i.kind != ServerKind::Plex && sync_on => {
                    Some(self.t.t_args(
                        "Auf deinem Server gespeichert. Zuletzt abgeglichen: %@",
                        &[Arg::Str(age.clone())],
                    ))
                }
                (SyncFooter::Idle(None), _) if i.kind != ServerKind::Plex && sync_on => {
                    Some(self.t.t("Noch nicht abgeglichen."))
                }
                (SyncFooter::Idle(_), _) if i.kind == ServerKind::Plex => {
                    Some(self.t.t("In iCloud gespeichert."))
                }
                (SyncFooter::Off, _) | (SyncFooter::Idle(_), _) => {
                    (!sync_on).then(|| self.t.t("Diese Einstellungen bleiben auf diesem Gerät."))
                }
            };
            let mut s = self.section("Abgleich", vec![row]);
            s.footer = footer;
            sections.push(s);
        }

        let mut more = Vec::new();
        let mut seerr = self.link(
            PageId::Seerr,
            "Seerr",
            c.seerr_connected.then(|| self.t.t("Verbunden")),
        );
        seerr.under = Some(self.t.t("Anfragen, was noch nicht da ist"));
        seerr.shows_on = ShowsOn::for_seerr(i.kind, c.capabilities);
        more.push(seerr);
        let mut advanced = self.link(PageId::Advanced, "Erweitert", None);
        // What lies behind it: the network and header rows everywhere, deletion locks on Jellyfin, Discord on the desktop.
        let desktop = c.server_rows && c.discord_presence;
        advanced.under = Some(self.t.t(match (i.kind.is_jellyfin_wire(), desktop) {
            (true, true) => "Netzwerk, Header, Löschen, Discord",
            (true, false) => "Netzwerk, Header, Löschen",
            (false, true) => "Netzwerk, Header, Discord",
            (false, false) => "Netzwerk, Header",
        }));
        more.push(advanced);
        sections.push(self.section("", more));
        self.page(PageId::ServerSync, "Server und Abgleich", sections)
    }

    fn advanced(&self) -> Page {
        let c = &self.i.ctx;
        let mut headers = self.link(
            PageId::Headers,
            "Eigene Header",
            Some(if c.own_headers > 0 {
                c.own_headers.to_string()
            } else {
                self.t.t("Keine")
            }),
        );
        headers.under = Some(self.t.t("Für einen Dienst vor dem Server"));
        let mut lock = self.switch(
            "loeschenSperren",
            "Löschen vom Server sperren",
            self.s.get(&keys::LOESCHEN_SPERREN),
        );
        lock.shows_on = if self.i.kind.is_jellyfin_wire() {
            ShowsOn::NOT_TV
        } else {
            ShowsOn::NONE
        };
        let mut network = Vec::new();
        if c.buffer_level_honoured {
            let level = self.s.buffer_level();
            network.push(
                self.choice(
                    "pufferstufe",
                    "Netzwerk",
                    BufferLevel::ALL
                        .iter()
                        .map(|l| {
                            Self::opt(
                                l.raw(),
                                match l {
                                    BufferLevel::Normal => self.t.t_package("Normal"),
                                    BufferLevel::Bad => self.t.t("Schlecht"),
                                },
                            )
                        })
                        .collect(),
                    level.raw(),
                ),
            );
        }
        let mut extras = Vec::new();
        let mut discord = self.switch(
            "discordAnzeigen",
            "Discord",
            self.s.get(&keys::DISCORD_ANZEIGEN),
        );
        discord.shows_on = if c.discord_presence {
            ShowsOn::DESKTOP
        } else {
            ShowsOn::NONE
        };
        extras.push(discord);
        let mut scale = self.choice(
            "oberflaecheGroesse",
            "Größe der Oberfläche",
            swiftly_settings::options::UI_SCALE_LEVELS
                .iter()
                .map(|p| Self::opt(p.to_string(), format!("{p} %")))
                .collect(),
            &self.s.get(&keys::OBERFLAECHE_GROESSE).to_string(),
        );
        scale.shows_on = if c.ui_scale_offered {
            ShowsOn::DESKTOP
        } else {
            ShowsOn::NONE
        };
        extras.push(scale);
        let mut ask = self.switch(
            "askProfileAtLaunch",
            "Beim Start fragen, wer schaut",
            self.s.get(&keys::ASK_PROFILE_AT_LAUNCH),
        );
        ask.shows_on = ShowsOn::TV;
        extras.push(ask);
        self.page(
            PageId::Advanced,
            "Erweitert",
            vec![
                self.section("", vec![headers, lock]),
                self.section("Netzwerk", network),
                self.section("", extras),
            ],
        )
    }

    fn seerr(&self) -> Option<Page> {
        let c = &self.i.ctx;
        if !ShowsOn::for_seerr(self.i.kind, c.capabilities).includes(c.platform) {
            return None;
        }
        let (dot, text) = match self.i.seerr.as_ref().map(|s| s.phase) {
            _ if c.seerr_connected => (StatusDot::Good, self.t.t("Verbunden")),
            Some(SetupPhase::Connected) => (StatusDot::Good, self.t.t("Verbunden")),
            Some(SetupPhase::SigningIn) => (StatusDot::Busy, self.t.t("Moment…")),
            Some(SetupPhase::Failed) => (StatusDot::Bad, self.t.t("Nicht erreichbar")),
            _ => (StatusDot::Quiet, self.t.t("Nicht verbunden")),
        };
        let mut status = self.row(
            "seerrStatus",
            "Seerr",
            RowControl::Status { state: dot, text },
        );
        status.under = self.i.seerr.as_ref().and_then(|s| s.address.clone());
        let mut rows = vec![status];
        let mut sections = Vec::new();
        if c.seerr_connected {
            sections.push(self.section(
                "",
                vec![{
                    let mut r = self.switch(
                        "seerrArrivalHint",
                        "Ankunft-Hinweise",
                        self.s.get(&keys::SEERR_ARRIVAL_HINT),
                    );
                    r.under = Some(
                        self.t
                            .t("Zeigt auf Start, wenn ein angefragter Titel da ist."),
                    );
                    r
                }],
            ));
            let mut off = self.action(
                "seerrTrennen",
                "Verbindung trennen",
                Some(ConfirmKind::DisconnectSeerr),
            );
            off.destructive = true;
            sections.push(self.section("", vec![off]));
        }
        sections.insert(0, self.section("", std::mem::take(&mut rows)));
        Some(self.page(PageId::Seerr, "Seerr", sections))
    }
}
