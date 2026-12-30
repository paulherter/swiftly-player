//! The whole app in one window (`--demo app`): the four tabs (Start, Filme, Serien, Suche) over the scripted demo
//! server, and the Detail and Series pages pushed over them with the nav animation. Each screen keeps its own UI; this
//! type routes input to the one in front, switches tabs, pushes titles and composes the draw lists.

use crate::browse;
use crate::detail_screen::DetailScreen;
use crate::downloads_screen::{DownloadsScreen, Scenario as DlScenario};
use crate::home::HomeScreen;
use crate::home_data::Scenario;
use crate::library_screen::{Kind, LibraryScreen};
use crate::login_screen::{LoginScreen, Start};
use crate::pages_screen::{Kind as PageKind, PageScreen};
use crate::player_screen::{PlayerKey, PlayerScenario, PlayerScreen};
use crate::search_screen::SearchScreen;
use crate::series_screen::SeriesScreen;
use crate::settings_screen::{Dest, SettingsScreen, on_canvas};
use crate::title_fade::TitleFade;
use crate::whats_new_sheet::SheetTap;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_motion::catalogue::Id;
use swiftly_render::{DrawList, RgbaImage};
use swiftly_support::gift_flow::{CLAIM_MS, GiftOutcome};
use swiftly_ui::field::TextHit;
use swiftly_ui::nav::{Layers, Nav, NavStyle};
use swiftly_ui::window_rows::{self, metric};
use swiftly_ui::{Cx, Env, NavKey, Outcome};

/// A title page pushed over a tab.
enum Top {
    Detail(Box<DetailScreen>),
    Series(Box<SeriesScreen>),
    Settings(Box<SettingsScreen>),
    Downloads(Box<DownloadsScreen>),
    Live(Box<crate::live_page::LivePage>),
    Login(Box<LoginScreen>),
    Page(Box<PageScreen>),
}

/// How a page opens again: what the Mac's `PagesTarget` is to its stack.
#[derive(Clone, Debug, PartialEq)]
enum Rec {
    Title(crate::title_target::Target),
    Genre(String),
    Collection {
        id: String,
        name: String,
        /// `movies` or `tvshows`; `None`: everything in it (from a library row of Start).
        art: Option<String>,
    },
    Playlist {
        id: String,
        name: String,
        art: String,
    },
    Person(crate::pages_screen::PersonTap),
    Settings,
    Accounts,
    /// A scripted page of the demo.
    Demo(PageKind),
}

/// Where the window stood: the section and its whole page stack (`Navigator.Place`).
#[derive(Clone, Debug, PartialEq)]
struct Place {
    tab: usize,
    pages: Vec<Rec>,
}

/// The account list over the stored accounts of the real app.
/// The server kind as the account list shows it.
/// What the strip says when the server gave no plan to play (`PlayControls.swift:113`): it names the server, not just
/// "failed", so with several servers it is clear which one is meant.
pub fn plan_refused_text(server: Option<&str>) -> String {
    swiftly_l10n::t_args(
        "Die Wiedergabe hat nicht geklappt. Von %@ kamen keine Daten zum Abspielen.",
        &[server.unwrap_or(swiftly_l10n::tr("dem Server")).into()],
    )
}

fn kind_label(kind: swiftly_jellyfin::ServerKind) -> &'static str {
    match kind {
        swiftly_jellyfin::ServerKind::Plex => "Plex",
        swiftly_jellyfin::ServerKind::Emby => "Emby",
        _ => "Jellyfin",
    }
}

/// The sign-in screen with the pictures of the app's hub, when there is one.
fn with_hub(l: LoginScreen, hub: &Option<Rc<crate::hub::ImageHub>>) -> LoginScreen {
    match hub {
        Some(h) => l.with_images(Rc::clone(h)),
        None => l,
    }
}

/// The "Neu anmelden nötig" rows, one per server whose saved accounts could not be read or whose token was refused, in the
/// order of `Core::sign_in_rows`, each with who was signed in and where.
fn broken_rows(core: &crate::live::Core) -> Vec<crate::login_screen::SignInLine> {
    core.sign_in_lines()
        .into_iter()
        .map(|(r, under)| crate::login_screen::SignInLine {
            key: r.row_key(),
            name: kind_label(r.kind).to_owned(),
            under,
        })
        .collect()
}

/// The sign-in of the row `key` of [`broken_rows`]: on the page of the refused server, as the core kept it (`AddServerFlow`).
/// plex.tv signs in without an address: straight to its code. A row that is gone by now opens the server picker.
fn sign_in_again_screen(env: Env, cx: Cx, core: &Arc<crate::live::Core>, key: &str) -> LoginScreen {
    use swiftly_jellyfin::ServerKind;
    let s = LoginScreen::live(env, cx, core.sign_in_backend());
    let rows = core.sign_in_rows();
    let Some(row) = rows.iter().find(|r| r.row_key() == key) else {
        return s.into_add();
    };
    if row.kind == ServerKind::Plex {
        let mut s = s.into_add();
        s.start_kind(crate::login_mac::Kind::Plex);
        return s;
    }
    let (address, user) = row
        .hint
        .as_ref()
        .map(|h| (h.server_url.clone(), h.user_name.clone()))
        .unwrap_or_default();
    s.into_entry(swiftly_uniffi::LoginFlowEntry::SignInAgain {
        user,
        address: address.clone(),
        kind: row.kind,
    })
    .for_refused(row.kind, address)
}

/// Where "Konto hinzufügen" opens the sign-in (`AddServerFlow`): on the server in use, whose kind the core
/// starts at its own first page. Without an account the picker comes.
fn add_account_entry(used: Option<swiftly_vm::AccountRef>) -> swiftly_uniffi::LoginFlowEntry {
    use swiftly_uniffi::LoginFlowEntry;
    used.map_or(LoginFlowEntry::AddServer, |a| LoginFlowEntry::AddAccount {
        server: a.base_url,
        kind: a.server_kind,
    })
}

/// The accounts page of the touch and TV forms; the desktop shows "Konto" of the profile ([`Suite::show_accounts`]).
fn accounts_screen(env: Env, cx: Cx, core: &crate::live::Core) -> LoginScreen {
    let list = core.accounts_list();
    let active = list.iter().position(|e| e.active).unwrap_or(0);
    let broken = broken_rows(core);
    LoginScreen::with_accounts(
        env,
        cx,
        list.into_iter()
            .map(|e| (e.name, format!("{} · {}", kind_label(e.kind), e.server)))
            .collect(),
        active,
    )
    .with_unreadable(broken, core.sign_in_notice())
}

/// How long Start stays loaded and quiet before "Was ist neu" comes (`LookGift.quietAfterHome`).
const WHATS_NEW_QUIET_MS: f64 = 3000.0;

/// The version whose "Was ist neu" is meant; `SWIFTLY_WHATSNEW_VERSION` stands in for it in the proof runs.
fn whats_new_version() -> String {
    std::env::var("SWIFTLY_WHATSNEW_VERSION")
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned())
}

/// The answer of a fetch of an episode: its season id and number.
type FreshSeason = std::sync::mpsc::Receiver<(Option<String>, Option<i64>)>;

/// The app: four tab screens and at most one pushed title page.
pub struct Suite {
    cx: Cx,
    env: Env,
    tab: usize,
    home: HomeScreen,
    movies: LibraryScreen,
    series: LibraryScreen,
    /// "Merkliste": its own page, reached from the sidebar (tab 4).
    watch: LibraryScreen,
    search: SearchScreen,
    top: Option<Top>,
    player: Option<Box<PlayerScreen>>,
    /// Live TV while its player is in front: the session behind the player screen.
    live_tv: Option<Arc<crate::live_tv::LiveTv>>,
    /// The live player is the player in front (its zap keys, its session).
    live_playing: bool,
    /// Whether the server offers Live TV (0 unknown, 1 yes, 2 no) and the account it was asked for.
    live_avail: Option<(String, Arc<std::sync::atomic::AtomicU8>)>,
    /// The engine and its feed, built when Live TV first opens.
    live_engine: Option<crate::live_play::Engines>,
    /// The sidebar width the pages were last laid out for (`sidebar_width`), and whether the stored fold state was read.
    side_seen: f32,
    side_loaded: bool,
    /// Start's "Läuft gerade" shelf: when the core's channels were read last (ms), and whether Start asked for them.
    shelf_read: f64,
    shelf_opened: bool,
    /// The account the shelf's Live TV was built for, and until when frames are wanted while its channels arrive (ms).
    shelf_key: String,
    /// The word, the version of the channel list and the minute the search page's channels were read for.
    search_channels_seen: Option<(String, u64, i64)>,
    shelf_until: f64,
    logged: (usize, usize),
    clock: f64,
    snow: crate::snow::Snow,
    /// The window has the focus.
    window_front: bool,
    seen: [usize; 5],
    /// Titles already fetched ahead by a rest on their tile (`account:id`).
    prefetched: std::collections::HashSet<String>,
    /// The fresh season of an episode that opened its series page (`SeasonTarget`): the series id and the answer.
    fresh_season: Option<(String, FreshSeason)>,
    pushes: usize,
    /// The Start settings the Start page was built from (`home_data::live_fingerprint`), and when they were last read.
    home_settings: (String, f64),
    /// The bookmarks whose pages are open, the newest last (`SidebarMark`): the title id, the tab it was opened on, the depth
    /// of the stack below it and the length of the trail. Cleared when that page closes or the tab changes (`MainView`: `onChange(of: paths.count)` / `onChange(of: section)`).
    side_mark: Vec<(String, usize, usize, usize)>,
    /// The list changes Start has already reloaded for (`desk::list_changes`).
    home_seen: u64,
    /// The travel of a form page: on the desktop the profile's cover, on the other form factors every form page. Position 0
    /// = base page, 1 = form page.
    slide: Option<Nav<u8>>,
    /// The coming and going of the sign-in and accounts page on the desktop: as every page over a section.
    form: Option<TitleFade>,
    sliding_out: bool,
    /// The real app (`None`: the demo).
    live: Option<Rc<crate::live::Wiring>>,
    /// The support records and the watch-time counter (real app only), and whether the player was open at the last look.
    support: Option<(crate::support_card::SupportCard, bool)>,
    /// The status of a pasted key was withdrawn in the background (`support_key::keep_fresh`).
    #[cfg(feature = "share")]
    key_ended: Arc<std::sync::atomic::AtomicBool>,
    /// The looks panel over Start (real app only), and when it is to open after the page above Start slid away.
    looks: Option<crate::looks_panel::LooksPanel>,
    looks_at: Option<f64>,
    /// The core of the real app, kept to rebuild the tabs after the sign-in.
    core: Option<std::sync::Arc<crate::live::Core>>,
    /// The real app keeps asking for frames until this time (ms) after the last input or start.
    busy_until: f64,
    /// A title being prepared for the player.
    starting: Option<crate::login_screen::Pending<Result<crate::live_play::Prepared, String>>>,
    /// The live read behind an open season sheet.
    season_read: Option<crate::live_downloads::SeasonRead>,
    /// The last read that ended while its sheet stayed open: "Erneut versuchen" starts it again.
    season_ended: Option<crate::live_downloads::SeasonRead>,
    /// The server items of the finished files the list lost, on their way to the Downloads page (u2-1b).
    reclaim_read: Option<std::sync::mpsc::Receiver<Vec<swiftly_downloads::DownloadItem>>>,
    film_read: Option<crate::live_downloads::FilmRead>,
    /// The request behind the last Play, for Retry on the plan-failed screen.
    last_play: Option<crate::live_play::PlayRequest>,
    /// The two history arrows of the 52 pt strip.
    arrows: crate::desk::NavArrows,
    /// The search field and the profile picture right of the arrows on a root page.
    top_row: crate::desk::TopRow,
    /// The menu under the picture of the top row.
    me: crate::profile_menu::ProfileMenu,
    /// Knows the name of the server in use (the menu's line of a person says it).
    server_look: Option<crate::server_check::LiveCheck>,
    /// The short message at the bottom of the content (a refused plan).
    hint: crate::desk::HintBar,
    /// The hint about the Discord after a few finished titles, and when it is due (ms).
    discord: crate::desk::DiscordCard,
    /// The mini player of another device's playback and the player it opens.
    elsewhere: crate::elsewhere::ElsewhereLayer,
    /// "Was ist neu" after an update, and since when Start has been loaded and quiet (ms; `None`: not yet).
    whats_new: crate::whats_new_sheet::WhatsNewSheet,
    /// The support page, made when it first opens.
    #[cfg(feature = "share")]
    support_page: Option<crate::share_window::SupportWindow>,
    /// How far the settings window has stepped aside for the support page (0..1).
    aside: swiftly_ui::Animated,
    /// When the app came up, for the hint's quiet first minute.
    #[cfg(feature = "share")]
    up_since: Option<f64>,
    whats_new_since: Option<f64>,
    whats_new_done: bool,
    /// Where the gift sheet stands (core `GiftFlow`), and when the pick-up animation ends (ms).
    gift: swiftly_support::gift_flow::GiftFlow,
    claim_at: Option<f64>,
    /// "Problem melden" over the page or the player, with the Seerr desk its rule and send run on.
    report: crate::report_sheet::ReportSheet,
    /// "Vom Server löschen" over the page (the same desk and rule as the report).
    delete: crate::delete_sheet::DeleteSheet,
    report_desk: Option<crate::seerr_desk::Desk>,
    report_checked: f64,
    /// When the open app last asked a Swiftly Engine whether requests are on.
    requests_checked: f64,
    /// The address the Seerr blocks of Start and the search speak to.
    seerr_at: Option<String>,
    /// The panel of watching together and continuing on this device, over everything but the player.
    together_ui: crate::together_ui::TogetherUi,
    /// When the groups and devices were last asked for (ms of the suite clock).
    together_at: f64,
    /// The panel that shows the picture leaving for another device, and when it opened.
    /// The next title comes from the group: if it cannot open here, the group is told.
    group_start: bool,
    nudge: Option<(swiftly_vm::Nudge, f64)>,
    /// The player may ask the host to move its window.
    win_action: Option<crate::desk::WinAction>,
    /// The window asked to close.
    quit: bool,
    /// The pushed page of each area while another area is in front (a stack per area).
    parked: [Option<Top>; 5],
    /// Pages below the page in front that came back when it closes: a title page under the person page opened from it.
    under: Vec<Top>,
    /// A press that began in the sidebar while a page is pushed: it belongs to the tabs.
    side_press: bool,
    /// Counts the presses that make a double and a triple click.
    clicks: swiftly_ui::field::Clicks,
    /// The mouse went down on a text field.
    text_press: Option<TextPress>,
    /// Shift is held.
    shift: bool,
    /// The change of section in progress: since when its content comes in (`None` with [`Self::section_due`]: from the next
    /// frame on). The section left is gone at once.
    section: Option<f64>,
    section_due: bool,
    /// The window before the sign-in gave way to the app or the app to the sign-in, and since when it fades.
    phase: Option<(DrawList, Option<f64>)>,
    /// The player's coming and going over the page.
    recede: crate::player_recede::PlayerRecede,
    /// The frame just built is the player's (it can open and close within one), and which quads are its page.
    drew_player: bool,
    page_quads: std::ops::Range<usize>,
    /// The page's quads between the two layers of its snow, in the list being built; `None` without snow.
    in_snow: Option<std::ops::Range<usize>>,
    /// A menu or a sheet of a page lies over the whole window (last frame): the top row takes no click.
    held_window: bool,
    /// The tabs visited before this one, oldest first, and the ones left by going back (the Mac's window history).
    history: Vec<Place>,
    future: Vec<Place>,
    /// What lies on each section's page stack, as records that can open it again.
    trail: [Vec<Rec>; 5],
    /// The section's stack as it was when it was left (the profile is dropped on the way out, history keeps it).
    leaving: Option<Vec<Rec>>,
    /// Pages that close on a history step: their closing is no new step.
    silent_pops: usize,
    /// The pages below the page in front of a section that is not in front.
    parked_under: [Vec<Top>; 5],
    /// How many pages of the tab's trail lay below "Anfragen" when it was opened.
    requests_at: usize,
    /// A back or forward step is switching the tab: not a new place.
    stepping: bool,
    /// The account switch while it runs, with the account to activate when the picture has flown.
    stage: Option<RunningStage>,
    /// "Wer schaut?" over the window at a cold start (`WhoWatchesCover`).
    who: Option<crate::who_cover::WhoCover>,
    /// The picture hub of the live app: one per window, kept over account changes (each hub claims its own rows of the
    /// shared image page, which is never given back).
    hub: Option<Rc<crate::hub::ImageHub>>,
    /// The returns of a silent server the pictures know of (see `net::server_returns`).
    returns: u64,
    /// The navigation state machine: what the sidebar highlights and which way each transition goes.
    nav: crate::nav_machine::NavState,
    /// A panel is sliding out because the user chose another sidebar page; the page then shown is already in place.
    panel_closing: bool,
    /// The page to show once the leaving panel is gone (Downloads is a page, not part of the tab stack).
    after_panel: Option<crate::nav_machine::Page>,
    /// The page an add sheet floats over (the Downloads screen in front draws only the sheet); `None` over a tab itself.
    under_sheet: Option<Top>,
    /// The add sheet over a tab, drawn after the tab's top row so it lies over that too.
    sheet_over: Option<DrawList>,
    /// Where the pointer last was (window points; `None` outside the window) and which page it was last told about:
    /// when the page under a resting pointer changes, hover is worked out again (the Mac's tracking areas do it).
    pointer_at: Option<(f32, f32)>,
    /// Where the pointer last was, kept when it leaves the window: what opens by itself hangs there (`SwiftlyPointerSpot.last`).
    pointer_last: Option<(f32, f32)>,
    /// With a page pushed over the base page, the pointer's last move went to the base page's strip (the sidebar):
    /// the two pages are separate `Ui`s, so the one the pointer jumps away from is told it left (else its hover stays).
    side_hot: bool,
    /// A click hid this tooltip at this point: the page the click opened keeps it hidden while the pointer rests there.
    press_tip: Option<((f32, f32), String)>,
    hover_page: (usize, u8, bool, bool),
    /// How far the page behind a moving page or panel is shifted this frame (points; tests, measuring).
    last_below_dx: f32,
    /// The last drawn cover, also the inverse map for its pointer events.
    profile_dy: f32,
    /// How far the profile cover is up (0 closed, 1 at rest): the window strip blends with it.
    profile_p: f32,
    profile_press_dy: Option<f32>,
    /// The press in progress began on the profile's list beside a sign-in page.
    list_press: bool,
    /// The pointer is on that list.
    list_hot: bool,
    /// The X on such a page closes the profile with it ([`Self::close_place`]).
    place_closing: bool,
    /// The app is being drawn behind the settings window: nobody touches it, nothing leads on.
    behind: bool,
    /// The page in front carried the mini player.
    mini_shown: bool,
    /// This frame shows the settings window ([`Self::frame_window`]).
    drew_window: bool,
    /// What a `swiftly://` link is doing (`link_route::reduce`) and the read behind it.
    link: crate::link_route::LinkState,
    link_fetch: Option<crate::login_screen::Pending<Option<crate::link_route::Found>>>,
}

/// An account switch on its way (`AccountTransition.swift`).
struct RunningStage {
    /// The page that was left, on its way out.
    still: Option<crate::switch_stage::Still>,
    /// The account key to make active at the stage's change time (`None`: already active).
    pending: Option<String>,
    /// The first frame (ms), from which everything is timed.
    since: Option<f64>,
}

/// Runs `$e` with `$s` bound to the screen of the tab in front.
macro_rules! front {
    ($self:ident, $s:ident => $e:expr) => {
        match $self.tab {
            0 => {
                let $s = &mut $self.home;
                $e
            }
            1 => {
                let $s = &mut $self.movies;
                $e
            }
            2 => {
                let $s = &mut $self.series;
                $e
            }
            4 => {
                let $s = &mut $self.watch;
                $e
            }
            _ => {
                let $s = &mut $self.search;
                $e
            }
        }
    };
}

/// Runs `$e` with `$s` bound to the pushed page.
macro_rules! on_top {
    ($t:expr, $s:ident => $e:expr) => {
        match $t {
            Top::Detail($s) => $e,
            Top::Series($s) => $e,
            Top::Settings($s) => $e,
            Top::Downloads($s) => $e,
            Top::Live($s) => $e,
            Top::Login($s) => $e,
            Top::Page($s) => $e,
        }
    };
}

impl Suite {
    /// The app for `env` (the idiom of `env` decides the form factor).
    pub fn new(env: Env, cx: Cx) -> Suite {
        Suite::with_state(env, cx, Scenario::Ready)
    }

    /// The demo app with every screen starting in the scripted server state `state` (`--demo app --state S`).
    pub fn with_state(env: Env, cx: Cx, state: Scenario) -> Suite {
        crate::desk::set_card(crate::desk::Card::Demo);
        let ready = match state {
            Scenario::Ready => browse::Scenario::Ready,
            Scenario::Loading => browse::Scenario::Loading,
            Scenario::Offline => browse::Scenario::Offline,
            Scenario::Empty => browse::Scenario::Empty,
            Scenario::Worst => browse::Scenario::Worst,
        };
        let mut home = HomeScreen::new(env, cx.clone(), state);
        // The demo server has the genre chips on.
        // l10n:demo (made-up chips of the demo server)
        home.set_chips(
            [
                "Drama",
                // l10n:demo
                "Kom\u{f6}die",
                "Krimi",
                "Science-Fiction",
                "Dokumentarfilm",
                "Thriller",
            ]
            .map(String::from)
            .to_vec(),
        );
        Suite {
            home,
            movies: LibraryScreen::new(env, cx.clone(), &Kind::Movies, ready),
            series: LibraryScreen::new(env, cx.clone(), &Kind::Series, ready),
            watch: LibraryScreen::new(env, cx.clone(), &Kind::Watchlist, ready),
            search: SearchScreen::new(env, cx.clone(), ready, &[]),
            arrows: crate::desk::NavArrows::new(env, cx.clone()),
            top_row: crate::desk::TopRow::new(env, cx.clone()),
            me: crate::profile_menu::ProfileMenu::new(env, cx.clone()),
            server_look: None,
            hint: crate::desk::HintBar::new(env, cx.clone()),
            discord: crate::desk::DiscordCard::new(Self::profile_env(env), cx.clone()),
            elsewhere: crate::elsewhere::ElsewhereLayer::new(env, cx.clone()),
            whats_new: crate::whats_new_sheet::WhatsNewSheet::new(
                Self::profile_env(env),
                cx.clone(),
            ),
            #[cfg(feature = "share")]
            support_page: None,
            aside: swiftly_ui::Animated::new(0.0),
            #[cfg(feature = "share")]
            up_since: None,
            whats_new_since: None,
            whats_new_done: false,
            gift: swiftly_support::gift_flow::GiftFlow::default(),
            claim_at: None,
            report: crate::report_sheet::ReportSheet::new(env, cx.clone()),
            delete: crate::delete_sheet::DeleteSheet::new(env, cx.clone()),
            report_desk: None,
            report_checked: f64::MIN,
            requests_checked: 0.0,
            seerr_at: None,
            together_ui: crate::together_ui::TogetherUi::new(env, cx.clone()),
            together_at: f64::NEG_INFINITY,
            group_start: false,
            nudge: None,
            win_action: None,
            quit: false,
            parked: Default::default(),
            under: Vec::new(),
            side_press: false,
            clicks: Default::default(),
            text_press: None,
            shift: false,
            section: None,
            section_due: false,
            phase: None,
            recede: crate::player_recede::PlayerRecede::new(),
            drew_player: false,
            page_quads: 0..0,
            in_snow: None,
            held_window: false,
            cx,
            env,
            tab: 0,
            top: None,
            player: None,
            live_tv: None,
            live_playing: false,
            live_avail: None,
            live_engine: None,
            side_seen: crate::sidebar_width::OPEN,
            side_loaded: false,
            shelf_read: f64::NEG_INFINITY,
            shelf_opened: false,
            shelf_key: String::new(),
            search_channels_seen: None,
            shelf_until: 0.0,
            logged: (0, 0),
            clock: 0.0,
            snow: Default::default(),
            window_front: true,
            seen: [0; 5],
            prefetched: std::collections::HashSet::new(),
            fresh_season: None,
            pushes: 0,
            home_settings: (String::new(), 0.0),
            side_mark: Vec::new(),
            home_seen: crate::desk::list_changes(),
            slide: None,
            form: None,
            sliding_out: false,
            live: None,
            support: None,
            #[cfg(feature = "share")]
            key_ended: Arc::default(),
            looks: None,
            looks_at: None,
            core: None,
            busy_until: 0.0,
            starting: None,
            season_read: None,
            season_ended: None,
            reclaim_read: None,
            film_read: None,
            last_play: None,
            history: Vec::new(),
            future: Vec::new(),
            trail: Default::default(),
            leaving: None,
            under_sheet: None,
            sheet_over: None,
            pointer_at: None,
            pointer_last: None,
            side_hot: false,
            press_tip: None,
            hover_page: (0, 0, false, false),
            silent_pops: 0,
            parked_under: Default::default(),
            requests_at: 0,
            stepping: false,
            stage: None,
            who: None,
            hub: None,
            returns: crate::net::server_returns(),
            nav: crate::nav_machine::NavState::default(),
            panel_closing: false,
            after_panel: None,
            last_below_dx: 0.0,
            profile_dy: 0.0,
            profile_p: 0.0,
            profile_press_dy: None,
            list_press: false,
            list_hot: false,
            place_closing: false,
            behind: false,
            mini_shown: false,
            drew_window: false,
            link: crate::link_route::LinkState::Idle,
            link_fetch: None,
        }
    }

    /// The real app: tabs over the stored account, or the sign-in flow when there is none.
    pub fn new_live(env: Env, cx: Cx, core: std::sync::Arc<crate::live::Core>) -> Suite {
        crate::live::install(None);
        let mut s = Suite::new(env, cx);
        s.core = Some(core);
        s.reload_live();
        s.open_who();
        s
    }

    /// The cold start's "Wer schaut?" (`AskAtLaunchRule.asks`): more than one person signed in and "Beim Start fragen, wer
    /// schaut" on (unset means on). `SWIFTLY_OPEN_WHO` opens it for one person as well (the Catalyst `-SwiftlyOpenWho`).
    fn open_who(&mut self) {
        let (Some(core), Some(_)) = (self.core.clone(), self.live.as_ref()) else {
            return;
        };
        if self.env.idiom != swiftly_ui::Idiom::Desktop {
            return;
        }
        let list = core.accounts_list();
        let people = list
            .iter()
            .map(|e| e.name.trim().to_lowercase())
            .collect::<std::collections::HashSet<_>>()
            .len();
        let settings =
            swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(std::sync::Arc::<
                swiftly_settings::JsonFileStore,
            >::clone(
                &core.settings
            )));
        let on = settings.get(&swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH);
        let forced = std::env::var_os("SWIFTLY_OPEN_WHO").is_some();
        if !forced && !(people > 1 && on) {
            return;
        }
        let host_of = |address: &str| {
            address
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_owned()
        };
        let host = list
            .iter()
            .find(|e| e.active)
            .map(|e| host_of(&e.server))
            .unwrap_or_default();
        let people: Vec<crate::who_cover::Person> = list
            .into_iter()
            .map(|e| crate::who_cover::Person {
                address: core.avatar_address(&e.key),
                server: host_of(&e.server),
                key: e.key,
                name: e.name,
                active: e.active,
            })
            .collect();
        // Start's rows are built and wait behind the cover (`LaunchEntrance.begin`).
        self.home.hold_rows();
        self.who = Some(crate::who_cover::WhoCover::new(
            Self::profile_env(self.env),
            self.cx.clone(),
            people,
            &host,
            self.hub.clone(),
            Some(Box::new(crate::server_check::LiveCheck::new(
                std::sync::Arc::clone(&core),
            ))),
        ));
    }

    /// Whether "Wer schaut?" is over the window and asks (on its way out it takes nothing any more).
    pub fn who_open(&self) -> bool {
        self.who.as_ref().is_some_and(|w| w.open())
    }

    /// Handles what the cover was asked: a person (the picture flies to the header, the account changes behind it at once),
    /// "Nicht mehr fragen" (the setting goes off).
    fn drain_who(&mut self, now: f64) {
        let Some(choice) = self.who.as_mut().and_then(|w| w.take_choice()) else {
            return;
        };
        let (Some(core), Some(w)) = (self.core.clone(), self.who.as_mut()) else {
            return;
        };
        match choice {
            crate::who_cover::Choice::Quiet => {
                w.close();
                let _ = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                    std::sync::Arc::<swiftly_settings::JsonFileStore>::clone(&core.settings),
                ))
                .set(&swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH, false);
            }
            crate::who_cover::Choice::Pick(key) => {
                // The header's picture, in the cover's unscaled points.
                let face = self.top_row.rects().1.map(|v| v * crate::desk::BASE_FACTOR);
                w.pick(&key, Some(face));
                self.busy_until = self.busy_until.max(now + 2500.0);
                let other = !core.active_entry().is_some_and(|a| a.key == key);
                if other {
                    if core.switch_account(&key) {
                        self.reload_live();
                        self.home.hold_rows();
                    } else {
                        self.say_accounts_unchanged(&core);
                    }
                }
            }
        }
    }

    /// "Wer schaut?" over the window at `now`: while it asks, and on its way out until the header's picture and Start's rows
    /// have taken over. Returns whether another frame is wanted.
    fn frame_who(&mut self, list: &mut DrawList, now: f64) -> bool {
        let Some(w) = &mut self.who else {
            return false;
        };
        let (mut cover, wants) = w.frame(now);
        let (gone, rows) = (w.gone(), w.frees_rows());
        if rows {
            self.home.release_rows();
        }
        if gone {
            self.who = None;
            return true;
        }
        cover.rebase_scale(self.env.scale);
        list.append_shifted(&cover, 0.0);
        self.drain_who(now);
        wants
    }

    /// Builds the tabs for the stored account, or opens the sign-in when none is stored.
    fn reload_live(&mut self) {
        let Some(core) = self.core.clone() else {
            return;
        };
        // The sign-in and the app cross-fade (`RootView.phaseStage`); one account after another has its own motion.
        if self.live.is_some() != core.account().is_some() {
            self.phase = self.recede.last_page().map(|list| (list.clone(), None));
        }
        self.top = None;
        self.slide = None;
        self.form = None;
        // The desk behind "Problem melden" and "Löschen" speaks with the rights of the account it was made for.
        self.report_desk = None;
        self.delete.leave();
        self.report_checked = f64::MIN;
        // The start below asks by itself.
        self.requests_checked = self.clock;
        crate::seerr_link::set_session_refused(false);
        // So do the reads behind the load sheets and the Downloads page: an answer still on its way belongs to that account.
        self.under_sheet = None;
        self.season_read = None;
        self.season_ended = None;
        self.reclaim_read = None;
        self.film_read = None;
        let _ = crate::desk::take_download_requests();
        // And so does a title still being prepared for the player.
        self.starting = None;
        self.group_start = false;
        // A new account starts a new history (`Navigator.emptyAll`).
        self.under.clear();
        self.parked = Default::default();
        self.parked_under = Default::default();
        self.trail = Default::default();
        self.history.clear();
        self.future.clear();
        // The sidebar's account card: the signed-in account, nothing while signing in.
        crate::desk::set_card(match core.accounts_list().into_iter().find(|e| e.active) {
            Some(e) => crate::desk::Card::account(&e.name, &e.server)
                .with_picture(core.avatar_address(&e.key)),
            None => crate::desk::Card::Hidden,
        });
        let Some(account) = core.account() else {
            crate::seerr_start::clear_left_over(&core);
            crate::live::install(None);
            self.live = None;
            self.empty_pages();
            let backend = core.sign_in_backend();
            // The faces of "Wer schaut?" and the Plex profiles come from the servers named on the page itself.
            let device = swiftly_images::Device::Mac;
            let loader = swiftly_images::ImageLoader::new(
                Arc::clone(&core.net),
                Some(crate::live::image_disk_cache(device)),
                device,
            );
            let hub = crate::hub::ImageHub::next(
                self.hub.take(),
                Box::new(loader),
                &self.cx,
                self.env.scale,
                device,
            );
            self.hub = Some(Rc::clone(&hub));
            // Saved accounts that could not be read or were refused stand on the welcome page itself, with the sentence
            // that says so and one row per server (`FirstStartView`).
            let notice = core.unreadable_notice();
            self.top = Some(Top::Login(Box::new(
                LoginScreen::live(self.env, self.cx.clone(), backend)
                    .with_images(hub)
                    .with_unreadable(broken_rows(&core), notice),
            )));
            return;
        };
        let device = swiftly_images::Device::Mac;
        let loader = swiftly_images::ImageLoader::new(
            Arc::new(crate::net::SavedPictures {
                net: Arc::clone(&core.net),
                dir: crate::live_downloads::downloads_dir(),
            }),
            Some(crate::live::image_disk_cache(device)),
            device,
        );
        let hub = crate::hub::ImageHub::next(
            self.hub.take(),
            Box::new(loader),
            &self.cx,
            self.env.scale,
            device,
        );
        self.hub = Some(Rc::clone(&hub));
        self.top_row.attach(Rc::clone(&hub));
        self.me.attach(Rc::clone(&hub));
        self.server_look = Some(crate::server_check::LiveCheck::new(Arc::clone(&core)));
        // The profile's own settings before anything below reads one; the first start after an update keeps them for every
        // profile first (`Core::inherit_profile_slots`).
        core.seerr_suffix_renew();
        crate::settings_run::start_sync(Arc::clone(&core));
        crate::desk::set_downloads_on(crate::settings_run::downloads_on(&*core.settings));
        crate::look_glow::apply_saved(crate::support_card::Shared(Arc::clone(&core.settings)));
        let w = Rc::new(crate::live::Wiring::new(core, account, Rc::clone(&hub)));
        crate::live::install(Some(Rc::clone(&w)));
        let (env, cx) = (self.env, self.cx.clone());
        let l = Scenario::Loading;
        let ls = browse::Scenario::Loading;
        self.home = HomeScreen::new(env, cx.clone(), l).with_images(Rc::clone(&hub));
        self.movies =
            LibraryScreen::new(env, cx.clone(), &Kind::Movies, ls).with_images(Rc::clone(&hub));
        self.series =
            LibraryScreen::new(env, cx.clone(), &Kind::Series, ls).with_images(Rc::clone(&hub));
        self.watch =
            LibraryScreen::new(env, cx.clone(), &Kind::Watchlist, ls).with_images(Rc::clone(&hub));
        self.search = SearchScreen::new(env, cx, ls, &[]).with_images(hub);
        // The Seerr desk below is made for this account, not for the one before.
        self.live = Some(Rc::clone(&w));
        // Before anything asks Seerr: a session left on http may move to https first.
        if let Some(core) = &self.core {
            crate::seerr_start::start(core);
            // An Engine is asked by that already; a Jellyfin account may turn out to be one's.
            if !core.account_at_engine() {
                crate::seerr_engine::refresh(core);
            }
        }
        self.attach_seerr();
        self.home.vm().send(swiftly_vm::HomeIntent::Load);
        self.movies.vm().send(swiftly_vm::LibraryIntent::Load);
        self.series.vm().send(swiftly_vm::LibraryIntent::Load);
        self.watch.start_watchlist();
        self.home.set_chips(crate::home_data::live_chips(&w));
        // The session check of the start: a refused token ends in the revoked state (u7-5b).
        if let Some(core) = &self.core {
            core.check_session();
            core.leave_public_http();
        }
        self.seen = [0; 5];
        self.tab = 0;
        // The kind in use could not be read and another one took over: open the accounts once with the notice, so
        // the switch is never silent (u7-1b).
        static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some(core) = self.core.clone()
            && core.unreadable_notice().is_some()
            && !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if self.env.idiom == swiftly_ui::Idiom::Desktop {
                self.show_accounts(self.clock);
            } else {
                self.top = Some(Top::Login(Box::new(accounts_screen(
                    self.env,
                    self.cx.clone(),
                    &core,
                ))));
            }
        }
        self.home_settings = (String::new(), 0.0);
    }

    /// Nobody is signed in: the pages behind the sign-in hold no title, no word searched for and no picture. Only what is
    /// in memory goes; the downloads, settings and lists on the disk are there again after the next sign-in.
    fn empty_pages(&mut self) {
        let (env, cx) = (self.env, self.cx.clone());
        let none = browse::Scenario::Loading;
        self.home = HomeScreen::new(env, cx.clone(), Scenario::Loading);
        self.movies = LibraryScreen::new(env, cx.clone(), &Kind::Movies, none);
        self.series = LibraryScreen::new(env, cx.clone(), &Kind::Series, none);
        self.watch = LibraryScreen::new(env, cx.clone(), &Kind::Watchlist, none);
        self.search = SearchScreen::new(env, cx.clone(), none, &[]);
        let _ = self.top_row.take_field();
        self.elsewhere = crate::elsewhere::ElsewhereLayer::new(env, cx.clone());
        self.together_ui = crate::together_ui::TogetherUi::new(env, cx);
        self.last_play = None;
        self.fresh_season = None;
        self.link_fetch = None;
        self.live_avail = None;
        // The channels are read again for the next account (`Self::ensure_live_tv`); a player in front keeps its session.
        self.shelf_key.clear();
        self.search_channels_seen = None;
        if self.player.is_none() {
            self.live_tv = None;
        }
        self.side_mark.clear();
        crate::desk::set_mark(None);
        crate::desk::set_bookmarks(Vec::new(), false);
        crate::live_shuffle::forget();
        self.home_settings = (String::new(), 0.0);
        self.seen = [0; 5];
        self.tab = 0;
    }

    /// Width of the sidebar on the desktop layout (the pushed pages start right of it), 0 elsewhere.
    fn side(&self) -> f32 {
        self.side_with(self.top.as_ref())
    }

    /// [`Self::side`] with `top` in front.
    fn side_with(&self, top: Option<&Top>) -> f32 {
        let whole =
            |t| self.covers_window(t) || self.nobody_signed_in() && matches!(t, Top::Login(_));
        if self.env.idiom == swiftly_ui::Idiom::Desktop && !top.is_some_and(whole) {
            crate::sidebar_width::width()
        } else {
            0.0
        }
    }

    // What the Mac hosts outside MacScale (the Discord card, "Was ist neu", "Wer schaut?", the key page from Start) is laid out
    // in unscaled points.
    fn profile_env(mut e: Env) -> Env {
        e.size.w *= crate::desk::BASE_FACTOR;
        e.size.h *= crate::desk::BASE_FACTOR;
        e.scale /= crate::desk::BASE_FACTOR;
        e.window_nav = false;
        // The mini player never stands over the profile.
        e.foot = 0.0;
        e
    }

    /// The window strip's ground: the sidebar's colour, dimmed with the app behind the settings window, blending to the ground of a
    /// page that covers the window in step with its slide (and back). Without a sidebar (folded, sign-in) it is the app's ground. Over a film it is black like the window's ground
    /// there, and comes and goes with the player's fade.
    pub fn strip_tint(&self) -> swiftly_render::Color {
        use swiftly_design::tokens_generated::color as tok;
        let ground = swiftly_ui::components::color(tok::SURFACE_BASE);
        let side_up = self.env.idiom == swiftly_ui::Idiom::Desktop
            && !self.first_run()
            && crate::sidebar_width::width() > 0.0;
        let side = if side_up {
            swiftly_ui::components::color(tok::SURFACE_CONTROL)
        } else {
            ground
        };
        // Behind the settings window the sidebar is as dim as the app.
        if self.window_page() {
            let k = (1.0 - metric::SCRIM * self.profile_p)
                * (1.0 - self.player_shown().clamp(0.0, 1.0));
            return swiftly_render::Color::new(side.r * k, side.g * k, side.b * k, 1.0);
        }
        // "Wer schaut?" covers the sidebar too, and gives it back as its ground dissolves.
        let who = self.who.as_ref().map_or(0.0, |w| w.ground_left());
        let t = self.profile_p.max(who).clamp(0.0, 1.0);
        let page = 1.0 - self.player_shown().clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| (a + (b - a) * t) * page;
        swiftly_render::Color::new(
            mix(side.r, ground.r),
            mix(side.g, ground.g),
            mix(side.b, ground.b),
            1.0,
        )
    }

    /// Whether "Anfragen" is the section in front: its page, or a title opened from it. A page over another section or
    /// over the profile belongs to that one.
    fn requests_in_front(&self) -> bool {
        self.player.is_none()
            && self
                .top
                .iter()
                .chain(self.under.iter().rev())
                .find_map(|t| match t {
                    Top::Page(p) if p.is_root() => Some(true),
                    Top::Downloads(d) if d.is_sheet_only() => None,
                    // The profile cover slides over the page that stays selected behind it.
                    Top::Settings(_) if self.desktop_profile_cover() => None,
                    Top::Downloads(_) | Top::Live(_) | Top::Settings(_) | Top::Login(_) => {
                        Some(false)
                    }
                    Top::Detail(_) | Top::Series(_) | Top::Page(_) => None,
                })
                .unwrap_or(false)
    }

    fn desktop_profile_cover(&self) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop && matches!(self.top, Some(Top::Settings(_)))
    }

    /// Whether the page in front covers the whole window ([`Self::covers_window`]).
    fn window_cover(&self) -> bool {
        self.top.as_ref().is_some_and(|t| self.covers_window(t))
    }

    /// The settings and the sign-in and account pages opened from inside the app lie over the sidebar too. The first start is
    /// the app's own root.
    fn covers_window(&self, top: &Top) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop
            && match top {
                Top::Settings(_) => true,
                Top::Login(_) => !self.nobody_signed_in(),
                _ => false,
            }
    }

    /// The real app without an account: the sign-in is the whole window and there is no sidebar.
    fn nobody_signed_in(&self) -> bool {
        self.core.is_some() && self.live.is_none()
    }

    /// The profile in the stack a sign-in page `top` was opened from: the page stands in its right column, the list beside it.
    fn place_of(&self, top: &Top) -> Option<usize> {
        if !matches!(top, Top::Login(_)) || !self.covers_window(top) {
            return None;
        }
        let i = self
            .under
            .iter()
            .rposition(|t| !matches!(t, Top::Login(_)))?;
        matches!(self.under[i], Top::Settings(_)).then_some(i)
    }

    /// [`Self::place_of`] the page in front.
    fn place_below(&self) -> Option<usize> {
        self.top.as_ref().and_then(|t| self.place_of(t))
    }

    /// Whether `top` is the settings window over the app.
    fn is_window(top: &Top) -> bool {
        matches!(top, Top::Settings(_))
    }

    /// Whether the settings window is in front, itself or with a sign-in page in it.
    fn window_page(&self) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop
            && (self.top.as_ref().is_some_and(Self::is_window) || self.place_below().is_some())
    }

    /// The settings beside the sign-in page in front.
    fn place_beside(&mut self) -> Option<&mut SettingsScreen> {
        let i = self.place_below()?;
        match self.under.get_mut(i) {
            Some(Top::Settings(s)) => Some(s),
            _ => None,
        }
    }

    /// Where a sign-in page stands in the settings window.
    fn page_at(&self) -> swiftly_layout::Rect {
        window_rows::page_rect(self.env.size)
    }

    /// Whether the point is on the settings beside the sign-in page in front: the areas, or beside the window.
    fn on_place_list(&self, x: f32, y: f32) -> bool {
        let at = self.page_at();
        self.place_below().is_some()
            && !(x >= at.x && x < at.max_x() && y >= at.y && y < at.max_y())
    }

    /// The bounds `b` of the covering page in front, in points of the window.
    fn cover_bounds(&self, mut b: [f32; 4]) -> [f32; 4] {
        if self.place_below().is_some() {
            let at = self.page_at();
            b[0] += at.x;
            b[1] += at.y;
        } else if !self.window_page() {
            b = profile_bounds(b, self.profile_dy);
        }
        b
    }

    /// A row of the list beside a sign-in page led on: that page goes and the profile is in front with what the row opened.
    fn leave_column(&mut self) {
        let Some(s) = self.place_beside() else {
            return;
        };
        let (led_on, open) = (s.take_led_on(), s.is_open());
        if self.place_closing {
            return;
        }
        if !open {
            self.close_whole_place();
        } else if led_on {
            while self.place_below().is_some() {
                self.finish_pop(false);
            }
        }
    }

    /// The environment of the settings window and of a page in it (`page`).
    fn window_env(env: Env, page: bool) -> Env {
        let mut e = env;
        if page {
            let at = window_rows::page_rect(env.size);
            e.size = swiftly_layout::Size::new(at.w, at.h);
        }
        e.window_nav = false;
        // The mini player lies behind the window.
        e.foot = 0.0;
        e
    }

    /// The environment `top` is laid out in, whether it is in front yet or not.
    fn env_of(&self, top: &Top) -> Env {
        if self.place_of(top).is_some() {
            return Self::window_env(self.env, true);
        }
        if self.env.idiom == swiftly_ui::Idiom::Desktop && Self::is_window(top) {
            return Self::window_env(self.env, false);
        }
        if self.covers_window(top) {
            return Self::profile_env(self.env);
        }
        if matches!(top, Top::Login(_)) && self.nobody_signed_in() {
            let mut e = self.env;
            e.window_nav = false;
            return e;
        }
        // Not beside the page it takes the place of: the profile leaves no room for a sidebar.
        self.page_env_with(Some(top))
    }

    /// A point of the window in the page in front.
    fn cover_point(&self, x: f32, y: f32) -> (f32, f32) {
        if self.place_below().is_some() {
            let at = self.page_at();
            (x - at.x, y - at.y)
        } else if self.window_page() {
            (x, y)
        } else if self.window_cover() {
            profile_point(x, y, self.profile_press_dy.unwrap_or(self.profile_dy))
        } else {
            (x - self.side(), y)
        }
    }

    /// The sidebar folds away and comes back (Ctrl+Shift+S, the Mac's Ctrl-Cmd-S): one shared width, moved once per
    /// frame, and the pushed pages are laid out again for the column it leaves. The stored state (`macSidebarHidden`) is
    /// read once when the account is in.
    fn sync_sidebar(&mut self, now: f64) {
        use swiftly_settings::KeyValueStore;
        if !self.side_loaded
            && let Some(w) = &self.live
        {
            self.side_loaded = true;
            crate::sidebar_width::restore(
                w.core
                    .settings
                    .get_bool(crate::sidebar_width::KEY)
                    .unwrap_or(false),
            );
        }
        crate::sidebar_width::tick(now);
        let width = crate::sidebar_width::width();
        if (width - self.side_seen).abs() > f32::EPSILON {
            self.side_seen = width;
            self.set_env(self.env);
        }
    }

    /// Start's "Läuft gerade" shelf (`MacLiveNowShelf`): while the server offers Live TV the core's channels are opened
    /// once for the account (before the Live TV page is ever opened, as the Mac's `LiveTvModel.startObserving` does) and
    /// the cards read once a second (the time left moves). No Live TV, no cards, no shelf.
    fn sync_live_shelf(&mut self, now: f64) {
        let Some(w) = self.live.clone() else {
            return;
        };
        if self.env.idiom != swiftly_ui::Idiom::Desktop
            || self.player.is_some()
            || self.live_playing
            || now - self.shelf_read < 1000.0
        {
            return;
        }
        self.shelf_read = now;
        // Catalyst `HomeView.orderedRows`: the row is on Start only while Live TV is on as a feature (`live_row`) and its own
        // Start switch (`startLive`, default on) is on.
        let start_switch =
            {
                swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                    std::sync::Arc::<swiftly_settings::JsonFileStore>::clone(&w.core.settings),
                ))
                .get(&swiftly_settings::keys::START_LIVE)
            };
        if self.live_row() == 0 || !start_switch {
            self.home.set_live_shelf(Vec::new());
            return;
        }
        if let Some(tv) = self.opened_live_tv(now) {
            self.home.set_live_shelf(tv.shelf());
        }
    }

    /// Live TV of the signed-in account with its channels opened once, before the Live TV page is.
    fn opened_live_tv(&mut self, now: f64) -> Option<Arc<crate::live_tv::LiveTv>> {
        let tv = self.ensure_live_tv()?;
        if !self.shelf_opened {
            tv.open_shelf();
            self.shelf_opened = true;
            self.shelf_until = now + 8000.0;
        }
        Some(tv)
    }

    /// The channels of the search page (`SearchView.channels`): read again when the word, the list or the minute changes.
    fn sync_search_channels(&mut self, now: f64) {
        if self.live.is_none() {
            return;
        }
        if self.env.idiom != swiftly_ui::Idiom::Desktop
            || self.tab != 3
            || self.player.is_some()
            || self.live_playing
        {
            return;
        }
        let word = self.search.channel_word();
        if word.is_empty() || self.live_row() == 0 {
            self.search_channels_seen = None;
            self.search.set_channels(Vec::new(), false);
            return;
        }
        let Some(tv) = self.opened_live_tv(now) else {
            return;
        };
        let seen = (word, tv.vm().channels().version(), tv.now_ms() / 60_000);
        if self.search_channels_seen.as_ref() != Some(&seen) {
            let (rows, waiting) = crate::live_search::found(&tv, &seen.0);
            self.search.set_channels(rows, waiting);
            self.search_channels_seen = Some(seen);
        }
    }

    /// The View menu item "Seitenleiste ausblenden / einblenden".
    fn toggle_sidebar(&mut self, now: f64) -> bool {
        use swiftly_settings::{KeyValueStore, Value};
        if self.env.idiom != swiftly_ui::Idiom::Desktop || self.first_run() || self.player.is_some()
        {
            return false;
        }
        let hidden = crate::sidebar_width::toggle(now, self.env.reduce_motion);
        if let Some(w) = &self.live {
            let _ = w
                .core
                .settings
                .set(crate::sidebar_width::KEY, Value::Bool(hidden));
        }
        true
    }

    /// The window-point frame of the control `key` on the pushed settings or sign-in page (tests).
    #[doc(hidden)]
    pub fn top_frame_of(&self, key: &str) -> Option<[f32; 4]> {
        let off = self.side();
        let f = match self.top.as_ref()? {
            Top::Settings(s) => s.frame_of(key),
            Top::Login(l) => l.frame_of(key),
            _ => None,
        };
        if f.is_none()
            && let Some(Top::Settings(s)) = self.place_below().and_then(|i| self.under.get(i))
        {
            // An area beside the page (what the page covers is not there).
            let left = self.page_at().x;
            return s.frame_of(key).filter(|f| f[0] + f[2] <= left);
        }
        let f = f?;
        if self.window_cover() {
            return Some(self.cover_bounds(f));
        }
        Some([f[0] + off, f[1], f[2], f[3]])
    }

    /// The address typed on the sign-in page and whether its field shows the keyboard (tests).
    #[doc(hidden)]
    pub fn login_address(&self) -> Option<(String, bool)> {
        match self.top.as_ref()? {
            Top::Login(l) => Some(l.address_state()),
            _ => None,
        }
    }

    /// The text the focused sign-in field draws, `None` while none has the keyboard (tests).
    #[doc(hidden)]
    pub fn login_shown_text(&self) -> Option<String> {
        match self.top.as_ref()? {
            Top::Login(l) => l.shown_text(),
            _ => None,
        }
    }

    /// The Merkliste and Downloads rows follow their settings (`merklisteAn`, on unless switched off; `downloadsAn`, off
    /// unless switched on, and the account's right to load): a section that is switched off has no sidebar row and no
    /// shortcut, and switching the Merkliste off while it is open goes back to Start (`onChange(of: model.watchlistShown)`).
    fn sync_mine(&mut self, now: f64) {
        use swiftly_settings::{KeyValueStore, Value};
        let Some(w) = crate::live::current() else {
            return;
        };
        let on = |key: &str, default: bool| match w.core.settings.get(key) {
            Some(Value::Bool(b)) => b,
            _ => default,
        };
        // An account that may not load has no Downloads row. What it loaded before stays in the profile.
        if crate::settings_run::downloads_on(&*w.core.settings) {
            w.ask_download_right();
        }
        let (watchlist, downloads) = (on("merklisteAn", true), w.download_button());
        crate::desk::set_mine(watchlist, downloads);
        let downloads_open =
            matches!(&self.top, Some(Top::Downloads(page)) if !page.is_sheet_only());
        if (!watchlist && self.tab == 4 || !downloads && downloads_open) && self.player.is_none() {
            self.goto_tab(0, now);
        }
    }

    /// The sidebar's extras follow the app: the "Anfragen" row while Seerr is connected (`model.seerr.connected`) and the
    /// newest bookmarks under the rows (`SidebarBookmarks`, the first 12 of the Merkliste), read from the Merkliste section
    /// that is loaded behind the pages.
    fn sync_side(&mut self) {
        let now = self.clock;
        let connected = self.core.as_ref().is_some_and(|c| c.requests_connected());
        crate::desk::set_requests_row(connected);
        // While the app is in use it hears of the switch within a minute, during a film after it.
        if self.player.is_none()
            && now - self.requests_checked >= crate::seerr_engine::ASK_AGAIN_MS
            && let Some(core) = &self.core
        {
            self.requests_checked = now;
            crate::seerr_engine::refresh(core);
            // An Engine may learn to delete files, or stop it, while the app is open.
            if let Some(desk) = &self.report_desk {
                let hub = Arc::clone(desk.hub());
                desk.run(async move { hub.ask_deletes().await });
            }
        }
        // The Engine's administrator switched requests off while their section is open: Start takes its place.
        if self.core.as_ref().is_some_and(|c| !c.requests_offered()) && self.requests_in_front() {
            self.leave_requests();
        }
        let line = |t: &swiftly_vm::Tile| {
            let kind = match t.facts.kind.as_deref() {
                Some("Series") => swiftly_l10n::tr("Serie"),
                Some("Season") => swiftly_l10n::tr("Staffel"),
                Some("Episode") => swiftly_l10n::tr("Folge"),
                Some("BoxSet") => swiftly_l10n::tr("Sammlung"),
                Some(k) if k.eq_ignore_ascii_case("playlist") => swiftly_l10n::tr("Playlist"),
                _ => swiftly_l10n::tr("Film"),
            };
            match t.facts.year {
                Some(y) => format!("{kind} \u{b7} {y}"),
                None => kind.to_owned(),
            }
        };
        let items = self
            .watch
            .vm()
            .grid()
            .tiles
            .iter()
            .take(crate::desk::BOOKMARKS_SHOWN)
            .map(|t| crate::desk::Bookmark {
                id: t.id.clone(),
                title: t.title.clone(),
                line: line(t),
                kind: t.facts.kind.clone(),
                image: t.image.clone(),
            })
            .collect();
        // Catalyst build 61 (`catalyst-filme-offline.png`, `-merkliste-offline.png`, `-livetv-offline.png`): with the server away
        // the sidebar's Merkliste shows no "Noch nichts gemerkt" line (its list never settles), only the heading.
        let loaded = !matches!(
            self.watch.vm().status().status,
            swiftly_vm::LibraryStatus::Loading | swiftly_vm::LibraryStatus::Offline
        );
        crate::desk::set_bookmarks(items, loaded);
        let marked = crate::desk::marked_title().is_some();
        if self.top.is_none() || self.side_mark.iter().any(|(_, tab, ..)| *tab != self.tab) {
            self.side_mark.clear();
        }
        // Back closed the newest: the one opened before it is the marked one again.
        let under = self.under.len();
        self.side_mark.retain(|(_, _, depth, _)| *depth <= under);
        if marked && self.side_mark.is_empty() {
            crate::desk::set_mark(None);
        }
        if let Some((id, _, depth, _)) = self.side_mark.last() {
            // While a section lies over the title that section's row is the one in front, not the bookmark.
            let covered = (self.under.iter().chain(&self.top))
                .skip(*depth)
                .any(Self::is_section);
            crate::desk::set_mark((!covered).then(|| id.clone()));
        }
    }

    /// Whether `top` is a section of the sidebar that lies over the tab: Live TV, Downloads or "Anfragen".
    fn is_section(top: &Top) -> bool {
        match top {
            Top::Live(_) => true,
            Top::Downloads(d) => !d.is_sheet_only(),
            Top::Page(p) => p.is_root(),
            _ => false,
        }
    }

    /// A title opened from a sidebar bookmark belongs to no area: another row or shortcut drops it (and what was opened from
    /// it) instead of keeping it, or a later click on that area's row would still show it (`onChange(of: section)` clears the
    /// mark). Only Back leads to it again.
    fn leave_bookmark(&mut self) {
        while let Some((_, tab, depth, trail)) = self.side_mark.pop() {
            if tab == self.tab {
                self.under.truncate(depth);
                self.top = self.under.pop();
                self.trail[tab].truncate(trail);
                self.slide = None;
                self.form = None;
            }
            crate::desk::set_mark(None);
            // The bookmark may have been opened over such a section, and that one over another bookmark.
            self.leave_sections();
        }
    }

    /// The row or shortcut of the tab under a section: the section goes, and a bookmark's title that waited under it.
    fn leave_to_tab(&mut self) -> bool {
        let over = !self.side_mark.is_empty() && self.under.iter().any(Self::is_section);
        let mut left = over;
        // A title opened from Downloads goes with it, also when another section lies over the title.
        while self.back_to_downloads() || self.leave_sections() {
            left = true;
        }
        if left {
            self.leave_bookmark();
        }
        left
    }

    /// The bookmark the sidebar asked for opens its title page over the section.
    fn open_bookmark(&mut self, now: f64) -> bool {
        let Some(id) = crate::desk::take_bookmark() else {
            return false;
        };
        let tile = self
            .watch
            .vm()
            .grid()
            .tiles
            .iter()
            .find(|t| t.id == id)
            .cloned();
        let prev = self.top.take();
        // Set before the page is built: its top row reads the mark (no back button on a page opened from a bookmark).
        crate::desk::set_mark(Some(id.clone()));
        self.push(tile, now);
        if let Some(prev) = prev {
            self.under.push(prev);
        }
        self.side_mark.push((
            id,
            self.tab,
            self.under.len(),
            self.trail[self.tab].len().saturating_sub(1),
        ));
        true
    }

    /// Start follows its settings while the app runs: a changed row order, hidden row, chosen library, genre chip or
    /// "Neuzugänge getrennt" builds Start again and loads it (the Mac's `.task(id:)` over the same settings). Read a few
    /// times a second.
    fn sync_home_settings(&mut self, now: f64) {
        let Some(w) = self.live.clone() else {
            return;
        };
        if now - self.home_settings.1 < 250.0 {
            return;
        }
        self.home_settings.1 = now;
        // While the looks panel is up it owns the glow and the accent (a look only tried on is not in the settings).
        if !self.looks_open() {
            crate::look_glow::apply_saved(crate::support_card::Shared(Arc::clone(
                &w.core.settings,
            )));
        }
        let print = crate::home_data::live_fingerprint(&w);
        if self.home_settings.0.is_empty() {
            self.home_settings.0 = print;
            return;
        }
        if print == self.home_settings.0 {
            return;
        }
        self.home_settings.0 = print;
        self.rebuild_home();
    }

    /// A fresh Start page over the stored settings, loading.
    fn rebuild_home(&mut self) {
        let mut home = HomeScreen::new(self.env, self.cx.clone(), Scenario::Loading);
        if let Some(hub) = self.hub.clone() {
            home = home.with_images(hub);
        }
        self.home = home;
        self.home.vm().send(swiftly_vm::HomeIntent::Load);
        if let Some(w) = self.live.clone() {
            self.home.set_chips(crate::home_data::live_chips(&w));
        }
        self.seen[0] = 0;
    }

    /// Start shows the server's answer from before a list change (Merkliste, watched, a finished playback) until it is
    /// fetched again: once Start is in front with the real app behind it, it loads again (old rows stay until the new
    /// ones arrive).
    fn refresh_home_if_stale(&mut self) {
        let seen = crate::desk::list_changes();
        if seen == self.home_seen || self.live.is_none() {
            self.home_seen = seen;
            return;
        }
        if self.tab == 0 && self.top.is_none() && self.player.is_none() {
            self.home_seen = seen;
            self.home.vm().send(swiftly_vm::HomeIntent::Load);
            self.home.reload_seerr();
        }
    }

    /// Start came to the front (sidebar, history) or the window was activated: rows older than the grace period of
    /// the Mac (`Refresh`, 30 s) are fetched again, so a change made on another device shows up (`HomeView.returned`,
    /// `didBecomeActiveNotification`). The view model starts nothing while a run is in flight or the rows are fresh.
    fn start_in_front(&mut self) {
        if self.tab == 0 && self.live.is_some() && self.top.is_none() && self.player.is_none() {
            self.home.vm().send(swiftly_vm::HomeIntent::Refresh);
            self.home.reload_seerr();
        }
    }

    /// Someone looks at Start: the window is in front, no page, no player and no look on trial lies over it.
    fn start_seen(&self) -> bool {
        self.window_front
            && self.tab == 0
            && self.top.is_none()
            && self.player.is_none()
            && !self.looks_open()
    }

    /// Tells every open title page whether someone looks at it: only the page on top does, and only without the player,
    /// a look on trial or another window over it (F-433).
    fn title_pages_seen(&mut self) {
        let seen = self.window_front && self.player.is_none() && !self.looks_open();
        let covered = self.under.iter_mut().chain(self.under_sheet.as_mut());
        for (page, front) in covered
            .map(|p| (p, false))
            .chain(self.top.as_mut().map(|p| (p, seen)))
        {
            match page {
                Top::Detail(d) => d.set_front(front),
                Top::Series(s) => s.set_front(front),
                _ => {}
            }
        }
    }

    pub(crate) fn window_inactive(&mut self) {
        self.snow.focus(false);
        self.window_front = false;
        self.home.set_front(false);
    }

    /// The window became the active one again (the Mac refreshes Start on `didBecomeActiveNotification`).
    pub fn window_activated(&mut self) {
        // Not during a film: the question waits until it is over (`sync_side`).
        if self.player.is_none()
            && let Some(core) = &self.core
        {
            crate::seerr_engine::refresh(core);
        }
        self.snow.focus(true);
        self.window_front = true;
        self.start_in_front();
    }

    /// The first start of the real app: no account yet, the sign-in page is the whole window (the Mac shows no sidebar,
    /// no account card and no history arrows until someone is signed in).
    fn first_run(&self) -> bool {
        self.nobody_signed_in() && matches!(self.top, Some(Top::Login(_)))
    }

    /// Whether the top row (way back, search field, share, profile picture) is on screen: over every page beside the sidebar, not
    /// over the profile and the sign-in pages that cover the window. On the Search page the field in it is the live one (the page
    /// draws it in the row's place, the row draws the rest).
    fn top_row_shown(&self) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop
            && !self.first_run()
            && self.player.is_none()
            && !self.who_open()
            && !self.window_cover()
            && !matches!(self.top, Some(Top::Login(_)))
    }

    /// Whether nothing is pushed over the section in front: the root page of a tab, or the pages the Mac makes sections of
    /// their own (Downloads, Live TV, Anfragen); they all carry the top row (`navigator.pages(section).isEmpty`).
    fn top_is_root(&self) -> bool {
        // An add sheet is no page: the one under it counts.
        let page = if self.sheet_floats() {
            &self.under_sheet
        } else {
            &self.top
        };
        match page {
            None => true,
            Some(Top::Downloads(d)) => d.is_root(),
            Some(Top::Live(p)) => p.is_root(),
            Some(Top::Page(p)) => p.is_root(),
            _ => false,
        }
    }

    /// What the page in front adds to the top row: the way back works unless it is the root of its section (a title opened from the
    /// sidebar's Merkliste is one, `SidebarTitle`), and a title page can be shared.
    fn row_page(&self) -> crate::desk::RowPage {
        let page = if self.sheet_floats() {
            self.under_sheet.as_ref()
        } else {
            self.top.as_ref()
        };
        let title = matches!(page, Some(Top::Detail(_) | Top::Series(_)));
        let marked = title
            && (self.side_mark.last()).is_some_and(|(_, _, depth, _)| *depth == self.under.len());
        // A page on its way out has already given the way back away.
        let leaving = self.under.is_empty()
            && (self.top.as_ref()).is_some_and(|t| !on_top!(t, s => s.is_open()));
        crate::desk::RowPage {
            back: !self.top_is_root() && !marked && !leaving,
            share: !leaving
                && match page {
                    Some(Top::Detail(s)) => s.can_share(),
                    Some(Top::Series(s)) => s.can_share(),
                    Some(Top::Page(s)) => s.can_share(),
                    _ => false,
                },
        }
    }

    /// The top row's share button: the page in front does what its own button would.
    fn share_front(&mut self) {
        match self.under_sheet.as_mut().or(self.top.as_mut()) {
            Some(Top::Detail(s)) => s.press_share(),
            Some(Top::Series(s)) => s.press_share(),
            Some(Top::Page(s)) => s.press_share(),
            _ => {}
        }
    }

    /// What the top row is under `(x, y)`, while it is shown and no menu or sheet of the page lies over it (tests).
    #[doc(hidden)]
    pub fn top_row_hit(&self, x: f32, y: f32) -> Option<crate::desk::TopTap> {
        (self.top_row_shown() && !self.held_window)
            .then(|| self.top_row.hit(x, y))
            .flatten()
    }

    /// The frame of the top row's control `key` while the row is shown (tests).
    #[doc(hidden)]
    pub fn top_row_frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.top_row_shown()
            .then(|| self.top_row.frame_of(key))
            .flatten()
    }

    /// The window-point frames of the top row's field and picture (tests).
    #[doc(hidden)]
    pub fn top_row_rects(&self) -> ([f32; 4], [f32; 4]) {
        self.top_row.rects()
    }

    /// Whether the sidebar is on screen (tests).
    #[doc(hidden)]
    pub fn sidebar_shown(&self) -> bool {
        self.side() > 0.0
    }

    /// The environment of a pushed page: the content column.
    fn page_env(&self) -> Env {
        self.page_env_with(self.top.as_ref())
    }

    /// [`Self::page_env`] with `top` in front.
    fn page_env_with(&self, top: Option<&Top>) -> Env {
        let side = self.side_with(top);
        let mut e = self.env;
        e.size.w = (e.size.w - side).max(1.0);
        // The window's own arrows are there whenever the sidebar is (`frame_inner` draws them over every page).
        e.window_nav = side > 0.0;
        e
    }

    /// The tab in front (0 Start, 1 Filme, 2 Serien, 3 Suche).
    pub fn tab(&self) -> usize {
        self.tab
    }

    /// Whether a title page is pushed (or sliding in or out).
    pub fn title_open(&self) -> bool {
        self.top.is_some()
    }

    /// Whether the pushed page is a series page.
    pub fn title_is_series(&self) -> bool {
        matches!(self.top, Some(Top::Series(_)))
    }

    /// How many title pages were pushed so far.
    pub fn pushes(&self) -> usize {
        self.pushes
    }

    /// The Library screen of "Filme" (tests).
    pub fn movies(&mut self) -> &mut LibraryScreen {
        &mut self.movies
    }

    /// The Library screen of the Merkliste (tests).
    pub fn watch(&mut self) -> &mut LibraryScreen {
        &mut self.watch
    }

    /// The search screen (tests).
    pub fn search(&mut self) -> &mut SearchScreen {
        &mut self.search
    }

    /// The services (atlas pages) the renderers read.
    pub fn cx(&self) -> &Cx {
        &self.cx
    }

    /// Renders a list with the software renderer.
    pub fn render_software(&self, list: &DrawList) -> RgbaImage {
        self.home.render_software(list)
    }

    /// A new window size or scale.
    pub fn set_env(&mut self, mut env: Env) {
        // The window does not know what floats over the pages.
        env.foot = self.env.foot;
        self.env = env;
        self.home.set_env(env);
        self.movies.set_env(env);
        self.series.set_env(env);
        self.watch.set_env(env);
        self.search.set_env(env);
        self.arrows.set_env(env);
        self.top_row.set_env(env);
        self.together_ui.set_env(env);
        self.whats_new.set_env(Self::profile_env(env));
        #[cfg(feature = "share")]
        if let Some(w) = &mut self.support_page {
            w.set_env(Self::profile_env(env));
        }
        self.elsewhere.page.set_env(env);
        self.report.set_env(env);
        self.delete.set_env(env);
        self.me.set_env(env);
        if let Some(w) = &mut self.who {
            w.set_env(Self::profile_env(env));
        }
        // The player covers the whole window (also the sidebar's strip): a window that grows or goes fullscreen relays it out.
        if let Some(p) = &mut self.player {
            p.set_env(env);
        }
        // The pages that wait stand beside the sidebar again once the profile over them is gone.
        let pe = self.page_env_with(None);
        let front = self.top.as_ref().map(|t| self.env_of(t));
        if let (Some(t), Some(target)) = (&mut self.top, front) {
            on_top!(t, s => s.set_env(target));
        }
        let signed_in = !self.nobody_signed_in();
        // The first sign-in stands alone in the window, with one of its pages under another as well.
        let mut whole = env;
        whole.window_nav = false;
        for t in self
            .parked
            .iter_mut()
            .flatten()
            .chain(self.under_sheet.as_mut())
            .chain(self.under.iter_mut())
            .chain(self.parked_under.iter_mut().flatten())
        {
            let target = match t {
                _ if env.idiom != swiftly_ui::Idiom::Desktop => pe,
                Top::Settings(_) => Self::window_env(env, false),
                Top::Login(_) if signed_in => Self::window_env(env, true),
                Top::Login(_) => whole,
                _ => pe,
            };
            on_top!(t, s => s.set_env(target));
        }
    }

    /// The tile with `id` on the tab in front.
    /// What the create panel says the group will watch: the page on top knows its own episodes and tiles best, then the
    /// tab's tiles.
    /// The together panel takes the clicks and keys: always, except over a player, where only the create panel
    /// (opened from the player's menu) does.
    fn together_front(&self) -> bool {
        self.together_ui.open()
            && (self.player.is_none()
                || matches!(
                    self.together_ui.mode(),
                    crate::together_ui::Mode::Create { .. }
                ))
    }

    fn together_line(&self, id: &str) -> String {
        let page = match &self.top {
            Some(Top::Series(s)) => s.together_line(id),
            Some(Top::Detail(d)) => d.together_line(id),
            _ => None,
        };
        page.or_else(|| self.tile_of(id).map(|t| crate::together_ui::tile_line(&t)))
            .unwrap_or_default()
    }

    fn tile_of(&self, id: &str) -> Option<swiftly_vm::Tile> {
        let is = |t: &&swiftly_vm::Tile| t.id == id;
        match self.tab {
            0 => self
                .home
                .vm()
                .rails()
                .rails
                .iter()
                .flat_map(|r| r.tiles.iter())
                .find(is)
                .cloned(),
            1 => self.movies.vm().grid().tiles.iter().find(is).cloned(),
            2 => self.series.vm().grid().tiles.iter().find(is).cloned(),
            4 => self.watch.vm().grid().tiles.iter().find(is).cloned(),
            _ => self
                .search
                .vm()
                .results()
                .groups
                .iter()
                .flat_map(|g| g.tiles.iter())
                .find(is)
                .cloned(),
        }
    }

    /// `SearchView.onAppear { inField = true }`: the field has the keyboard whenever the section opens, on every way in
    /// (a bar click, and a bar click over the profile panel, which goes through `close_panel_for`).
    fn focus_search_on_open(&mut self) {
        if self.tab == 3 && crate::home::Form::of(self.env.idiom) == crate::home::Form::Desktop {
            self.search.focus();
        }
    }

    /// After an input: a tapped bar entry switches the tab, a tapped tile pushes its page.
    fn after_base(&mut self, now: f64) {
        if self.behind {
            return;
        }
        if self.open_bookmark(now) {
            return;
        }
        if crate::forms::take_profile() {
            let screen = self.settings_screen();
            self.show(Top::Settings(Box::new(screen)), now);
            return;
        }
        match crate::desk::take_go() {
            Some(crate::desk::Go::Live) if self.top.is_none() => {
                self.run_command("cmd.live_tv", now);
                return;
            }
            Some(crate::desk::Go::Downloads) if self.top.is_none() => {
                self.run_command("cmd.downloads", now);
                return;
            }
            Some(crate::desk::Go::Watchlist) => {
                front!(self, s => s.set_tab(4));
            }
            Some(crate::desk::Go::Offer) => self.badge_tapped(),
            Some(crate::desk::Go::Requests) => self.open_requests(now),
            _ => {}
        }
        if self.top.is_none() {
            let rested = match self.tab {
                0 => self.home.take_rested(),
                3 => self.search.take_rested(),
                _ => Vec::new(),
            };
            for id in rested {
                self.prefetch(&id);
            }
        }
        if self.tab == 3 && self.top.is_none() {
            self.search.prefetch_seerr();
        }
        // "Abspielen" in the menu of a tile (libraries, search): it starts at once.
        if let Some((id, since)) = crate::desk::take_play_requests().pop() {
            self.play_since(&id, since, now);
            return;
        }
        if self.tab == 0 && self.top.is_none() {
            // The Continue rail resumes at once, like the Mac: no detail page first.
            if let Some(id) = self.home.take_resumed().pop() {
                self.resume(&id, now);
                return;
            }
        }
        if self.tab == 0 && self.top.is_none() {
            // A "Läuft gerade" card: the live player opens tuned to that channel (`model.tune(channel.id)`).
            if let Some(id) = self.home.take_tuned().pop() {
                let _ = self.open_live_tv(Some(&id), now);
                return;
            }
            let libs = self.home.take_libraries();
            let genres = self.home.take_genres();
            if let Some(w) = self.live.clone() {
                // The real app opens the real page: the chosen library or collection, or the tapped genre.
                if let Some(id) = libs.last() {
                    let rail = format!("library:{id}");
                    let name = self
                        .home
                        .vm()
                        .rails()
                        .rails
                        .iter()
                        .find(|r| r.id == rail)
                        .map(|r| r.title.clone())
                        .unwrap_or_default();
                    let page =
                        PageScreen::collection_live(self.env, self.cx.clone(), &w, id, &name, None);
                    self.push_live_page(
                        page,
                        &w,
                        Rec::Collection {
                            id: id.clone(),
                            name: name.clone(),
                            art: None,
                        },
                        now,
                    );
                    return;
                }
                if let Some(name) = genres.last() {
                    let page = PageScreen::genre_live(self.env, self.cx.clone(), &w, name);
                    self.push_live_page(page, &w, Rec::Genre(name.clone()), now);
                    return;
                }
            } else if !libs.is_empty() {
                self.open_page(PageKind::Collection, now);
                return;
            } else if !genres.is_empty() {
                self.open_page(PageKind::Genre, now);
                return;
            }
        }
        let jump = self.home.take_jump();
        if let Some(series) = jump {
            // `AppModel.openLibrary`: the row's order (newest first) applies to the library that opens.
            let screen = if series { &self.series } else { &self.movies };
            screen.vm().send(swiftly_vm::LibraryIntent::SetSorting {
                sorting: swiftly_library::library_filter::Sorting::Latest,
            });
        }
        let asked = front!(self, s => s.tab());
        if asked != self.tab {
            let old = self.tab;
            self.leave_section(old);
            self.enter_section();
            front!(self, s => s.set_tab(old));
            self.tab = asked.min(4);
            if self.tab == 3 {
                self.attach_seerr();
            }
            self.seen[self.tab] = front!(self, s => s.opened().len());
            self.start_in_front();
            self.focus_search_on_open();
            if jump.is_some() {
                // The heading of a row opens its library at the root, not at a title left open there (`MainView`: `libraryJump`).
                self.parked[self.tab] = None;
                self.parked_under[self.tab].clear();
                self.trail[self.tab].clear();
            }
            // Every way to a section brings its own pages back, a click on its row as well as its key (`MainView.paths`).
            self.slide = None;
            self.form = None;
            self.unpark_current();
            return;
        }
        let opened: Vec<String> = front!(self, s => s.opened().to_vec());
        if opened.len() > self.seen[self.tab] {
            self.seen[self.tab] = opened.len();
            let Some(id) = opened.last() else { return };
            if self.open_card(id, now) {
                return;
            }
            let tile = self.tile_of(id);
            self.push(tile, now);
        }
    }

    /// The Mac's hover prefetch (`SeriesCache.prefetch`, `PlanPreAdvice.prefetch`): the title behind the tile at rest
    /// (the series of an episode) is fetched ahead, so its page starts from the whole title when the push slides in. Once per title and account.
    fn prefetch(&mut self, id: &str) {
        let (Some(w), Some(tile)) = (&self.live, self.tile_of(id)) else {
            return;
        };
        let target = crate::title_target::target_of(&tile);
        let key = format!("{}:{}", w.account.key(), target.id);
        if !self.prefetched.insert(key) {
            return;
        }
        let Ok(server) = w.core.server_for(&w.account) else {
            return;
        };
        let ahead = Arc::clone(&w.ahead);
        w.core.spawn(async move {
            if let Ok(item) = crate::live_server::item(&server, &target.id).await
                && let Ok(mut all) = ahead.lock()
            {
                all.insert(item.id.clone(), item);
            }
        });
    }

    /// Starts playing `id` from the server's resume position (the Continue rail, the Mac's tap).
    fn resume(&mut self, id: &str, now: f64) {
        self.play_since(id, -1.0, now);
    }

    /// Starts title `id` at second `since` (negative: the saved position).
    fn play_since(&mut self, id: &str, since: f64, now: f64) {
        if self.live.is_some() {
            self.start_play(crate::live_play::PlayRequest {
                item_id: id.to_owned(),
                since,
                source_id: None,
            });
        } else {
            self.player = Some(Box::new(PlayerScreen::new(
                self.env,
                self.cx.clone(),
                PlayerScenario::Playing,
                now,
            )));
        }
    }

    /// Prepares `req` for the player. The frames go on until the answer is here (`starting`), and no longer: a time kept
    /// from the start outlived a player that was closed again soon.
    fn start_play(&mut self, req: crate::live_play::PlayRequest) {
        let Some(w) = &self.live else { return };
        self.last_play = Some(req.clone());
        self.starting = Some(w.core.prepare_play(&w.account, req));
    }

    /// Opens the page of a tapped tile: an episode or a season leads to its series (see `title_target`).
    fn push(&mut self, tile: Option<swiftly_vm::Tile>, now: f64) {
        let target = tile.as_ref().map(crate::title_target::target_of);
        // A collection (BoxSet) tile lists its movies on a page of its own, like a collection card (#76).
        if let (Some(w), Some(t), Some(tile)) = (self.live.clone(), &target, tile.as_ref())
            && crate::title_target::tap_of(swiftly_vm::RailKind::NewArrivals, tile)
                == swiftly_rules::tile_target::TileTarget::OpenCollection
            && !t.id.is_empty()
        {
            let page =
                PageScreen::collection_live(self.env, self.cx.clone(), &w, &t.id, &t.name, None);
            let rec = Rec::Collection {
                id: t.id.clone(),
                name: t.name.clone(),
                art: None,
            };
            self.push_live_page(page, &w, rec, now);
            return;
        }
        if let (Some(w), Some(t)) = (&self.live, &target) {
            *w.next_kind.borrow_mut() = t.kind.clone();
            *w.last_title.borrow_mut() = (t.id.clone(), t.name.clone());
            *w.next_spec.borrow_mut() = t.spec.clone();
            *w.seed_tile.borrow_mut() = tile.clone();
        }
        let series = target.as_ref().is_some_and(|t| t.series);
        // `SeasonTarget`: an episode tile carries the season it had when its list loaded; the episode is fetched
        // fresh and the page moves to its real season (the Mac's "Weiter S6E1 oben, Staffel 5 in der Liste" fix).
        self.fresh_season = None;
        if let (Some(w), Some(tile), true) = (&self.live, &tile, series)
            && tile
                .facts
                .kind
                .as_deref()
                .is_some_and(|k| k.eq_ignore_ascii_case("Episode"))
            && let Ok(server) = w.core.server_for(&w.account)
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let episode = tile.id.clone();
            w.core.spawn(async move {
                if let Ok(item) = crate::live_server::item(&server, &episode).await {
                    let _ = tx.send((item.season_id, item.parent_index_number));
                }
            });
            let series_id = target.as_ref().map(|t| t.id.clone()).unwrap_or_default();
            self.fresh_season = Some((series_id, rx));
        }
        let name = target.as_ref().map(|t| (t.id.clone(), t.name.clone()));
        self.push_page(series, name, target, now);
    }

    /// A collection or playlist card of the title menu opens its page (`PagesTarget.collection`, `.playlist`).
    pub fn open_card(&mut self, id: &str, now: f64) -> bool {
        let (is_playlist, key) =
            match (id.strip_prefix("collection:"), id.strip_prefix("playlist:")) {
                (Some(k), _) => (false, k),
                (_, Some(k)) => (true, k),
                _ => return false,
            };
        let Some(w) = self.live.clone() else {
            return true;
        };
        let series = self.tab == 2;
        let screen = if series { &self.series } else { &self.movies };
        let name = screen
            .vm()
            .cards()
            .into_iter()
            .find(|t| t.id == id)
            .map(|t| t.title)
            .unwrap_or_default();
        let art = if series { "tvshows" } else { "movies" };
        let (rec, page) = if is_playlist {
            (
                Rec::Playlist {
                    id: key.to_owned(),
                    name: name.clone(),
                    art: art.to_owned(),
                },
                PageScreen::playlist_live(self.env, self.cx.clone(), &w, key, &name, art),
            )
        } else {
            (
                Rec::Collection {
                    id: key.to_owned(),
                    name: name.clone(),
                    art: Some(art.to_owned()),
                },
                PageScreen::collection_live(self.env, self.cx.clone(), &w, key, &name, Some(art)),
            )
        };
        self.push_live_page(page, &w, rec, now);
        true
    }

    /// Hands the fresh season of an episode to the series page it opened.
    fn pump_fresh_season(&mut self) {
        let Some((series, rx)) = &self.fresh_season else {
            return;
        };
        if let Ok((id, number)) = rx.try_recv() {
            let series = series.clone();
            self.fresh_season = None;
            if let Some(Top::Series(s)) = &mut self.top {
                s.apply_fresh_season(&series, id, number);
            }
        }
    }

    /// Pushes the title page (the wiring already knows the kind and name of the title).
    fn push_page(
        &mut self,
        series: bool,
        tile: Option<(String, String)>,
        target: Option<crate::title_target::Target>,
        now: f64,
    ) {
        self.record(Rec::Title(target.unwrap_or_else(|| {
            crate::title_target::Target {
                series,
                id: String::new(),
                name: String::new(),
                kind: String::new(),
                spec: swiftly_vm::SeriesSpec::default(),
            }
        })));
        let _all = crate::stats::span("suite: push_page");
        let (env, cx) = (self.env, self.cx.clone());
        let t = crate::stats::span("push_page: construct");
        let mut top = if series {
            Top::Series(Box::new(SeriesScreen::overlay(env, cx, Scenario::Ready)))
        } else {
            match &tile {
                Some((id, title)) => Top::Detail(Box::new(DetailScreen::overlay_for(
                    env,
                    cx,
                    Scenario::Ready,
                    (id, title),
                ))),
                None => Top::Detail(Box::new(DetailScreen::overlay(env, cx, Scenario::Ready))),
            }
        };
        drop(t);
        {
            let t = crate::stats::span("push_page: set_env+open");
            let pe = self.page_env();
            on_top!(&mut top, s => s.set_env(pe));
            on_top!(&mut top, s => s.open(now));
            drop(t);
        }
        let _t = crate::stats::span("push_page: with_images");
        if let Some(w) = &self.live {
            let hub = Rc::clone(&w.hub);
            top = match top {
                Top::Detail(d) => Top::Detail(Box::new(d.with_images(hub))),
                Top::Series(d) => Top::Series(Box::new(d.with_images(hub))),
                other => other,
            };
        }
        self.top = Some(top);
        self.pushes += 1;
    }

    /// A Downloads page over the real downloads of the active account (the demo list without one).
    fn downloads_page(&self) -> DownloadsScreen {
        let (env, cx) = (self.env, self.cx.clone());
        let live = self.core.clone().filter(|_| self.live.is_some());
        match (&live, &self.live) {
            (Some(core), Some(w)) => {
                DownloadsScreen::over(env, cx, crate::live_downloads::shared(core, &w.account))
                    .with_settings(Arc::clone(&core.settings))
            }
            _ => DownloadsScreen::new(env, cx, DlScenario::Mixed),
        }
    }

    /// The Downloads page when it is in front, or the same list in the right column of the profile.
    pub fn downloads(&mut self) -> Option<&mut DownloadsScreen> {
        match &mut self.top {
            Some(Top::Downloads(d)) => Some(d),
            Some(Top::Settings(s)) => s.downloads_list(),
            _ => None,
        }
    }

    /// Pushes `screen` as the Downloads page (tests, parity frames with a chosen scenario).
    pub fn show_downloads(&mut self, screen: DownloadsScreen, now: f64) {
        self.show(Top::Downloads(Box::new(screen)), now);
    }

    /// The settings page when it is in front (tests, parity frames).
    pub fn settings(&mut self) -> Option<&mut SettingsScreen> {
        match &mut self.top {
            Some(Top::Settings(s)) => Some(s),
            _ => None,
        }
    }

    /// The Delete key: removes the selected rows when the Downloads page is in edit mode (also on its series page).
    /// Returns whether it did something.
    pub fn delete_key(&mut self, now: f64) -> bool {
        self.busy_until = self.busy_until.max(now + 2500.0);
        let done = self.player.is_none() && self.downloads().is_some_and(|d| d.delete_key());
        if done {
            self.after_top();
        }
        done
    }

    /// Alt + Up / Down: the focused Start row or genre of the Settings page moves one place. Returns whether it did.
    pub fn move_row(&mut self, delta: i32) -> bool {
        match &mut self.top {
            Some(Top::Settings(s)) if self.player.is_none() => s.move_focused_row(delta),
            _ => false,
        }
    }

    /// Closes the menu a title page opened its sheet from.
    fn close_page_menu(page: &mut Top) {
        match page {
            Top::Detail(s) => s.close_menu(),
            Top::Series(s) => s.close_menu(),
            _ => {}
        }
    }

    /// Whether the add sheet floats over a page or a tab (the Downloads screen in front draws nothing else).
    fn sheet_floats(&self) -> bool {
        matches!(&self.top, Some(Top::Downloads(d)) if d.is_sheet_only())
    }

    /// A download button or a tile menu's "Laden" asks for the add popover or the season sheet. It floats over whatever is in
    /// front, a tab too (`MainView.swift`, `tileRequest.load`): the Downloads page never opens for it. The series page's "Laden" builds the season request from live data (`pump_season_read`, `live_downloads::SeasonRead`),
    /// which answers the season reads through [`Suite::season_pending`], [`Suite::season_loaded`] and [`Suite::season_finished`].
    pub fn request_load(&mut self, request: crate::load_sheets::LoadRequest, now: f64) {
        self.busy_until = self.busy_until.max(now + 2500.0);
        if !matches!(
            self.top,
            Some(Top::Downloads(_) | Top::Settings(_) | Top::Login(_))
        ) {
            // The page stays on screen: the sheet floats over it (the Mac's popover under the button). The screen only
            // keeps the sheet's state and input.
            let mut screen = self.downloads_page();
            screen.set_sheet_only(true);
            let pe = self.page_env();
            screen.set_env(pe);
            self.under_sheet = self.top.replace(Top::Downloads(Box::new(screen)));
            if let Some(page) = self.under_sheet.as_mut() {
                Self::close_page_menu(page);
            }
        } else if !matches!(self.top, Some(Top::Downloads(_))) {
            let screen = self.downloads_page();
            self.show(Top::Downloads(Box::new(screen)), now);
        }
        let request = match &self.live {
            Some(w) if !w.smaller_versions() => request.original_only(),
            _ => request,
        };
        if let Some(Top::Downloads(d)) = &mut self.top {
            d.request_load(request);
        }
    }

    /// The seasons of the open season sheet that still have to be read, in batches of three.
    pub fn season_pending(&self) -> Vec<Vec<String>> {
        match &self.top {
            Some(Top::Downloads(d)) => d.season_pending(),
            _ => Vec::new(),
        }
    }

    /// The answer for one season of the open season sheet (`None`: the request failed).
    pub fn season_loaded(&mut self, season: &str, episodes: Option<Vec<swiftly_model::Item>>) {
        if let Some(Top::Downloads(d)) = &mut self.top {
            d.season_loaded(season, episodes);
        }
    }

    /// All seasons of the open season sheet have been tried.
    pub fn season_finished(&mut self) {
        if let Some(Top::Downloads(d)) = &mut self.top {
            d.season_finished();
        }
    }

    /// Whether the title page's anchored menu (More, season list) is open, also while the add sheet floats over it (tests).
    pub fn title_menu_open(&mut self) -> bool {
        let page = self.under_sheet.as_mut().or(self.top.as_mut());
        match page {
            Some(Top::Detail(s)) => s.menu_open(),
            Some(Top::Series(s)) => s.menu_open(),
            _ => false,
        }
    }

    /// Whether the add popover or the season sheet is open on the Downloads page in front.
    pub fn load_open(&self) -> bool {
        matches!(&self.top, Some(Top::Downloads(d)) if d.load_open())
    }

    /// Starts the account switch (`AccountSwitchTransition.start` without a `curve`): the page in front slides out as a still
    /// picture over the emptied stack; nothing flies, so the account's name is not drawn. With `key` the account becomes
    /// active (and the tabs reload) while the picture is on its way out; without it only the stage plays.
    pub fn begin_switch_stage(&mut self, _name: &str, key: Option<String>, now: f64) {
        self.busy_until = self.busy_until.max(now + 2500.0);
        let reduce = self.env.reduce_motion;
        let still = self
            .recede
            .last_page()
            .map(|list| crate::switch_stage::Still::new(list.clone(), reduce));
        if key.is_some() {
            // The stack is emptied at once, under the still picture (`emptyStack`).
            self.top = None;
            self.slide = None;
            self.form = None;
            self.under.clear();
            self.trail[self.tab].clear();
            self.panel_closing = false;
            self.sliding_out = false;
            // The old account's rows leave on the tap (`AccountRowsOut`); the new ones come in at the change.
            self.home.begin_rail_out();
        }
        self.stage = Some(RunningStage {
            still,
            pending: key,
            since: None,
        });
    }

    /// The accounts the Seerr desks speak for: Start, search, and "Problem melden" with "Löschen" (tests).
    #[doc(hidden)]
    pub fn seerr_accounts(&self) -> [Option<String>; 3] {
        [
            self.home.seerr_account(),
            self.search.seerr_account(),
            self.report_desk.as_ref().and_then(|d| d.account_key()),
        ]
    }

    /// The address the desk behind "Problem melden" and "Löschen" speaks to (tests).
    #[doc(hidden)]
    pub fn report_speaks_to(&self) -> Option<&str> {
        self.report_desk
            .as_ref()
            .map(|d| d.access().address.as_str())
    }

    /// The Live TV the page of the sidebar opens (tests).
    #[doc(hidden)]
    pub fn live_tv_in_use(&mut self) -> Option<Arc<crate::live_tv::LiveTv>> {
        self.ensure_live_tv()
    }

    /// Server pictures currently placed in the live app's picture region (tests).
    pub fn pictures_placed(&self) -> usize {
        self.hub.as_ref().map_or(0, |h| h.placed())
    }

    /// The address the Seerr rows of Start speak to; `None` without them (tests).
    pub fn start_speaks_to(&self) -> Option<&str> {
        self.seerr_at.as_deref().filter(|_| self.home.has_seerr())
    }

    /// The address the Seerr rows of the open profile speak to; `None` without them (tests).
    pub fn profile_speaks_to(&self) -> Option<&str> {
        match &self.top {
            Some(Top::Settings(s)) => s.speaks_to(),
            _ => None,
        }
    }

    /// Whether Start has its Seerr rows (tests).
    pub fn start_has_seerr(&self) -> bool {
        self.home.has_seerr()
    }

    /// Whether the account switch stage is running.
    pub fn switch_stage_running(&self) -> bool {
        self.stage.is_some()
    }

    /// Whether a switch is still to come. A stage whose switch is done only slides the old page away: after a switch that could
    /// not be written the accounts page is up again by then, and a row picked on it counts.
    fn switch_pending(&self) -> bool {
        self.stage.as_ref().is_some_and(|s| s.pending.is_some())
    }

    /// The accounts in front. On the desktop that is "Konto" of the profile (`ProfileView`), with the sentence about the
    /// servers that need a new sign-in under their rows; an open profile only turns to it. The other forms have a page.
    fn show_accounts(&mut self, now: f64) {
        if self.env.idiom != swiftly_ui::Idiom::Desktop {
            let screen = match &self.core {
                Some(core) if self.live.is_some() => {
                    accounts_screen(self.env, self.cx.clone(), core)
                }
                _ => LoginScreen::new(self.env, self.cx.clone(), Start::Accounts),
            };
            self.show(Top::Login(Box::new(screen)), now);
            return;
        }
        if let Some(Top::Settings(s)) = &mut self.top
            && s.is_open()
        {
            s.show_account();
            return;
        }
        let mut screen = self.settings_screen();
        if let Some(core) = &self.core {
            screen.set_sign_in_notice(core.sign_in_notice());
        }
        self.show(Top::Settings(Box::new(screen)), now);
    }

    /// The accounts for the menu under the profile picture, as the profile's "Konten" shows them.
    fn people(&self) -> Vec<crate::profile_menu::Person> {
        let (Some(core), true) = (&self.core, self.live.is_some()) else {
            let card = crate::desk::card();
            return vec![crate::profile_menu::Person {
                key: String::new(),
                name: card.user_name().to_owned(),
                under: format!("Jellyfin \u{b7} {}", card.server_name()),
                picture: None,
                active: true,
            }];
        };
        let list = core.accounts_list();
        let used = (list.iter().find(|e| e.active)).map(|e| crate::desk::host_of(&e.server));
        let named = (self.server_look.as_ref())
            .and_then(|l| crate::server_check::ServerCheck::state(l).name);
        list.iter()
            .map(|e| {
                let host = crate::desk::host_of(&e.server);
                // The server in use by its name, another one by its host (`AppModel.serverLabel`).
                let server = match &named {
                    Some(name) if !name.is_empty() && used.as_ref() == Some(&host) => name.clone(),
                    _ => host,
                };
                crate::profile_menu::Person {
                    key: e.key.clone(),
                    name: e.name.clone(),
                    under: format!("{} \u{b7} {server}", kind_label(e.kind)),
                    picture: core.avatar_address(&e.key),
                    active: e.active,
                }
            })
            .collect()
    }

    /// Does what was chosen in the menu under the profile picture.
    fn follow_me(&mut self, now: f64) {
        use crate::profile_menu::Pick;
        let Some(pick) = self.me.take_pick() else {
            return;
        };
        match (pick, self.core.clone().filter(|_| self.live.is_some())) {
            (Pick::Settings, _) => {
                let _ = self.open_settings(now);
            }
            // The sign-in stands in the settings window, back leads to "Konto".
            (Pick::Add, _) => {
                if self.open_settings(now)
                    && let Some(Top::Settings(s)) = &mut self.top
                {
                    s.go_to(crate::settings_screen::Dest::AddAccount);
                    self.follow();
                }
            }
            (Pick::Account(key), Some(core)) if !self.switch_pending() => {
                let name = (core.accounts_list().into_iter()).find(|e| e.key == key);
                if let Some(e) = name {
                    self.begin_switch_stage(&e.name, Some(key), now);
                }
            }
            (Pick::SignOut, Some(core)) => {
                if let Some(e) = core.active_entry() {
                    if core.sign_out_account(&e.key) {
                        self.reload_live();
                    } else {
                        self.say_accounts_unchanged(&core);
                    }
                }
            }
            _ => {}
        }
    }

    /// The page in front waits under the form that opens over it.
    fn make_way(&mut self) {
        if self.env.idiom == swiftly_ui::Idiom::Desktop && self.top_closing() {
            // A page on its way out is gone for a click as well ([`Self::press`]).
            self.finish_pop(false);
        }
        if self.page_can_wait()
            && let Some(mut page) = self.top.take()
        {
            Self::close_page_menu(&mut page);
            self.slide = None;
            self.form = None;
            self.under.push(page);
        }
    }

    /// The sign-out or the switch could not be written: nothing changed, and the app says so over the accounts.
    fn say_accounts_unchanged(&mut self, core: &crate::live::Core) {
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        self.accounts_say(
            core,
            &swiftly_l10n::error_text::account_change_not_saved(&tr),
        );
    }

    /// The accounts in front with `text`: in the strip over the profile on the desktop, else above the list of the accounts
    /// page. Over the profile page back leads to that.
    fn accounts_say(&mut self, core: &crate::live::Core, text: &str) {
        if self.env.idiom == swiftly_ui::Idiom::Desktop {
            let now = self.clock;
            self.show_accounts(now);
            self.show_hint(text, now);
            return;
        }
        let page = accounts_screen(self.env, self.cx.clone(), core).with_notice(text);
        let profile = matches!(self.top, Some(Top::Settings(_)));
        let under = if profile { self.top.take() } else { None };
        let now = self.clock;
        self.show(Top::Login(Box::new(page)), now);
        self.under.extend(under);
    }

    /// Advances the stage to `now`: switches the account at its change time and draws it over `list`. True while it runs.
    fn frame_stage(&mut self, list: &mut DrawList, now: f64) -> bool {
        let Some(run) = &mut self.stage else {
            return false;
        };
        let t = (now - *run.since.get_or_insert(now)).max(0.0) / 1000.0;
        let change = crate::switch_stage::Still::change_at(self.env.reduce_motion);
        // The page that was left lies over everything.
        if run.still.as_ref().is_some_and(|s| s.finished(t)) {
            run.still = None;
        }
        if let Some(still) = &run.still {
            list.append_shifted(&still.frame(t), 0.0);
        }
        let key = if t >= change {
            run.pending.take()
        } else {
            None
        };
        let finished = run.still.is_none() && t >= change;
        if finished {
            self.stage = None;
        }
        if let (Some(key), Some(core)) = (key, self.core.clone()) {
            if core.switch_account(&key) {
                self.reload_live();
                self.home.begin_rail_stagger();
            } else {
                self.home.end_rail_out();
                self.say_accounts_unchanged(&core);
            }
        }
        !finished
    }

    /// Pushes a form page over the tabs.
    /// Feeds `event` to the navigation machine and returns the motion it asks for.
    fn nav_event(&mut self, event: crate::nav_machine::Event) -> crate::nav_machine::Motion {
        let (next, motion) = crate::nav_machine::reduce(self.nav, event);
        self.nav = next;
        motion
    }

    /// Keeps the machine's page and panel equal to what is on screen (a shortcut or a screen may have changed it).
    fn resync_nav(&mut self) {
        use crate::nav_machine::{Page, Panel};
        // A page pushed from a panel (Profile > "Meine Anfragen", the management pages) keeps the panel's sidebar row
        // lit: the panel is still open underneath, so the sidebar follows the page the user is on, not the tab behind.
        let panel_of = |t: &Top| match t {
            Top::Settings(_) => Some(Panel::Settings),
            Top::Login(_) => Some(Panel::Accounts),
            _ => None,
        };
        let panel = match &self.top {
            Some(Top::Page(_)) => self.under.iter().rev().find_map(panel_of),
            Some(t) if !self.panel_closing => panel_of(t),
            _ => None,
        };
        self.nav.panel = panel;
        self.nav.page = match (&self.top, self.after_panel) {
            (Some(Top::Downloads(d)), _) if !d.is_sheet_only() => Page::Downloads,
            // A title opened from there: its row stays the marked one.
            (_, None) if self.downloads_below().is_some() => Page::Downloads,
            (_, Some(p)) => p,
            _ => Page::Tab(self.tab.min(4) as u8),
        };
    }

    /// The settings and profile panel over the active account.
    fn settings_screen(&self) -> SettingsScreen {
        let mut screen = match (&self.core, &self.live) {
            (Some(core), Some(w)) => {
                crate::seerr_engine::refresh(core);
                let convert = core.convert_rights.get(&w.account.key());
                SettingsScreen::live(self.env, self.cx.clone(), core, false)
                    .with_convert_right(convert)
                    .with_seerr(Box::new(crate::seerr_link::LiveSeerr::new(
                        std::sync::Arc::clone(core),
                    )))
                    .with_check(Box::new(crate::server_check::LiveCheck::new(
                        std::sync::Arc::clone(core),
                    )))
                    .with_seerr_desk_opt(crate::seerr_desk::Desk::stored(core))
                    .with_admin(match crate::server_admin_link::LiveAdmin::new(core) {
                        Some(l) => Box::new(l),
                        None => Box::new(crate::server_admin_link::NoAdmin),
                    })
                    .with_choices(Box::new(crate::home_choices::LiveChoices::new(
                        std::sync::Arc::clone(core),
                    )))
            }
            _ => SettingsScreen::new(self.env, self.cx.clone(), false),
        };
        // Profil > Live TV is drawn only while the server offers Live TV (the sidebar row's own check).
        screen.set_live_offered(matches!(
            &self.live_avail,
            Some((_, c)) if c.load(std::sync::atomic::Ordering::SeqCst) == 1
        ));
        screen
            .vm()
            .set_start_libraries(self.home.vm().start_libraries());
        if let (Some(core), true) = (&self.core, self.live.is_some()) {
            screen.set_accounts(
                core.accounts_list()
                    .into_iter()
                    .map(|e| {
                        (
                            e.name,
                            format!("{} \u{b7} {}", kind_label(e.kind), e.server),
                            e.active,
                        )
                    })
                    .collect(),
            );
            screen.set_sign_in_rows(broken_rows(core));
            screen.set_pictures(
                core.accounts_list()
                    .iter()
                    .map(|e| core.avatar_address(&e.key))
                    .collect(),
            );
        }
        #[cfg(feature = "share")]
        if let (Some(core), true) = (&self.core, self.live.is_some()) {
            screen = screen
                .with_connect(Box::new(crate::share_link::LiveConnect::new(Arc::clone(
                    core,
                ))))
                .with_give(Box::new(crate::share_give::LiveGive::new(Arc::clone(core))));
        }
        if let Some(w) = &self.live {
            screen = screen.with_images(Rc::clone(&w.hub));
            if let Some(core) = &self.core {
                screen = screen.with_downloads(crate::live_downloads::shared(core, &w.account));
            }
        }
        screen
    }

    /// A sidebar tap while a panel is open: the panel leaves (the profile sinks, the accounts page fades) over the page asked
    /// for (or the one behind). The page change happens now; the panel stays on top until it has left.
    fn close_panel_for(&mut self, page: Option<crate::nav_machine::Page>, now: f64) {
        use crate::nav_machine::{Event, Page};
        let event = page.map_or(Event::ClosePanel, Event::Select);
        self.resync_nav();
        self.drop_panels_below();
        let motion = self.nav_event(event);
        debug_assert!(
            motion == crate::nav_machine::Motion::PanelOut
                || motion == crate::nav_machine::Motion::None
        );
        self.panel_closing = true;
        match page {
            Some(Page::Tab(i)) if usize::from(i) != self.tab => {
                let old = self.tab;
                self.leave_section(old);
                front!(self, s => s.set_tab(old));
                front!(self, s => s.set_tab(usize::from(i)));
                self.tab = usize::from(i).min(4);
                if self.tab == 3 {
                    self.attach_seerr();
                }
                self.seen[self.tab] = front!(self, s => s.opened().len());
                self.enter_section();
                self.start_in_front();
                self.focus_search_on_open();
            }
            Some(Page::Downloads) => self.after_panel = Some(Page::Downloads),
            _ => {}
        }
        // Ask the panel to close: it sheds a sheet or a sub page first, so ask until it is closed.
        if let Some(t) = &mut self.top {
            for _ in 0..4 {
                if !on_top!(t, s => s.is_open()) {
                    break;
                }
                on_top!(t, s => s.back(now));
            }
        }
    }

    /// Whether a form page comes and goes in place, with [`TitleFade`]: the sign-in and accounts page of the desktop.
    fn stands_at_once(&self, top: &Top) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop && matches!(top, Top::Login(_))
    }

    fn show(&mut self, mut top: Top, now: f64) {
        self.cancel_top_search();
        match &top {
            Top::Settings(_) | Top::Login(_) => {
                // A form page that replaces another one takes its record.
                if matches!(self.top, Some(Top::Settings(_) | Top::Login(_))) {
                    self.trail[self.tab].pop();
                }
                let rec = if matches!(top, Top::Settings(_)) {
                    Rec::Settings
                } else {
                    Rec::Accounts
                };
                self.record(rec);
            }
            _ => {}
        }
        let style = if self.env.idiom != swiftly_ui::Idiom::Desktop {
            NavStyle::for_idiom(self.env.idiom)
        } else if Self::is_window(&top) {
            NavStyle::Window
        } else if matches!(top, Top::Settings(_)) {
            NavStyle::Touch
        } else {
            NavStyle::Desktop
        };
        {
            // By the page that comes, not by the one it leaves: with the old one gone the sign-in of the first start got the
            // width beside a sidebar that is not there.
            let pe = self.env_of(&top);
            let cover = self.covers_window(&top);
            if cover {
                self.profile_dy = 0.0;
                self.profile_press_dy = None;
            }
            if let Top::Login(l) = &mut top {
                l.set_cover(cover);
            }
            on_top!(&mut top, s => s.set_env(pe));
            on_top!(&mut top, s => s.open(now));
        }
        // Sidebar destinations change section in place. On the desktop the settings window grows in over the app; the sign-in
        // and accounts page stands at once like every page over a section.
        let panel = !matches!(top, Top::Downloads(_) | Top::Live(_));
        self.form = self.stands_at_once(&top).then(TitleFade::standing);
        if self.top.is_none() && panel && self.form.is_none() {
            let mut nav = Nav::new(0_u8, style);
            nav.set_reduce_motion(self.env.reduce_motion);
            nav.push(1, now);
            self.slide = Some(nav);
        } else if self.place_of(&top).is_none()
            || !self.slide.as_ref().is_some_and(|n| n.is_animating())
        {
            // A sign-in page asked for at once stands in a window that is still coming.
            self.slide = None;
        }
        // MainView.swift (Catalyst 59c74f5e8): the outgoing section stops
        // drawing immediately. Mixing Live TV over the library leaks its filters.
        if matches!(&top, Top::Live(_)) || matches!(&top, Top::Downloads(d) if !d.is_sheet_only()) {
            self.enter_section();
        }
        self.panel_closing = false;
        self.sliding_out = false;
        self.place_closing = false;
        if let Top::Downloads(d) = &mut top {
            d.set_opened_at(self.trail[self.tab].len());
        }
        self.top = Some(top);
        // The row that opened the page has led where it leads.
        if let Some(s) = self.place_beside() {
            let _ = s.take_led_on();
        }
        self.pushes += 1;
    }

    /// The notice line of the sign-in or accounts page in front (tests).
    #[doc(hidden)]
    pub fn login_notice(&self) -> Option<String> {
        match &self.top {
            Some(Top::Login(l)) => l.error().map(str::to_owned),
            _ => None,
        }
    }

    /// Whether the page in front is a settings, downloads or sign-in page (tests).
    pub fn form_open(&self) -> Option<&'static str> {
        match &self.top {
            Some(Top::Settings(_)) => Some("settings"),
            Some(Top::Downloads(_)) => Some("downloads"),
            Some(Top::Login(l)) => Some(if l.step() == crate::login_screen::Step::Accounts {
                "accounts"
            } else {
                "login"
            }),
            _ => None,
        }
    }

    /// A sheet of the page in front is open: it is modal and takes every click and shortcut (the Mac's `.sheet`).
    fn sheet_modal(&self) -> bool {
        self.load_open() || self.form_sheet_open()
    }

    /// Whether the settings or downloads page in front has a sheet or a choice list open (tests).
    pub fn form_sheet_open(&self) -> bool {
        match &self.top {
            Some(Top::Settings(s)) => s.sheet_open(),
            Some(Top::Downloads(d)) => d.sheet_open(),
            _ => false,
        }
    }

    /// A hub row or the account list asked for another form page: it replaces the one in front.
    fn follow(&mut self) {
        let (env, cx) = (self.env, self.cx.clone());
        let live = self.core.clone().filter(|_| self.live.is_some());
        let hub = self.hub.clone();
        let mut sign_out = false;
        let mut looks_wanted = false;
        let mut whats_new = false;
        let mut live_edit = false;
        let mut list_wanted = false;
        let mut support_wanted = false;
        if let Some(Top::Settings(s)) = &mut self.top {
            for e in s.take_effects() {
                crate::effects::post(e);
            }
        }
        let next = match &mut self.top {
            Some(Top::Settings(s)) => s.take_dest().and_then(|d| match d {
                // The list stands in the profile's right column (`ProfileColumnPage.downloads`), the profile stays.
                Dest::Downloads if env.idiom == swiftly_ui::Idiom::Desktop => {
                    list_wanted = true;
                    None
                }
                Dest::Downloads => Some(Top::Downloads(Box::new(match (&live, &self.live) {
                    (Some(core), Some(w)) => DownloadsScreen::over(
                        env,
                        cx.clone(),
                        crate::live_downloads::shared(core, &w.account),
                    )
                    .with_settings(Arc::clone(&core.settings)),
                    _ => DownloadsScreen::new(env, cx.clone(), DlScenario::Mixed),
                }))),
                Dest::Accounts => Some(Top::Login(Box::new(match &live {
                    Some(core) => accounts_screen(env, cx, core),
                    None => LoginScreen::new(env, cx, Start::Accounts),
                }))),
                Dest::QuickShare => Some(Top::Login(Box::new(match &live {
                    Some(core) => LoginScreen::share(env, cx, core.sign_in_backend()),
                    None => LoginScreen::new(env, cx, Start::Share),
                }))),
                Dest::AddServer => Some(Top::Login(Box::new(match &live {
                    Some(core) => with_hub(
                        LoginScreen::live(env, cx, core.sign_in_backend()).into_add(),
                        &hub,
                    ),
                    None => LoginScreen::new(env, cx, Start::AddKind),
                }))),
                Dest::AddAccount => Some(Top::Login(Box::new(match &live {
                    Some(core) => with_hub(
                        LoginScreen::live(env, cx, core.sign_in_backend())
                            .into_entry(add_account_entry(core.account())),
                        &hub,
                    ),
                    None => LoginScreen::new(env, cx, Start::AddKind),
                }))),
                Dest::SignInAgain(key) => live.as_ref().map(|core| {
                    Top::Login(Box::new(with_hub(
                        sign_in_again_screen(env, cx, core, &key),
                        &hub,
                    )))
                }),
                Dest::Support => {
                    support_wanted = true;
                    None
                }
                // The looks panel comes up over Start once the page above it has slid away (`openLooksOnHome`).
                Dest::Looks => {
                    looks_wanted = true;
                    None
                }
                Dest::WhatsNew => {
                    whats_new = true;
                    None
                }
                Dest::SignOut => {
                    sign_out = true;
                    None
                }
                // Profil > Live TV > Sender bearbeiten: the Live TV page with its edit page open.
                Dest::LiveEdit => {
                    live_edit = true;
                    None
                }
            }),
            Some(Top::Login(l)) => {
                // A greyed "Neu anmelden nötig" row opens that server's sign-in directly (u7-1b).
                let again = l.take_sign_in_again().and(l.take_sign_in_row());
                // Also with nobody signed in: the accounts page of "an account needs sign-in" has no live app behind it.
                let sign_in_core = self.core.clone();
                (l.add_server() || again.is_some()).then(|| {
                    Top::Login(Box::new(match &sign_in_core {
                        Some(core) => {
                            let s = match again {
                                None => {
                                    LoginScreen::live(env, cx, core.sign_in_backend()).into_add()
                                }
                                Some(key) => sign_in_again_screen(env, cx, core, &key),
                            };
                            with_hub(s, &hub)
                        }
                        None => LoginScreen::new(env, cx, Start::AddKind),
                    }))
                })
            }
            _ => None,
        };
        if let Some(t) = next {
            // The account pages are pushed over the profile page (the Mac's navigation stack): it stays drawn below while
            // they slide in and is where back leads. With nobody signed in back leads to the welcome page the same way.
            let pushed = match &self.top {
                Some(Top::Settings(_)) => true,
                Some(Top::Login(_)) => self.live.is_none(),
                _ => false,
            };
            if pushed && matches!(t, Top::Login(_)) {
                // First what is left: the page is laid out in the column of the profile under it.
                let prev = self.top.take();
                self.under.extend(prev);
                let now = self.clock;
                self.show(t, now);
            } else {
                self.show(t, 0.0);
            }
        }
        if live_edit {
            let now = self.clock;
            if self.run_command("cmd.live_tv", now)
                && let Some(Top::Live(p)) = &mut self.top
            {
                p.open_edit();
            }
        }
        if list_wanted {
            let list = self.downloads_page();
            if let Some(Top::Settings(s)) = &mut self.top {
                s.set_downloads_list(list);
            }
        }
        if whats_new {
            self.show_whats_new();
        }
        if support_wanted {
            self.open_support_page(self.clock);
        }
        if looks_wanted {
            let now = self.clock;
            self.pop_to_root(now);
            // The profile place sheds a sub page first: ask until it is closed, so the panel opens over Start and not over the
            // profile (`GiftFlow.openLooksOnHome`: `goHome()` first; reference is now Catalyst build 61: `catalyst-set-looks.png`).
            if let Some(t) = &mut self.top {
                for _ in 0..4 {
                    if !on_top!(t, s => s.is_open()) {
                        break;
                    }
                    on_top!(t, s => s.back(now));
                }
            }
            self.goto_tab(0, now);
            self.looks_at = Some(now + 320.0);
        }
        if sign_out
            && let Some(core) = live
            && let Some(e) = core.active_entry()
        {
            if core.sign_out_account(&e.key) {
                self.reload_live();
            } else {
                self.say_accounts_unchanged(&core);
            }
        }
    }

    /// The pushed page left the stack: drop it.
    /// The pushed page that closed leaves the stack: its way back is a step forward again (Downloads is no page of the
    /// stack), and the page behind it (or the base screen) is in front.
    fn finish_pop(&mut self, was_downloads: bool) {
        // The page leaves the stack; its way back is a step forward again (Downloads is no page of the stack).
        if !was_downloads {
            let old = self.here();
            self.trail[self.tab].pop();
            if self.silent_pops > 0 {
                self.silent_pops -= 1;
            } else if !self.stepping {
                self.went_back(old);
            }
        }
        self.slide = None;
        self.form = None;
        self.top = None;
        self.panel_closing = false;
        if std::mem::take(&mut self.place_closing) {
            self.under
                .retain(|t| !matches!(t, Top::Settings(_) | Top::Login(_)));
        }
        if self.after_panel.take() == Some(crate::nav_machine::Page::Downloads) {
            let now = self.clock;
            let screen = self.downloads_page();
            self.show(Top::Downloads(Box::new(screen)), now);
        } else if let Some(prev) = self.under.pop() {
            // Back from a person page leads to the title page it was opened from (the Mac's navigation stack); back
            // from the account pages leads to the profile page, which is a panel and rests at the end of its slide.
            if self.stands_at_once(&prev) {
                self.form = Some(TitleFade::standing());
            } else if matches!(prev, Top::Settings(_) | Top::Login(_)) {
                let style =
                    if Self::is_window(&prev) && self.env.idiom == swiftly_ui::Idiom::Desktop {
                        NavStyle::Window
                    } else {
                        NavStyle::for_idiom(self.env.idiom)
                    };
                let mut nav = Nav::new(0_u8, style);
                nav.set_reduce_motion(self.env.reduce_motion);
                nav.push(1, self.clock - 10_000.0);
                nav.update(self.clock);
                self.slide = Some(nav);
            }
            self.top = Some(prev);
        } else {
            // The page behind brings back its own pushed stack.
            self.top = self.parked[self.tab].take();
        }
    }

    /// The X on a sign-in page in the settings window closes the window: the areas and the page leave together, and
    /// [`Self::finish_pop`] takes the settings off the stack with the page.
    fn close_place(&mut self) {
        let asked = match &mut self.top {
            Some(Top::Login(l)) => l.take_close_place(),
            _ => false,
        };
        if asked && !self.place_closing {
            self.close_whole_place();
        }
    }

    fn close_whole_place(&mut self) {
        self.place_closing = true;
        if let Some(Top::Login(l)) = &mut self.top {
            l.leave();
        }
        let mut nav = Nav::new(0_u8, NavStyle::Window);
        nav.set_reduce_motion(self.env.reduce_motion);
        nav.push(1, self.clock - 10_000.0);
        nav.update(self.clock);
        self.slide = Some(nav);
        self.form = None;
        self.sliding_out = false;
    }

    /// A page that is closing (`is_open` false, still on its way out): a click now belongs to what is behind it.
    fn top_closing(&self) -> bool {
        matches!(
            &self.top,
            Some(Top::Detail(_) | Top::Series(_) | Top::Page(_))
        ) && self
            .top
            .as_ref()
            .is_some_and(|t| on_top!(t, s => !s.is_open()))
    }

    /// The server refused the active token (start check or the first 401 on any page): the account is dropped, the server is
    /// listed as "Neu anmelden nötig" and the accounts open with the notice (u7-5b). Returns whether it was so.
    fn leave_refused(&mut self) -> bool {
        let refused =
            self.live.is_some() && self.core.as_ref().is_some_and(|core| core.take_revoked());
        if refused {
            self.reload_live();
            if self.live.is_some() {
                self.show_accounts(self.clock);
            }
        }
        refused
    }

    fn after_top(&mut self) {
        if self.behind {
            return;
        }
        self.leave_column();
        self.follow();
        self.close_place();
        // The sign-in asks the system for the clipboard (Quick Connect code) and the browser (Plex).
        if let Some(Top::Login(l)) = &mut self.top {
            if let Some(text) = l.take_copy() {
                crate::signin_flows::copy_text(&text);
            }
            if let Some(url) = l.take_open() {
                crate::effects::post(crate::effects::Effect::OpenUrl(url));
            }
        }
        if let (Some(core), Some(Top::Settings(sc)), true) =
            (self.core.clone(), &mut self.top, self.live.is_some())
            && let Some(i) = sc.take_picked()
        {
            let entry = core
                .accounts_list()
                .get(i)
                .map(|e| (e.key.clone(), e.name.clone()));
            // Picking the account that is already active changes nothing.
            if let Some((key, name)) = entry
                && !core.active_entry().is_some_and(|a| a.key == key)
                && !self.switch_pending()
            {
                let now = self.clock;
                self.begin_switch_stage(&name, Some(key), now);
            }
            return;
        }
        if let (Some(core), Some(Top::Login(l)), true) =
            (self.core.clone(), &self.top, self.live.is_some())
            && let Some(i) = l.switched()
        {
            let entry = core
                .accounts_list()
                .get(i)
                .map(|e| (e.key.clone(), e.name.clone()));
            if let Some((key, name)) = entry {
                if let Some(Top::Login(l)) = &mut self.top {
                    l.clear_switched();
                }
                // Picking the account that is already active changes nothing.
                if !core.active_entry().is_some_and(|a| a.key == key) && !self.switch_pending() {
                    let now = self.clock;
                    self.begin_switch_stage(&name, Some(key), now);
                }
                return;
            }
        }
        if self.leave_refused() {
            return;
        }
        if let (Some(core), Some(Top::Login(l))) = (self.core.clone(), &mut self.top)
            && self.live.is_some()
            && let Some(i) = l.take_sign_out()
            && let Some(e) = core.accounts_list().get(i).cloned()
        {
            let was_active = e.active;
            if !core.sign_out_account(&e.key) {
                self.say_accounts_unchanged(&core);
            } else if was_active {
                self.reload_live();
            } else {
                self.top = Some(Top::Login(Box::new(accounts_screen(
                    self.env,
                    self.cx.clone(),
                    &core,
                ))));
            }
            return;
        }
        if let (Some(core), Some(Top::Login(l))) = (&self.core, &self.top)
            && l.signed_in().is_some()
        {
            // Signed in through the row of a refused server: that row is done, also at a new address.
            if let Some((kind, address)) = l.refused() {
                core.forget_sign_in(*kind, address);
            }
            self.reload_live();
            return;
        }
        if let Some(t) = &self.top {
            // The profile can close on mouse-up, before the next frame has
            // reversed its cover transition. Keep it until that pop has run.
            let profile =
                self.desktop_profile_cover() || self.window_cover() && self.slide.is_some();
            // The suite moves these two itself: once their way out has run they are gone.
            let form = self.form.as_ref().filter(|_| matches!(t, Top::Login(_)));
            let own = profile || form.is_some();
            let moving = self
                .slide
                .as_ref()
                .is_some_and(|nav| nav.is_animating() || (profile && !self.sliding_out))
                || form.is_some_and(|f| f.open || f.moving);
            // The desktop cover owns the whole transition. Once it is offscreen,
            // pending input or shared image loads must not keep an invisible form
            // in front of the toolbar. Other pages can still animate internally.
            // A title page or a page like Anfragen counts its own motion only: `wants_frame` is also true while any picture
            // of the window loads, and the page that left lay in front unseen for that long and took the clicks.
            let gone = !moving
                && match t {
                    Top::Detail(s) => !s.is_open() && !s.slides(),
                    Top::Series(s) => !s.is_open() && !s.slides(),
                    Top::Page(s) => !s.is_open() && !s.slides(),
                    _ => on_top!(t, s => !s.is_open() && (own || !s.wants_frame())),
                };
            let was_downloads = matches!(t, Top::Downloads(_));
            if gone {
                self.finish_pop(was_downloads);
            }
        }
    }

    /// The real app is idle: nothing was touched for a while and nothing animates. The shell then looks again about
    /// four times a second (answers of the network) instead of every vsync.
    pub fn live_idle(&self, now: f64) -> bool {
        self.live.is_some()
            && now >= self.busy_until
            && self.starting.is_none()
            && self.player.is_none()
    }

    /// (pending, failed) picture loads of the app's hub (render scripts: `wait-images`).
    pub fn image_counts(&self) -> (usize, usize) {
        self.hub.as_ref().map_or((0, 0), |h| h.image_counts())
    }

    /// Fills the rest of the image page with grey blocks, as a long session of posters and icons does (live checks:
    /// `--script` step `fill-images`). Returns how many blocks fitted.
    pub fn fill_image_page(&self) -> usize {
        // Big blocks first, then smaller ones, until not even a thin strip fits.
        [256_u32, 64, 8]
            .into_iter()
            .map(|side| {
                let block = vec![40_u8; (side * side * 4) as usize];
                std::iter::from_fn(|| self.cx.add_image(side, side, &block)).count()
            })
            .sum()
    }

    /// Whether the player still fades in or out over the page (tests).
    pub fn player_fading(&self) -> bool {
        self.recede.moving()
    }

    /// Whether a window that draws nothing still steps its player: while one is open, paused too. "Play" and a jump can come
    /// from the group or from another device, and nothing else wakes the window for them.
    pub fn player_steps_unseen(&self) -> bool {
        self.player.is_some()
    }

    /// Whether the player is open over the app.
    pub fn player_open(&self) -> bool {
        self.player.is_some()
    }

    /// How much of the player the last frame showed (0 to 1): it fades over the page on the desktop only.
    pub fn player_shown(&self) -> f32 {
        if self.env.idiom == swiftly_ui::Idiom::Desktop {
            self.recede.shown()
        } else {
            f32::from(u8::from(self.player_open()))
        }
    }

    /// What the system's media widgets show (`None` when no player plays).
    pub fn now_playing(&self) -> Option<crate::media_keys::NowPlaying> {
        self.player.as_ref().and_then(|p| p.now_playing())
    }

    /// Whether the user switched the Discord presence on (`discordAnzeigen`; off in the demo and without a store).
    pub fn discord_allowed(&self) -> bool {
        crate::live::current().is_some_and(|w| crate::settings_run::discord_on(&*w.core.settings))
    }

    /// A button of the system's media widgets or a headset: the intent goes to the player like the on-screen button.
    pub fn player_intent(&mut self, intent: swiftly_vm::PlayerIntent, now: f64) {
        if let Some(p) = self.player.as_mut() {
            p.send_intent(intent, now);
        }
        self.after_player();
    }

    /// The pointer moved with no button held (hover, tooltips, controls wake in the player).
    pub fn player_pointer(&mut self, x: f32, y: f32, now: f64) {
        if let Some(p) = &mut self.player {
            p.pointer_move(x, y, now);
        }
    }

    /// The pointer left the window.
    pub fn player_pointer_left(&mut self, now: f64) {
        if let Some(p) = &mut self.player {
            p.pointer_leave(now);
        }
    }

    /// The app goes to the background: a running player reports its position now.
    pub fn player_app_backgrounded(&mut self, now: f64, paused: bool) {
        if let Some(p) = &mut self.player {
            p.app_backgrounded(now, paused);
        }
    }

    /// The window is closing: a running player stops and reports its position (`NSWindow.willCloseNotification`).
    /// Returns whether a player was open.
    pub fn player_window_closing(&mut self, now: f64) -> bool {
        match &mut self.player {
            Some(p) => {
                p.window_closing(now);
                true
            }
            None => false,
        }
    }

    /// The wheel over the player's volume control; whether it was used.
    pub fn player_wheel(&mut self, x: f32, y: f32, dy: f32, precise: bool, now: f64) -> bool {
        // A sheet of the window over the player has the wheel for itself.
        if self.who_open()
            || self.report.open()
            || self.delete.open()
            || self.together_front()
            || self.remote_front()
        {
            return false;
        }
        self.player.as_mut().is_some_and(|p| {
            p.volume_wheel(x, y, dy, precise, now) || p.volume_wheel_on_picture(dy, precise, now)
        })
    }

    /// The window fullscreen state for the player's button glyph and Esc.
    pub fn player_set_fullscreen(&mut self, on: bool) {
        self.elsewhere.page.set_fullscreen(on);
        if let Some(p) = &mut self.player {
            p.set_fullscreen(on);
        }
    }

    /// The player asked the window to toggle fullscreen (read once).
    pub fn player_fullscreen_request(&mut self) -> bool {
        self.player
            .as_mut()
            .is_some_and(|p| p.take_fullscreen_request())
            || self.elsewhere.page.take_fullscreen_request()
    }

    /// Whether the player of another device's playback is over the window: it takes every click and key.
    pub fn remote_front(&self) -> bool {
        self.player.is_none() && self.elsewhere.page.open()
    }

    /// Whether the page in front carries the mini player of another device's playback: a root page, not the Search one.
    /// Downloads in edit mode has its own button there ("2 entfernen"), and the mini player would lie over it.
    fn elsewhere_shown(&self) -> bool {
        let editing = matches!(&self.top, Some(Top::Downloads(d)) if d.editing());
        self.top_row_shown() && self.top_is_root() && !self.has_live_search() && !editing
    }

    /// A redraw that reuses the last built interface: the open player hands over its newest video picture.
    pub fn player_video_step(&mut self) {
        if let Some(p) = self.player.as_mut() {
            p.video_step();
            if let (true, Some(tv)) = (self.live_playing, &self.live_tv) {
                tv.feed_session(p.video_frames());
            }
        }
    }

    /// The cursor hides together with the controls.
    pub fn player_cursor_hidden(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.cursor_hidden())
    }

    /// Puts a ready player in front of the app, as a started film does (tests and demos).
    pub fn show_player(&mut self, player: PlayerScreen) {
        self.player = Some(Box::new(player));
    }

    /// The player in front (tests).
    pub fn player(&mut self) -> Option<&mut PlayerScreen> {
        self.player.as_deref_mut()
    }

    /// Play on a Detail or Series page opens the player with the fake engine.
    fn check_play(&mut self, now: f64) {
        // A trailer page of the core opens in the browser (the Mac's `NSWorkspace.open`).
        let links = match &mut self.top {
            Some(Top::Detail(d)) => d.take_web(),
            Some(Top::Series(s)) => s.take_web(),
            _ => Vec::new(),
        };
        for link in links {
            crate::effects::post(crate::effects::Effect::OpenUrl(link));
        }
        let (n, last) = match &self.top {
            Some(Top::Detail(d)) => (d.log().len(), d.log().last().cloned()),
            Some(Top::Series(d)) => (d.log().len(), d.log().last().cloned()),
            Some(Top::Page(d)) => (d.log().len(), d.log().last().cloned()),
            _ => return,
        };
        self.start_asked_play();
        if self.logged.0 != self.pushes {
            self.logged = (self.pushes, 0);
        }
        if n > self.logged.1 {
            self.logged.1 = n;
            if self.live.is_none()
                && last.is_some_and(|l| l.starts_with("play") || l.starts_with("start version"))
            {
                self.player = Some(Box::new(PlayerScreen::new(
                    self.env,
                    self.cx.clone(),
                    PlayerScenario::Playing,
                    now,
                )));
            }
        }
    }

    /// Starts the title the page in front asks to play. Also once per frame: an answer the page waits for ("Zufällig
    /// abspielen" reads the episodes first) comes between two presses, and the request stayed there until the next one.
    fn start_asked_play(&mut self) {
        if self.live.is_none() {
            return;
        }
        let req = match &mut self.top {
            Some(Top::Detail(d)) => d.take_play(),
            Some(Top::Series(d)) => d.take_play(),
            Some(Top::Page(d)) => d.take_play(),
            _ => None,
        };
        if let Some(req) = req {
            self.start_play(req);
        }
    }

    /// Gives the search the Seerr block when a Seerr session is stored (it is read again when the search is shown, so
    /// a connection made in Settings counts without a restart).
    fn attach_seerr(&mut self) {
        let (Some(core), Some(w)) = (&self.core, &self.live) else {
            return;
        };
        if self.search.has_seerr() && self.home.has_seerr() {
            return;
        }
        // A Swiftly Engine says first who answers requests; [`Self::sync_seerr_home`] comes back when it has.
        if core.account_at_engine() && core.seerr_start.undecided() {
            return;
        }
        // One desk for both: the search and the home block share the connection, the rights and the titles read so far.
        if let Some(access) = core.seerr_access() {
            self.seerr_at = Some(access.address.clone());
            let desk = crate::seerr_desk::Desk::over(core, access).with_account(w.account.clone());
            if !self.search.has_seerr() {
                self.search.set_seerr(desk.clone());
            }
            if !self.home.has_seerr() {
                self.home.set_seerr(desk);
            }
        }
    }

    /// Seerr connects in Settings or goes away: the Start block follows at once, without a restart (the iPhone reloads
    /// its block when `connected` changes). One lookup in the settings map per frame.
    fn sync_seerr_home(&mut self) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let stored = core.requests_connected();
        // Read after the session: one the settings sync just brought waits until it is decided whether it moves to https.
        let undecided = core.seerr_start.undecided();
        // Another Seerr answers now (the Engine after a disconnect, a person's own after a sign-in): both blocks change over.
        let moved = !undecided
            && self.seerr_at.as_ref().is_some_and(|at| {
                core.seerr_access()
                    .is_some_and(|a| !swiftly_seerr::same_address(&a.address, at))
            });
        if stored && moved {
            self.search.clear_seerr();
            self.home.clear_seerr();
            self.attach_seerr();
        } else if stored && !undecided && !self.home.has_seerr() {
            self.attach_seerr();
        } else if !stored && self.home.has_seerr() {
            self.home.clear_seerr();
        }
        if !undecided && let Some(Top::Settings(s)) = &mut self.top {
            s.follow_seerr(&core);
        }
        // The search keeps its block over a silent Seerr, but not over a server without requests.
        if self.search.has_seerr() && !core.requests_offered() {
            self.search.clear_seerr();
        }
    }

    /// A Seerr tile (search block, suggestions, the person's request rail) opens the Seerr title page over the stack
    /// (the Mac's `navigator.openIt(.seerrTitle)`).
    fn check_seerr(&mut self, now: f64) {
        use crate::seerr_desk::SeerrRoute;
        let server_open = match &mut self.top {
            Some(Top::Page(p)) => p.take_server_open(),
            _ => false,
        };
        if server_open {
            if let Some(Top::Settings(s)) = self.under.last_mut() {
                s.show_server_page();
            }
            self.back(now);
            return;
        }
        let route = match &mut self.top {
            Some(Top::Settings(s)) => s.take_seerr_route(),
            None if self.tab == 0 => self.home.take_admin_open().then_some(SeerrRoute::Admin),
            _ => None,
        };
        let hit = match &mut self.top {
            Some(Top::Page(p)) => p.take_seerr(),
            Some(Top::Series(s)) => s.take_seerr(),
            Some(Top::Detail(d)) => d.take_seerr(),
            // A row of the "Verwaltung" column of the profile place.
            Some(Top::Settings(s)) => s.embedded_page().and_then(|p| p.take_seerr()),
            None if self.tab == 3 => self.search.take_seerr(),
            None if self.tab == 0 => self.home.take_seerr(),
            _ => None,
        };
        let Some(w) = self.live.clone() else {
            return;
        };
        if let (Some(route), Some(Top::Settings(s))) = (route, &mut self.top) {
            // "Verwaltung" of the profile place: Anfragen and Meldungen stand in the place's right column beside the
            // list (Catalyst `ManagementHubView` in `PadProfile`), not as a page pushed over it.
            let page = match route {
                SeerrRoute::Requests => PageScreen::requests_live(self.env, self.cx.clone(), &w),
                SeerrRoute::Admin => PageScreen::admin_live(self.env, self.cx.clone(), &w),
                SeerrRoute::Issues => {
                    PageScreen::admin_live_on(self.env, self.cx.clone(), &w, true)
                }
            };
            if let Some(page) = page {
                s.set_verwaltung(page.with_images(Rc::clone(&w.hub)));
            }
            return;
        }
        let page = if let Some(route) = route {
            match route {
                SeerrRoute::Requests => PageScreen::requests_live(self.env, self.cx.clone(), &w),
                SeerrRoute::Admin => PageScreen::admin_live(self.env, self.cx.clone(), &w),
                SeerrRoute::Issues => {
                    PageScreen::admin_live_on(self.env, self.cx.clone(), &w, true)
                }
            }
        } else if let Some(hit) = hit {
            // A Seerr title the pointer rested on in the search is there already (or on its way).
            let ahead = (self.tab == 3)
                .then(|| self.search.seerr_ahead(&hit))
                .flatten();
            PageScreen::seerr_live(self.env, self.cx.clone(), &w, hit, ahead)
        } else {
            None
        };
        let Some(mut page) = page else {
            return;
        };
        page.set_server_tab(matches!(self.top, Some(Top::Settings(_))));
        let mut top = Top::Page(Box::new(page.with_images(Rc::clone(&w.hub))));
        let pe = self.env_of(&top);
        on_top!(&mut top, s => s.set_env(pe));
        on_top!(&mut top, s => s.open(now));
        if let Some(prev) = self.top.take() {
            self.under.push(prev);
        }
        self.top = Some(top);
        self.pushes += 1;
        self.busy_until = self.busy_until.max(now + 2500.0);
    }

    /// The sidebar's Requests section, including the discovery rails.
    fn open_requests(&mut self, now: f64) {
        let Some(w) = self.live.clone() else {
            return;
        };
        let Some(mut page) = PageScreen::requests_live(self.env, self.cx.clone(), &w) else {
            return;
        };
        page.set_server_tab(false);
        page.set_root(true);
        let mut top = Top::Page(Box::new(page.with_images(Rc::clone(&w.hub))));
        let pe = self.page_env();
        on_top!(&mut top, s => s.set_env(pe));
        on_top!(&mut top, s => s.open(now));
        self.leave_requests();
        self.requests_at = self.trail[self.tab].len();
        if let Some(prev) = self.top.take() {
            self.under.push(prev);
        }
        self.slide = None;
        self.form = None;
        // Keep the previous page for Back, never as a visible layer under
        // Requests. Otherwise the guide and the discovery header overlap.
        self.enter_section();
        self.top = Some(top);
        self.pushes += 1;
        self.busy_until = self.busy_until.max(now + 2500.0);
    }

    /// Follow links from a title page or a related page over the current navigation stack.
    fn check_detail_links(&mut self, now: f64) {
        if let Some(Top::Detail(d)) = &mut self.top
            && let Some(tap) = d.take_collection()
        {
            if let Some(w) = self.live.clone() {
                let page = PageScreen::collection_live(
                    self.env,
                    self.cx.clone(),
                    &w,
                    &tap.id,
                    &tap.name,
                    tap.art,
                );
                let prev = self.top.take();
                self.push_live_page(
                    page,
                    &w,
                    Rec::Collection {
                        id: tap.id,
                        name: tap.name,
                        art: tap.art.map(str::to_owned),
                    },
                    now,
                );
                if let Some(prev) = prev {
                    self.under.push(prev);
                }
            }
            return;
        }
        let (tap, tile) = match &mut self.top {
            Some(Top::Detail(d)) => (d.take_person(), d.take_tile()),
            Some(Top::Series(s)) => (s.take_person(), s.take_tile()),
            Some(Top::Page(p)) => (p.take_person(), p.take_tile()),
            // A request row of the "Verwaltung" column opens its title over the profile place.
            Some(Top::Settings(s)) => match s.embedded_page() {
                Some(p) => (p.take_person(), p.take_tile()),
                None => return,
            },
            // An own person or collection of the search's "Auf deinem Server" block.
            None if self.tab == 3 => (self.search.take_person(), self.search.take_tile()),
            _ => return,
        };
        if tap.is_some() && self.live.is_none() {
            // The demo app has no server: the scripted person page opens over the title.
            let prev = self.top.take();
            self.open_page(PageKind::Person, now);
            if let Some(prev) = prev {
                self.under.push(prev);
            }
        } else if let (Some(tap), Some(w)) = (tap, self.live.clone()) {
            let (env, cx) = (self.env, self.cx.clone());
            self.record(Rec::Person(tap.clone()));
            let mut top = Top::Page(Box::new(
                PageScreen::person_live(env, cx, &w, tap).with_images(Rc::clone(&w.hub)),
            ));
            let pe = self.page_env();
            on_top!(&mut top, s => s.set_env(pe));
            on_top!(&mut top, s => s.open(now));
            if let Some(prev) = self.top.take() {
                self.under.push(prev);
            }
            self.top = Some(top);
            self.pushes += 1;
            self.busy_until = self.busy_until.max(now + 2500.0);
        } else if let Some(tile) = tile {
            let prev = self.top.take();
            self.push(Some(tile), now);
            if let Some(prev) = prev {
                self.under.push(prev);
            }
        }
    }

    /// Closes the open player the way the Close button does (stop to the engine, stopped and position to the server)
    /// and hands it back; `None` without a player. The caller drops it once whatever replaces it is under way.
    fn close_open_player(&mut self, now: f64) -> Option<Box<PlayerScreen>> {
        let mut p = self.player.take()?;
        p.window_closing(now);
        // The resume position and the watched state moved.
        crate::desk::note_list_change();
        Some(p)
    }

    /// Whether the Live TV row of the sidebar exists: 0 no, 1 yes, 2 and its page is in front. Asks the server once
    /// per account, off the UI thread.
    fn live_row(&mut self) -> u8 {
        use std::sync::atomic::Ordering;
        let Some(w) = self.live.clone() else {
            return 0;
        };
        let key = w.account.key();
        if self.live_avail.as_ref().is_none_or(|(k, _)| *k != key) {
            self.live_avail = w.core.live_available(&w.account).ok().map(|c| (key, c));
        }
        // The core decides whether the tab exists: the server offers Live TV AND the setting `liveAktiv` is on.
        let available = matches!(&self.live_avail, Some((_, c)) if c.load(Ordering::SeqCst) == 1);
        let settings =
            swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(std::sync::Arc::<
                swiftly_settings::JsonFileStore,
            >::clone(
                &w.core.settings,
            )));
        let inputs = swiftly_vm::app_tabs::with_live_setting(
            swiftly_vm::app_tabs::TabInputs {
                live_available: available,
                wide: true,
                ..Default::default()
            },
            &settings,
        );
        u8::from(
            swiftly_vm::app_tabs::tabs_for(&inputs).contains(&swiftly_vm::app_tabs::AppTab::LiveTv),
        )
    }

    /// Live TV for the signed-in account, built once per account (the engine starts with it).
    fn ensure_live_tv(&mut self) -> Option<Arc<crate::live_tv::LiveTv>> {
        let w = self.live.clone()?;
        // The channels and rights of the account before are not this one's.
        let key = w.account.key();
        if self.shelf_key != key {
            self.shelf_key = key;
            self.live_tv = None;
            self.shelf_opened = false;
            self.search_channels_seen = None;
        }
        if let Some(tv) = &self.live_tv {
            return Some(Arc::clone(tv));
        }
        let result = (|| {
            let engines = crate::live_play::live_engines(&w.core, w.account.server_kind)?;
            let reporter = w.core.live_reporter(&w.account)?;
            // The hidden channels are a per-server setting of the core (`liveVersteckt|<server>`).
            let settings = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                std::sync::Arc::<swiftly_settings::JsonFileStore>::clone(&w.core.settings),
            ));
            let hidden = settings
                .get_for_server(&swiftly_settings::keys::LIVE_VERSTECKT, &w.account.base_url);
            let local = settings.get_for_server(
                &swiftly_settings::keys::LIVE_FAVORITEN_LOKAL,
                &w.account.base_url,
            );
            // The stored group (`liveGruppe|<server>`, empty = all) goes to the core before the first load.
            let group =
                settings.get_for_server(&swiftly_settings::keys::LIVE_GRUPPE, &w.account.base_url);
            let tv = w
                .core
                .live_tv(&w.account, Arc::clone(&engines.0), reporter, local, hidden)?;
            if !group.is_empty() {
                tv.vm()
                    .send_channels(swiftly_vm::channels_vm::ChannelsIntent::Group(
                        group.clone(),
                    ));
                tv.vm()
                    .send_guide(swiftly_vm::guide_vm::GuideIntent::Group(group));
            }
            Ok::<_, String>((engines, Arc::new(tv)))
        })();
        match result {
            Ok((engines, tv)) => {
                self.live_engine = Some(engines);
                self.live_tv = Some(Arc::clone(&tv));
                Some(tv)
            }
            Err(e) => {
                crate::crash::note_error("live tv", &e);
                None
            }
        }
    }

    /// Opens the Live TV player on the signed-in account and tunes `channel` (the first channel of the list when
    /// `None`). `Err` names why it could not start.
    ///
    /// # Errors
    /// Text when there is no signed-in account, or the engine or the server client cannot start.
    pub fn open_live_tv(&mut self, channel: Option<&str>, now: f64) -> Result<(), String> {
        let tv = self.ensure_live_tv().ok_or("Live TV could not start")?;
        let (engine, feed) = self.live_engine.clone().ok_or("no engine")?;
        let w = self.live.clone().ok_or("no account")?;
        w.ask_download_right();
        let convert = *w
            .convert_right
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut screen = PlayerScreen::live_shared(
            self.env,
            self.cx.clone(),
            now,
            Arc::clone(tv.player()),
            engine,
            feed,
            crate::live_play::live_prefs(&w.core.settings, &w.account, convert),
        );
        screen.set_store(Arc::clone(&w.core.settings), now);
        if let Some(hub) = w.together() {
            screen.attach_devices(hub);
        }
        self.player = Some(Box::new(screen));
        self.live_playing = true;
        tv.vm()
            .send_channels(swiftly_vm::channels_vm::ChannelsIntent::Open);
        tv.start_on(channel.map(str::to_owned));
        Ok(())
    }

    fn after_player(&mut self) {
        if let Some((id, since)) = self.player.as_mut().and_then(|p| p.take_stream_fallback())
            && let Some(w) = &self.live
        {
            self.player = None;
            let req = crate::live_play::PlayRequest {
                item_id: id,
                since,
                source_id: None,
            };
            self.last_play = Some(req.clone());
            self.starting = Some(w.core.prepare_play(&w.account, req));
        }
        if self.player.as_ref().is_some_and(|p| p.is_closed()) {
            self.together_ui.receive_cancel();
            // The prompt the finished title earned comes 1.5 s after the player is gone.
            if let Some(n) = self.player.as_mut().and_then(|p| p.take_nudge()) {
                self.queue_nudge(n, self.clock);
            }
            if let Some(p) = self.player.as_mut()
                && let Some(device) = p.taken_to().map(str::to_owned)
            {
                let (title, line) = p.head().clone();
                let line = crate::together_ui::exit_line(&line);
                // Which edge the card leaves by: towards the bigger device, up (`departurePostTop`).
                let own = self
                    .live
                    .as_ref()
                    .map_or_else(|| "Linux".to_owned(), |w| w.core.host().device_name);
                let top = swiftly_playback::handoff_card::departure_post_top(&own, &device);
                self.together_ui.show(crate::together_ui::Mode::Exit {
                    title,
                    line,
                    device,
                    still: p.take_exit_still(),
                    top,
                });
            }
            self.player = None;
            // The resume position and the watched state moved.
            crate::desk::note_list_change();
        }
        // Leaving Live TV (the player closed, here or by the window): the session stops and its stream is closed, so
        // the server's tuner is free again.
        if self.player.is_none()
            && self.live_playing
            && let Some(tv) = &self.live_tv
        {
            self.live_playing = false;
            tv.vm()
                .send_session(swiftly_vm::live_session_vm::LiveIntent::Stop);
        }
    }

    /// A desktop shortcut for the player (Space, arrows, letters); `false` when no player is open or the key is not used.
    pub fn player_key(&mut self, key: PlayerKey, now: f64) -> bool {
        self.busy_until = self.busy_until.max(now + 2500.0);
        // Live TV: the arrows zap (the Apple players' Up and Down), everything else is the player's.
        if let (true, Some(tv), Some(_)) = (self.live_playing, &self.live_tv, &self.player) {
            // The open channel list takes its keys before the arrows zap.
            if self
                .player
                .as_mut()
                .is_some_and(|p| p.channel_key(key, now))
            {
                self.after_player();
                return true;
            }
            // Channel up is `zap(-1)` (the Apple players' Up arrow), down `zap(1)`.
            let delta = match key {
                PlayerKey::Up => -1,
                PlayerKey::Down => 1,
                _ => 0,
            };
            match key {
                PlayerKey::Char(ch) if ch.is_ascii_digit() => {
                    tv.tuned();
                    tv.digit(ch as u8 - b'0');
                    return true;
                }
                PlayerKey::Char('.' | ',') => {
                    tv.separator();
                    return true;
                }
                PlayerKey::Char('l' | 'L') => {
                    if let Some(p) = self.player.as_mut() {
                        p.toggle_channels();
                    }
                    return true;
                }
                _ => {}
            }
            if delta != 0 {
                tv.tuned();
                tv.vm().zap(delta);
                return true;
            }
        }
        let used = self.player.as_mut().is_some_and(|p| p.key(key, now));
        self.after_player();
        used
    }

    /// Downloads and Live TV are pages of their own, not pushed titles: leaving one drops it and brings back the stack of
    /// the area behind it. Live TV was parked in that area instead and came up again on its row (F-282).
    fn leave_page(&mut self) -> bool {
        let page = matches!(self.top, Some(Top::Downloads(_) | Top::Live(_)));
        if page {
            // Opened over the profile it has the page the profile lay over under it, and the profile is gone.
            self.top = (self.parked[self.tab].take()).or_else(|| self.under.pop());
            while matches!(
                self.trail[self.tab].last(),
                Some(Rec::Settings | Rec::Accounts)
            ) {
                self.trail[self.tab].pop();
            }
        }
        page
    }

    /// Where the Downloads page waits that the title in front was opened from (over any number of further pages). A title
    /// of a sidebar bookmark belongs to no section.
    fn downloads_below(&self) -> Option<usize> {
        let title = |t: &Top| match t {
            Top::Detail(_) | Top::Series(_) => true,
            Top::Page(p) => !p.is_root(),
            _ => false,
        };
        if !self.top.as_ref().is_some_and(title) {
            return None;
        }
        let at = self.under.iter().rposition(|t| !title(t))?;
        let page = matches!(&self.under[at], Top::Downloads(d) if !d.is_sheet_only());
        let mark = self.side_mark.iter().any(|(_, _, depth, _)| *depth > at);
        (page && !mark).then_some(at)
    }

    /// The Downloads page comes to the front again and every page opened from it goes. Returns whether there was one.
    fn back_to_downloads(&mut self) -> bool {
        let Some(at) = self.downloads_below() else {
            return false;
        };
        self.under.truncate(at + 1);
        self.top = self.under.pop();
        if let Some(Top::Downloads(d)) = &self.top {
            self.trail[self.tab].truncate(d.opened_at());
        }
        self.slide = None;
        self.form = None;
        true
    }

    /// Leaves every section that lies over the tab, down to the tab's own stack. Returns whether there was one.
    fn leave_sections(&mut self) -> bool {
        let mut left = false;
        while self.leave_requests() || self.leave_page() {
            left = true;
        }
        left
    }

    /// "Anfragen" is a section, not a page of the tab behind it: leaving it drops it with every title opened from it and
    /// brings back what lay below. Without this it was parked in that tab and came up again on its row (F-80).
    fn leave_requests(&mut self) -> bool {
        if !self.requests_in_front() {
            return false;
        }
        let root = |t: &Top| matches!(t, Top::Page(p) if p.is_root());
        if !self.top.as_ref().is_some_and(root)
            && let Some(at) = self.under.iter().rposition(root)
        {
            self.under.truncate(at);
        }
        // A bookmark opened over it goes with it, one that waits under it stays a bookmark.
        let under = self.under.len();
        self.side_mark.retain(|(_, _, depth, _)| *depth <= under);
        self.top = self.under.pop();
        self.trail[self.tab].truncate(self.requests_at);
        self.slide = None;
        self.form = None;
        true
    }

    /// Another section is in front: its content comes in from the next frame on, where it stands (`SectionContent`; with
    /// reduced motion it is simply there). The section left is gone at once, whichever it was.
    fn enter_section(&mut self) {
        self.section = None;
        self.section_due = self.env.idiom == swiftly_ui::Idiom::Desktop && !self.env.reduce_motion;
    }

    /// Whether the content of a section is still coming in (tests).
    pub fn section_running(&self) -> bool {
        self.section_due || self.section.is_some()
    }

    /// Lays the content of the section in front where its arrival has it at `now`; `left` is the start of the content
    /// column in `list`.
    fn place_section(section: Option<f64>, list: &mut DrawList, left: f32, now: f64) {
        let Some(scale) =
            section.and_then(|t| crate::page_recede::section_scale((now - t) / 1000.0))
        else {
            return;
        };
        let stand = crate::page_recede::Stand {
            scale,
            opacity: 1.0,
            anchor: ((left + list.width()) / 2.0, 0.0),
        };
        crate::page_recede::place(list, 0..usize::MAX, left, stand);
    }

    /// Where the window stands now.
    fn here(&self) -> Place {
        Place {
            tab: self.tab,
            pages: self.trail[self.tab].clone(),
        }
    }

    /// A page was opened over the section's stack: the place before it is a step back, forward is gone.
    fn record(&mut self, rec: Rec) {
        if !self.stepping {
            let place = self.here();
            self.history.push(place);
            self.future.clear();
        }
        self.trail[self.tab].push(rec);
    }

    /// A section is left for another one (`Navigator.leave`).
    fn leave_section(&mut self, old: usize) {
        self.cancel_top_search();
        if self.stepping {
            return;
        }
        let pages = self
            .leaving
            .take()
            .unwrap_or_else(|| self.trail[old].clone());
        self.history.push(Place { tab: old, pages });
        self.future.clear();
    }

    /// A page closed by itself or by the back arrow: forward can open it again (`Navigator.wentBack`).
    fn went_back(&mut self, old: Place) {
        let now = self.here();
        if now == old {
            return;
        }
        self.future.push(old);
        while self.history.last() == Some(&now) {
            self.history.pop();
        }
    }

    /// The profile page below an account page goes (a sidebar click or Downloads takes the whole panel away, not just its
    /// top): what lies below it is drawn again.
    fn drop_panels_below(&mut self) {
        while matches!(self.under.last(), Some(Top::Settings(_) | Top::Login(_))) {
            self.under.pop();
            self.trail[self.tab].pop();
        }
    }

    /// Takes the page stack of the section away for another one. The profile does not stay in the section left
    /// (`onChange(of: section)`): it closes, and only history remembers it.
    fn park_current(&mut self) {
        let tab = self.tab;
        self.leaving = Some(self.trail[tab].clone());
        while matches!(self.top, Some(Top::Settings(_) | Top::Login(_))) {
            self.top = self.under.pop();
            self.trail[tab].pop();
            self.panel_closing = false;
        }
        self.parked[tab] = self.top.take();
        self.parked_under[tab] = std::mem::take(&mut self.under);
    }

    /// Brings the stack of the section now in front back.
    fn unpark_current(&mut self) {
        if self.top.is_none() {
            self.top = self.parked[self.tab].take();
            self.under = std::mem::take(&mut self.parked_under[self.tab]);
        }
    }

    /// A click on the section already open: every page of its stack goes, in one motion (`back(in:until: 0)`).
    fn pop_to_root(&mut self, now: f64) -> bool {
        let old = self.here();
        if old.pages.is_empty() || self.top.is_none() {
            return false;
        }
        self.trail[self.tab].clear();
        self.under.clear();
        // The bookmark in front stays marked until it is gone, not one that lay under it.
        if let Some((id, tab, ..)) = self.side_mark.pop() {
            self.side_mark = vec![(id, tab, 0, 0)];
        }
        if !self.stepping {
            self.went_back(old);
        }
        self.silent_pops += 1;
        if let Some(t) = &mut self.top {
            on_top!(t, s => s.back(now));
        }
        true
    }

    /// Opens a recorded page again over what lies now.
    fn reopen(&mut self, rec: &Rec, now: f64) {
        let prev = self.top.take();
        match rec {
            Rec::Title(t) if !t.id.is_empty() => {
                if let Some(w) = &self.live {
                    *w.next_kind.borrow_mut() = t.kind.clone();
                    *w.last_title.borrow_mut() = (t.id.clone(), t.name.clone());
                    *w.next_spec.borrow_mut() = t.spec.clone();
                    *w.seed_tile.borrow_mut() = None;
                }
                self.fresh_season = None;
                self.push_page(
                    t.series,
                    Some((t.id.clone(), t.name.clone())),
                    Some(t.clone()),
                    now,
                );
            }
            Rec::Title(t) => self.push_page(t.series, None, None, now),
            Rec::Genre(name) => match self.live.clone() {
                Some(w) => {
                    let page = PageScreen::genre_live(self.env, self.cx.clone(), &w, name);
                    self.push_live_page(page, &w, Rec::Genre(name.clone()), now);
                }
                None => self.open_page(PageKind::Genre, now),
            },
            Rec::Collection { id, name, art } => match self.live.clone() {
                Some(w) => {
                    let page = PageScreen::collection_live(
                        self.env,
                        self.cx.clone(),
                        &w,
                        id,
                        name,
                        art.as_deref(),
                    );
                    self.push_live_page(page, &w, rec.clone(), now);
                }
                None => self.open_page(PageKind::Collection, now),
            },
            Rec::Playlist { id, name, art } => match self.live.clone() {
                Some(w) => {
                    let page =
                        PageScreen::playlist_live(self.env, self.cx.clone(), &w, id, name, art);
                    self.push_live_page(page, &w, rec.clone(), now);
                }
                None => self.open_page(PageKind::Playlist, now),
            },
            Rec::Person(tap) => match self.live.clone() {
                Some(w) => {
                    let page = PageScreen::person_live(self.env, self.cx.clone(), &w, tap.clone());
                    self.push_live_page(page, &w, rec.clone(), now);
                }
                None => self.open_page(PageKind::Person, now),
            },
            Rec::Demo(kind) => self.open_page(*kind, now),
            Rec::Settings => {
                let screen = self.settings_screen();
                self.show(Top::Settings(Box::new(screen)), now);
            }
            // A step forward to a sign-in page: the desktop goes no further than the profile it was opened from.
            Rec::Accounts
                if self.env.idiom == swiftly_ui::Idiom::Desktop
                    && matches!(prev, Some(Top::Settings(_))) =>
            {
                self.top = prev;
                self.show_accounts(now);
                return;
            }
            Rec::Accounts => self.show_accounts(now),
        }
        if let Some(p) = prev {
            self.under.push(p);
        }
    }

    /// Puts the window where `place` was: another section is switched to (its stack set), the same section closes or
    /// opens pages to get there.
    fn restore(&mut self, place: Place, now: f64) {
        self.stepping = true;
        self.leave_sections();
        if place.tab != self.tab {
            self.park_current();
            self.leaving = None;
            self.slide = None;
            self.form = None;
            front!(self, s => s.set_tab(place.tab));
            self.after_base(now);
            self.unpark_current();
        }
        let have = self.trail[self.tab].clone();
        if have != place.pages {
            let common = have
                .iter()
                .zip(&place.pages)
                .take_while(|(a, b)| a == b)
                .count();
            if common == place.pages.len() && have.len() == common + 1 && self.top.is_some() {
                // One page less: it slides out like any back.
                self.trail[self.tab].pop();
                self.silent_pops += 1;
                if let Some(t) = &mut self.top {
                    on_top!(t, s => s.back(now));
                }
            } else {
                if common < have.len() {
                    // Not a prefix, or several pages less: the stack is set without motion, then the pages open.
                    self.top = None;
                    self.under.clear();
                    self.slide = None;
                    self.form = None;
                    self.trail[self.tab].clear();
                }
                let opened = self.trail[self.tab].len();
                for rec in &place.pages[opened..] {
                    self.reopen(rec, now);
                }
            }
        }
        self.stepping = false;
    }

    /// A keyboard shortcut of the Mac app: switches to a tab (0 Start, 1 Filme, 2 Serien, 3 Suche). Only from a base page
    /// (no title page or player in front). Returns whether it switched.
    pub fn goto_tab(&mut self, n: usize, now: f64) -> bool {
        self.cancel_top_search();
        if n > 4 || self.nobody_signed_in() || self.player.is_some() || self.sheet_modal() {
            return false;
        }
        let from_section = self.leave_to_tab();
        if n == self.tab {
            // The row of the open section: its pages close, down to the root (`sectionSelect`, "as in Finder").
            if !from_section && self.pop_to_root(now) {
                return true;
            }
            if from_section {
                self.enter_section();
            }
            return from_section;
        }
        self.leave_bookmark();
        // Each area keeps its own pushed pages: park these, bring back the ones of the area we go to.
        self.park_current();
        self.slide = None;
        self.form = None;
        front!(self, s => s.set_tab(n));
        self.after_base(now);
        self.leaving = None;
        self.unpark_current();
        true
    }

    /// Whether a page is in front that the profile may open over: not the profile or a sign-in page, and nothing modal is open.
    fn page_can_wait(&self) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop
            && !matches!(self.top, None | Some(Top::Settings(_) | Top::Login(_)))
            && !self.sheet_floats()
            && !self.sheet_modal()
            && !self.covered()
    }

    /// A keyboard shortcut of the Mac app: opens the profile. A page in front waits under it, as with a click on the
    /// profile picture, and Back leads to it. Returns whether it opened.
    pub fn open_settings(&mut self, now: f64) -> bool {
        // "Was ist neu" and the gift are modal: the window would open unseen behind them.
        if self.nobody_signed_in() || self.player.is_some() || self.whats_new.open() {
            return false;
        }
        self.make_way();
        if self.top.is_some() {
            return false;
        }
        let screen = self.settings_screen();
        self.show(Top::Settings(Box::new(screen)), now);
        true
    }

    /// A finger or button goes down. Text fields answer as in every PC app: a click puts the caret there, Shift marks up to
    /// there, a double click takes the word, a triple click everything, a drag marks, and a click beside a field ends the typing.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.text_press = None;
        if self.env.idiom != swiftly_ui::Idiom::Desktop {
            self.press(x, y, now);
            return;
        }
        let mut press = TextPress {
            at: (x, y),
            clicks: self.clicks.press(x, y, now),
            shift: self.shift,
            routed: false,
            placed: false,
            held: true,
            until: now + TEXT_PRESS_MS,
        };
        match self.text_hit(x, y) {
            TextHit::Field { live: true } => {
                self.busy_until = self.busy_until.max(now + 2500.0);
                self.place_text(&mut press);
                self.text_press = Some(press);
            }
            // The field gets the keyboard first; its text is there with the next picture.
            TextHit::Field { live: false } => {
                self.press(x, y, now);
                press.routed = true;
                self.text_press = Some(press);
            }
            TextHit::Button => self.press(x, y, now),
            TextHit::Outside => {
                self.leave_text();
                self.press(x, y, now);
            }
        }
    }

    /// Shift went down or up.
    pub fn set_shift(&mut self, on: bool) {
        self.shift = on;
    }

    /// What of a text field lies at `(x, y)` on the surface in front, in the order [`Suite::press`] asks them. `live`: that
    /// field has the keyboard and its text can be marked.
    fn text_hit(&self, x: f32, y: f32) -> TextHit {
        let live = |hit: TextHit, typing: bool| match hit {
            TextHit::Field { live } => TextHit::Field {
                live: live && typing,
            },
            other => other,
        };
        if self.who_open() {
            return TextHit::Outside;
        }
        if self.report.open() {
            return live(self.report.text_hit(x, y), self.report.wants_text());
        }
        if self.delete.open()
            || self.me.is_open()
            || self.support_up()
            || (self.player.is_none() && self.whats_new.open())
        {
            return TextHit::Outside;
        }
        if self.together_front() {
            return live(
                self.together_ui.text_hit(x, y),
                self.together_ui.wants_text(),
            );
        }
        if self.remote_front()
            || self.player.is_some()
            || self.discord.is_open()
            || self.looks_open()
        {
            return TextHit::Outside;
        }
        if !self.sheet_modal() && !self.has_live_search() && self.top_row_hit(x, y).is_some() {
            return live(self.top_row.text_hit(x, y), self.top_row.field.focused);
        }
        let typing = !self.top_row.field.focused && self.wants_text();
        let (lx, ly) = self.cover_point(x, y);
        let off = self.side();
        let hit = match &self.top {
            Some(Top::Settings(s)) => s.text_hit(lx, ly),
            Some(Top::Login(l)) => l.text_hit(lx, ly),
            Some(Top::Live(p)) => p.text_hit(x - off, y),
            Some(Top::Page(p)) => p.text_hit(x - off, y),
            Some(_) => TextHit::Outside,
            None if self.tab == 3 => self.search.text_hit(x, y),
            None => TextHit::Outside,
        };
        live(hit, typing)
    }

    /// A press beside every field: the page's field gives the keyboard back. The one field of a dialog and of the sign-in
    /// keeps it, there is nothing else to type into.
    fn leave_text(&mut self) {
        if self.covered() || self.player.is_some() || self.top_row.field.focused {
            return;
        }
        match &mut self.top {
            Some(Top::Settings(s)) => s.unfocus(),
            Some(Top::Live(p)) if p.wants_text() => p.unfocus(),
            Some(Top::Page(p)) if p.wants_text() => p.unfocus(),
            Some(_) => {}
            None if self.tab == 3 && self.search.wants_text() => self.search.unfocus(),
            None => {}
        }
    }

    /// The page under the settings window, under "Problem melden" or under the watch-together panel gives the keyboard back:
    /// only the field that takes the letters may look like it.
    fn rest_fields_below(&mut self) {
        let sheet = self.report.open() || self.together_front();
        if !sheet && !self.window_page() {
            return;
        }
        if self.tab == 3 && self.search.wants_text() {
            self.search.unfocus();
        }
        let front = self.top.as_mut().filter(|_| sheet);
        for page in self.under.iter_mut().chain(front) {
            match page {
                Top::Settings(s) if sheet && s.wants_text() => s.unfocus(),
                Top::Live(p) if p.wants_text() => p.unfocus(),
                Top::Page(p) if p.wants_text() => p.unfocus(),
                _ => {}
            }
        }
    }

    /// Puts the caret or the mark where the press asked for it.
    fn place_text(&mut self, press: &mut TextPress) {
        let (x, y) = press.at;
        let ev = match press.clicks {
            1 => self.caret_event(x, y, press.shift),
            2 => self
                .text_point(x, y)
                .and_then(|(tx, ty)| swiftly_ui::field::double_click_at(&self.cx, tx, ty)),
            _ => Some(swiftly_text::TextInputEvent::SelectAll),
        };
        if let Some(ev) = ev {
            let _ = self.text_event(&ev);
        }
        press.placed = true;
    }

    /// A press that gave its field the keyboard: once the text is drawn, the caret goes to the pointer.
    fn settle_text_press(&mut self, now: f64) {
        let Some(mut press) = self.text_press.take() else {
            return;
        };
        if !press.placed {
            if self.text_hit(press.at.0, press.at.1) == (TextHit::Field { live: true }) {
                self.place_text(&mut press);
            } else if now > press.until && !press.held {
                return;
            }
        }
        if press.held || !press.placed {
            self.text_press = Some(press);
        }
    }

    /// The pointer moves with the button down: the mark follows it. Whether the field keeps the move for itself.
    fn drag_text(&mut self, x: f32, y: f32) -> bool {
        let Some(mut press) = self.text_press.filter(|p| p.held) else {
            return false;
        };
        if press.placed && !near((x, y), press.at) {
            // From here on every step counts, however small.
            press.at = (f32::MAX, f32::MAX);
            if let Some(ev) = self.caret_event(x, y, true) {
                let _ = self.text_event(&ev);
            }
            self.text_press = Some(press);
        }
        !press.routed
    }

    /// `(x, y)` in the text area of the field with the keyboard, in the field's own points.
    fn text_point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let ([fx, fy, ..], k) = self.front_field()?;
        Some(((x - fx) * k, (y - fy) * k))
    }

    /// The event that puts the caret at `(x, y)`; `extend` marks up to there.
    fn caret_event(&self, x: f32, y: f32, extend: bool) -> Option<swiftly_text::TextInputEvent> {
        let (tx, ty) = self.text_point(x, y)?;
        let index = swiftly_ui::field::caret_at(&self.cx, tx, ty)?;
        Some(swiftly_text::TextInputEvent::SetCaret { index, extend })
    }

    /// How many points of the covering page in front one window point is.
    fn cover_factor(&self) -> f32 {
        if self.window_page() {
            1.0
        } else {
            crate::desk::BASE_FACTOR
        }
    }

    /// The text area of the field with the keyboard, whichever surface it is on: `[x, y, w, h]` in window points, and
    /// how many of the field's own points one window point is.
    fn front_field(&self) -> Option<([f32; 4], f32)> {
        if !self.wants_text() {
            return None;
        }
        if self.top_row.field.focused {
            return Some((self.top_row.field_area()?, 1.0));
        }
        if self.report.open() {
            return Some((self.report.field_area()?, 1.0));
        }
        if self.together_front() {
            return Some((self.together_ui.field_origin()?, 1.0));
        }
        let beside = |f: [f32; 4]| ([f[0] + self.side(), f[1], f[2], f[3]], 1.0);
        if let Some(Top::Login(l)) = &self.top
            && self.window_cover()
        {
            let f = l.frame_of(swiftly_ui::field::CONTENT_KEY)?;
            return Some((self.cover_bounds(f), self.cover_factor()));
        }
        match &self.top {
            Some(Top::Settings(s)) => {
                Some((self.cover_bounds(s.field_area()?), self.cover_factor()))
            }
            Some(Top::Login(l)) => l.frame_of(swiftly_ui::field::CONTENT_KEY).map(beside),
            Some(Top::Live(p)) => p.field_area().map(beside),
            Some(Top::Page(p)) => p.field_area().map(beside),
            Some(_) => None,
            None => Some((self.search.frame_of(swiftly_ui::field::CONTENT_KEY)?, 1.0)),
        }
    }

    /// What the field with the keyboard shows, and where its letter at byte `at` is in the window (tests).
    #[doc(hidden)]
    pub fn front_field_text(&self, at: usize) -> Option<(String, [f32; 2])> {
        let ([fx, fy, _, fh], k) = self.front_field()?;
        let (text, style) = self.cx.field_text.borrow().clone()?;
        let x = self
            .cx
            .text
            .borrow_mut()
            .layout(&text, &style, None, None, swiftly_text::Align::Start)
            .caret_rect(at, 1.0)
            .x;
        Some((text, [fx + (x + 1.0) / k, fy + fh / 2.0]))
    }

    fn press(&mut self, x: f32, y: f32, now: f64) {
        if !self.report.open() {
            self.report.clicked(x, y);
        }
        if !self.delete.open() {
            self.delete.clicked(x, y);
        }
        if !self.together_ui.open() {
            self.together_ui.clicked(x, y);
        }
        if self.top_row.field.focused && self.top_row_hit(x, y) != Some(crate::desk::TopTap::Search)
        {
            self.cancel_top_search();
        }
        if self.who_open() {
            if let Some(w) = &mut self.who {
                let (x, y) = profile_point(x, y, 0.0);
                w.touch_down(x, y, now);
            }
            self.drain_who(now);
            return;
        }
        if self.report.open() {
            self.report.touch_down(x, y, now);
            return;
        }
        if self.delete.open() {
            self.delete.touch_down(x, y, now);
            return;
        }
        if self.me.is_open() {
            self.me.touch_down(x, y, now);
            return;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            let (x, y) = profile_point(x, y, 0.0);
            if let Some(w) = &mut self.support_page {
                w.touch_down(x, y, now);
            }
            return;
        }
        if self.player.is_none() && self.whats_new.open() {
            let (x, y) = profile_point(x, y, 0.0);
            self.whats_new.touch_down(x, y, now);
            return;
        }
        if self.together_front() {
            self.together_ui.touch_down(x, y, now);
            return;
        }
        if self.remote_front() {
            self.elsewhere.page.touch_down(x, y, now);
            return;
        }
        // A click 60 to 300 ms after Back lands while the page still fades out: the page behind is live at once (the Mac's
        // stack pops on the click), so the fade ends here and the click goes to what is behind.
        if self.player.is_none() && self.top_closing() && x >= self.side() - 0.5 {
            let was_downloads = false;
            self.finish_pop(was_downloads);
        }
        let off = self.side();
        self.busy_until = self.busy_until.max(now + 2500.0);
        if let Some(p) = &mut self.player {
            p.touch_down(x, y, now);
            return;
        }
        if x >= off && self.looks_press(x, y, now) {
            return;
        }
        // The Discord card: its button opens the invitation, the X closes it; a click on the card is its own.
        if self.env.idiom == swiftly_ui::Idiom::Desktop && self.discord.is_open() {
            let (cx, cy) = profile_point(x, y, 0.0);
            match self.discord.click(cx, cy) {
                Some(crate::desk::CardTap::Join) => {
                    crate::effects::post(crate::effects::Effect::OpenUrl(
                        crate::effects::DISCORD_URL.to_owned(),
                    ));
                    self.discord.close();
                }
                Some(crate::desk::CardTap::Close) => self.discord.close(),
                None => {}
            }
            return;
        }
        if self.elsewhere_shown() && self.elsewhere.press(x - off, y, now) {
            return;
        }
        if let Some(tap) = self
            .top_row_hit(x, y)
            // A sheet is modal: a click beside it closes it, whatever lies there.
            .filter(|_| !self.sheet_modal())
            // On the Search page the field under the pointer is the live one: the page takes the click.
            .filter(|t| !(*t == crate::desk::TopTap::Search && self.has_live_search()))
        {
            self.top_row.pressed();
            match tap {
                crate::desk::TopTap::Back => {
                    self.back(now);
                }
                crate::desk::TopTap::Share => self.share_front(),
                crate::desk::TopTap::Search => self.top_row.focus_field(x, y, now),
                crate::desk::TopTap::Profile => {
                    self.me.open(self.top_row.face_place(), self.people());
                }
            }
            return;
        }
        if self.env.idiom == swiftly_ui::Idiom::Desktop
            && !self.first_run()
            && crate::desk::NavArrows::hits(x, y)
        {
            let (back, forward) = self.can_step();
            match self.arrows.click(x, y, now) {
                Some(true) if back => {
                    self.back(now);
                }
                Some(false) if forward => {
                    self.forward(now);
                }
                _ => {}
            }
            return;
        }
        if self.top.is_some() && x < off && self.sheet_modal() {
            // A sheet is modal, as on the Mac: the sidebar beside it does nothing until the sheet is closed.
            return;
        }
        if self.top.is_some() && x < off {
            // The sidebar stays clickable beside a pushed page (the Mac gives it zIndex 1).
            self.side_press = true;
            front!(self, s => s.touch_down(x, y, now));
            self.note_press_tip(x, y);
            return;
        }
        self.list_press = self.on_place_list(x, y);
        if self.list_press {
            if let Some(s) = self.place_beside() {
                s.touch_down(x, y, now);
            }
            return;
        }
        let (lx, ly) = self.cover_point(x, y);
        if let Some(Top::Login(l)) = &mut self.top {
            l.pointer_press(lx, ly, false);
        }
        match &mut self.top {
            Some(Top::Login(l)) => l.touch_down(lx, ly, now),
            Some(Top::Settings(s)) if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                self.profile_press_dy = Some(self.profile_dy);
                s.touch_down(lx, ly, now);
            }
            Some(t) => on_top!(t, s => s.touch_down(x - off, y, now)),
            None => {
                front!(self, s => s.touch_down(x, y, now));
                self.note_press_tip(x, y);
                self.after_base(now);
            }
        }
        self.after_top();
    }

    /// A sidebar click while a page is pushed: another tab brings its own stack, the active tab goes to its root, the
    /// footer opens the settings, Meins opens Merkliste or Downloads.
    fn sidebar_done(&mut self, now: f64) {
        if self.open_bookmark(now) {
            return;
        }
        let cur = self.tab;
        let go = crate::desk::take_go();
        let profile = crate::forms::take_profile();
        // The base screen has already moved its own tab; put it back, the suite decides.
        front!(self, s => s.set_tab(cur));
        // A panel in front: it leaves, and the page behind it (or the one asked for) is already in place.
        if matches!(self.top, Some(Top::Settings(_) | Top::Login(_)))
            && (self.slide.is_some() || self.form.is_some())
            && !self.panel_closing
        {
            use crate::nav_machine::Page;
            let dest = match go {
                Some(crate::desk::Go::Tab(i)) => Some(Some(Page::Tab(i.min(4) as u8))),
                Some(crate::desk::Go::Watchlist) => Some(Some(Page::Tab(4))),
                None if profile => Some(None),
                Some(
                    crate::desk::Go::Offer
                    | crate::desk::Go::Live
                    | crate::desk::Go::Requests
                    | crate::desk::Go::Downloads,
                )
                | None => None,
            };
            if let Some(d) = dest {
                self.close_panel_for(d, now);
                return;
            }
        }
        match go {
            Some(crate::desk::Go::Tab(i)) if i == cur => {
                // The row of the open section: its pages close down to the root.
                if self.leave_to_tab() {
                    self.enter_section();
                } else if !self.pop_to_root(now) {
                    while self.top.is_some() {
                        if !self.back(now) {
                            break;
                        }
                        self.top = None;
                        self.slide = None;
                        self.form = None;
                    }
                }
            }
            Some(crate::desk::Go::Tab(i)) => {
                self.goto_tab(i, now);
            }
            Some(crate::desk::Go::Offer) => self.badge_tapped(),
            Some(crate::desk::Go::Watchlist) => {
                self.goto_tab(4, now);
            }
            Some(crate::desk::Go::Live) => {
                self.run_command("cmd.live_tv", now);
            }
            Some(crate::desk::Go::Requests) => self.open_requests(now),
            Some(crate::desk::Go::Downloads) => {
                self.run_command("cmd.downloads", now);
            }
            None if profile => {
                self.slide = None;
                self.form = None;
                if let Some(t) = self.top.take() {
                    self.under.push(t);
                }
                self.open_settings(now);
            }
            None => {}
        }
    }

    /// The finger moves.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        if self.drag_text(x, y) {
            return;
        }
        self.snow.moved(now);
        if self.who_open() {
            if let Some(w) = &mut self.who {
                let (x, y) = profile_point(x, y, 0.0);
                w.touch_move(x, y, now);
            }
            return;
        }
        if self.report.open() {
            self.report.touch_move(x, y, now);
            return;
        }
        if self.delete.open() {
            self.delete.touch_move(x, y, now);
            return;
        }
        if self.me.is_open() {
            self.me.touch_move(x, y, now);
            return;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            let (x, y) = profile_point(x, y, 0.0);
            if let Some(w) = &mut self.support_page {
                w.touch_move(x, y, now);
            }
            return;
        }
        if self.together_front() {
            self.together_ui.touch_move(x, y, now);
            return;
        }
        if self.remote_front() {
            self.elsewhere.page.touch_move(x, y, now);
            return;
        }
        let off = self.side();
        if self.elsewhere.drag(x - off, y, now) {
            return;
        }
        self.busy_until = self.busy_until.max(now + 2500.0);
        if let Some(p) = &mut self.player {
            p.touch_move(x, y, now);
            if p.take_window_drag() {
                self.win_action = Some(crate::desk::WinAction::MoveWindow);
            }
            return;
        }
        if self.side_press {
            front!(self, s => s.touch_move(x, y, now));
            return;
        }
        if self.list_press {
            if let Some(s) = self.place_beside() {
                s.touch_move(x, y, now);
            }
            return;
        }
        let (lx, ly) = self.cover_point(x, y);
        if let Some(Top::Login(l)) = &mut self.top {
            l.pointer_drag(lx, ly);
        }
        match &mut self.top {
            Some(Top::Login(l)) => l.touch_move(lx, ly, now),
            Some(Top::Settings(s)) if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                s.touch_move(lx, ly, now);
            }
            Some(t) => on_top!(t, s => s.touch_move(x - off, y, now)),
            None => front!(self, s => s.touch_move(x, y, now)),
        }
    }

    /// The finger lifts.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        if let Some(mut press) = self.text_press.take() {
            press.held = false;
            if !press.placed {
                self.text_press = Some(press);
            }
            if !press.routed {
                return;
            }
        }
        if self.top_row.field.focused {
            return;
        }
        if self.who_open() {
            if let Some(w) = &mut self.who {
                let (x, y) = profile_point(x, y, 0.0);
                w.touch_up(x, y, now);
            }
            self.drain_who(now);
            return;
        }
        if self.report.open() {
            self.report.touch_up(x, y, now);
            return;
        }
        if self.delete.open() {
            self.delete.touch_up(x, y, now);
            return;
        }
        if self.me.is_open() {
            self.me.touch_up(x, y, now);
            self.follow_me(now);
            return;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            let (x, y) = profile_point(x, y, 0.0);
            if let Some(w) = &mut self.support_page {
                w.touch_up(x, y, now);
            }
            self.follow_support(now);
            return;
        }
        if self.player.is_none() && self.whats_new.open() {
            let (x, y) = profile_point(x, y, 0.0);
            self.whats_new.touch_up(x, y, now);
            self.pump_gift(now);
            return;
        }
        if self.together_front() {
            self.together_ui.touch_up(x, y, now);
            return;
        }
        if self.remote_front() {
            self.elsewhere.page.touch_up(x, y, now);
            return;
        }
        if let Some(Top::Login(l)) = &mut self.top {
            l.pointer_release();
        }
        let off = self.side();
        if self.elsewhere.release(x - off, y, now) {
            return;
        }
        self.busy_until = self.busy_until.max(now + 2500.0);
        if let Some(p) = &mut self.player {
            p.touch_up(x, y, now);
            self.after_player();
            return;
        }
        if std::mem::take(&mut self.side_press) {
            front!(self, s => s.touch_up(x, y, now));
            self.sidebar_done(now);
            return;
        }
        if std::mem::take(&mut self.list_press) {
            if let Some(s) = self.place_beside() {
                s.touch_up(x, y, now);
            }
            self.after_top();
            return;
        }
        let (lx, ly) = self.cover_point(x, y);
        match &mut self.top {
            Some(Top::Login(l)) => l.touch_up(lx, ly, now),
            Some(Top::Settings(s)) if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                self.profile_press_dy = None;
                s.touch_up(lx, ly, now);
            }
            Some(t) => on_top!(t, s => s.touch_up(x - off, y, now)),
            None => {
                front!(self, s => s.touch_up(x, y, now));
                self.after_base(now);
            }
        }
        self.after_top();
        self.check_play(now);
        self.check_detail_links(now);
        self.check_seerr(now);
        self.pump_fresh_season();
    }

    /// The touch is cancelled.
    pub fn touch_cancel(&mut self, now: f64) {
        self.profile_press_dy = None;
        self.cancel_top_search();
        if let Some(p) = &mut self.player {
            p.touch_cancel(now);
            return;
        }
        if self.elsewhere.cancel(now) {
            return;
        }
        if std::mem::take(&mut self.side_press) {
            front!(self, s => s.touch_cancel(now));
            return;
        }
        match &mut self.top {
            Some(t) => on_top!(t, s => s.touch_cancel(now)),
            None => front!(self, s => s.touch_cancel(now)),
        }
    }

    /// Arrow, Tab, Enter or Esc on the focus engine.
    pub fn nav_key(&mut self, key: NavKey, down: bool, now: f64) -> Outcome {
        // "Wer schaut?" covers the window: Escape leaves it, nothing else reaches the page.
        if self.who_open() {
            if down
                && key == NavKey::Escape
                && let Some(w) = &mut self.who
            {
                w.close();
            }
            return Outcome::None;
        }
        // "Problem melden" is modal over the page and the player: Escape closes it, Return sends (a field with the
        // keyboard gets Return as text input instead).
        if self.report.open() {
            if down {
                match key {
                    NavKey::Escape => self.report.escape(),
                    NavKey::Enter if !self.report.wants_text() => self.report.enter(),
                    _ => {}
                }
            }
            return Outcome::None;
        }
        // "Vom Server löschen" is modal too: Escape closes it (not while the steps run), Return closes a finished one.
        if self.delete.open() {
            if down {
                match key {
                    NavKey::Escape => self.delete.escape(),
                    NavKey::Enter => self.delete.enter(),
                    _ => {}
                }
            }
            return Outcome::None;
        }
        // The menu under the profile picture: arrows, Return and Escape are its own.
        if self.me.is_open() {
            if down {
                self.me.nav_key(key);
                self.follow_me(now);
            }
            return Outcome::None;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            if let Some(w) = self.support_page.as_mut().filter(|_| down) {
                if key == NavKey::Escape {
                    w.close();
                } else {
                    w.key(key, now);
                }
            }
            self.follow_support(now);
            return Outcome::None;
        }
        // "Was ist neu" is modal: Escape and Return close it, nothing else reaches the page.
        if self.player.is_none() && self.whats_new.open() {
            if down && key == NavKey::Escape {
                self.whats_new.close();
            } else if down && key == NavKey::Enter {
                self.whats_new.enter();
            }
            self.pump_gift(now);
            return Outcome::None;
        }
        if self.together_front() {
            if down {
                match key {
                    NavKey::Escape => self.together_ui.escape(),
                    NavKey::Enter => self.together_ui.confirm(),
                    _ => {}
                }
            }
            return Outcome::None;
        }
        if self.remote_front() {
            if down && key == NavKey::Escape {
                self.elsewhere.page.close();
            }
            return Outcome::None;
        }
        self.busy_until = self.busy_until.max(now + 2500.0);
        if let Some(p) = &mut self.player {
            let o = p.nav_key(key, down, now);
            self.after_player();
            return o;
        }
        if self.top_row.field.focused {
            if down && matches!(key, NavKey::Escape | NavKey::Tab | NavKey::ShiftTab) {
                self.cancel_top_search();
            }
            return Outcome::None;
        }
        // Tab in the sign-in form moves the keyboard from field to field (the focus engine only knows the buttons).
        if let Some(Top::Login(l)) = &mut self.top
            && matches!(key, NavKey::Tab | NavKey::ShiftTab)
        {
            if down {
                l.tab_field(matches!(key, NavKey::ShiftTab));
            }
            if l.wants_text() {
                return Outcome::None;
            }
        }
        let out = match &mut self.top {
            Some(t) => on_top!(t, s => s.nav_key(key, down, now)),
            None => {
                let o = front!(self, s => s.nav_key(key, down, now));
                self.after_base(now);
                o
            }
        };
        self.after_top();
        self.check_play(now);
        self.check_detail_links(now);
        self.check_seerr(now);
        self.pump_fresh_season();
        out
    }

    /// Back (Esc, mouse back button): closes a sheet or the keyboard first, then pops the title page.
    pub fn back(&mut self, now: f64) -> bool {
        if self.cancel_top_search() {
            return true;
        }
        if self.who_open() {
            if let Some(w) = &mut self.who {
                w.close();
            }
            return true;
        }
        if self.report.open() {
            self.report.escape();
            return true;
        }
        if self.delete.open() {
            self.delete.escape();
            return true;
        }
        if self.me.is_open() {
            self.me.close();
            return true;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            if let Some(w) = &mut self.support_page {
                w.close();
            }
            return true;
        }
        if self.player.is_none() && self.whats_new.open() {
            self.whats_new.close();
            return true;
        }
        if self.together_front() {
            self.together_ui.escape();
            return true;
        }
        if self.remote_front() {
            self.elsewhere.page.close();
            return true;
        }
        if let Some(p) = &mut self.player {
            p.back(now);
            self.after_player();
            return true;
        }
        if self.discord.is_open() {
            self.discord.close();
            return true;
        }
        if self.looks_open() {
            self.close_looks();
            return true;
        }
        if let Some(t) = &mut self.top {
            return on_top!(t, s => s.back(now));
        }
        if self.tab == 3 && self.search.menu_open() {
            let _ = self.search.nav_key(NavKey::Escape, true, now);
            return true;
        }
        if self.tab == 3 && self.search.wants_text() {
            self.search.unfocus();
            return true;
        }
        if self.tab == 0 && self.home.sheet_open() {
            let _ = self.home.nav_key(NavKey::Escape, true, now);
            return true;
        }
        if self.tab == 1 && self.movies.sheet_open()
            || self.tab == 2 && self.series.sheet_open()
            || self.tab == 4 && self.watch.sheet_open()
        {
            front!(self, s => s.nav_key(NavKey::Escape, true, now));
            return true;
        }
        self.step(true, now)
    }

    /// A step through the window history: back or forward to the place before or after this one, sections and closed
    /// pages included (`Navigator.goBack`, `goForward`).
    fn step(&mut self, back: bool, now: f64) -> bool {
        let here = self.here();
        loop {
            let place = if back {
                self.history.pop()
            } else {
                self.future.pop()
            };
            let Some(place) = place else { return false };
            if place == here {
                continue;
            }
            if back {
                self.future.push(here);
            } else {
                self.history.push(here);
            }
            self.restore(place, now);
            return true;
        }
    }

    /// Runs a command of a Ctrl shortcut. Returns whether it did something.
    pub fn run_command(&mut self, cmd: &str, now: f64) -> bool {
        if self.player.is_some() && cmd != "cmd.quit" {
            return false;
        }
        // The sign-in is the whole app until somebody is signed in: there is no section, profile or list to go to.
        if self.nobody_signed_in() && !matches!(cmd, "cmd.quit" | "cmd.back") {
            return false;
        }
        match cmd {
            // The shortcuts on the rows of an open tile menu (the Mac's `keyboardShortcut`): only while a menu of the list
            // in front is open, otherwise the key goes on.
            "tile.remember" | "tile.watched" if self.top.is_none() => {
                let Some(entry) = crate::tile_menu::shortcut_entry(cmd) else {
                    return false;
                };
                front!(self, s => s.menu_shortcut(&entry))
            }
            "cmd.settings" => self.open_settings(now),
            "cmd.sidebar" => self.toggle_sidebar(now),
            // On the desktop the profile, as "cmd.settings", with "Konto" in front.
            "cmd.profile" if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                if matches!(self.top, Some(Top::Settings(_))) && !self.sheet_modal() {
                    self.show_accounts(now);
                    return true;
                }
                self.open_settings(now)
            }
            "cmd.profile" => {
                self.show_accounts(now);
                true
            }
            "cmd.start" => self.goto_tab(0, now),
            "cmd.movies" => self.goto_tab(1, now),
            "cmd.series" => self.goto_tab(2, now),
            "cmd.search" => {
                // Cmd+F: the search section, field focused, also when it is already open.
                let moved = self.goto_tab(3, now);
                let here = self.tab == 3 && self.top.is_none();
                if here && crate::home::Form::of(self.env.idiom) == crate::home::Form::Desktop {
                    self.search.focus();
                }
                moved || here
            }
            // The shortcuts exist only while the section does (`if model.watchlistShown`, `if model.downloadsAn`).
            "cmd.watchlist" => crate::desk::mine().0 && self.goto_tab(4, now),
            // Live TV: the page of the sidebar (Ctrl+6), only while the server offers it.
            "cmd.live_tv" => {
                if self.live_row() == 0
                    || matches!(self.top, Some(Top::Live(_)))
                    || self.player.is_some()
                    // A sheet is modal; parked with the page it would come back over another one.
                    || self.sheet_modal()
                {
                    return false;
                }
                let Some(tv) = self.ensure_live_tv() else {
                    return false;
                };
                if self.back_to_downloads() {
                    self.leave_page();
                }
                if !matches!(self.top, Some(Top::Settings(_) | Top::Login(_))) {
                    self.parked[self.tab] = self.top.take();
                }
                self.drop_panels_below();
                self.slide = None;
                self.form = None;
                let screen = crate::live_page::LivePage::new(
                    self.env,
                    self.cx.clone(),
                    tv,
                    crate::live_page::Mode::Guide,
                );
                let screen = match &self.hub {
                    Some(h) => screen.with_images(Rc::clone(h)),
                    None => screen,
                };
                self.show(Top::Live(Box::new(screen)), now);
                true
            }
            // The programme grid of the Live TV page.
            "cmd.live_guide" => {
                self.run_command("cmd.live_tv", now);
                if let Some(Top::Live(p)) = &mut self.top {
                    p.set_mode(crate::live_page::Mode::Guide);
                }
                true
            }
            // The Live TV player tuned to the first channel (scripts).
            "cmd.live_play" => self.open_live_tv(None, now).is_ok(),
            "cmd.downloads" => {
                if !crate::desk::mine().1 {
                    return false;
                }
                if matches!(self.top, Some(Top::Downloads(_))) || self.player.is_some() {
                    return false;
                }
                // The row of the open section: its pages close, down to the list.
                if self.back_to_downloads() {
                    self.enter_section();
                    return true;
                }
                // Downloads is a section of its own (`swiftlyMacGo`): the pushed titles of this area wait behind it.
                if !matches!(self.top, Some(Top::Settings(_) | Top::Login(_))) {
                    self.parked[self.tab] = self.top.take();
                }
                self.drop_panels_below();
                self.slide = None;
                self.form = None;
                let screen = self.downloads_page();
                self.show(Top::Downloads(Box::new(screen)), now);
                true
            }
            // The menu key and Shift+F10: the menu of the tile or episode that has the focus; on a title page else the version list.
            "cmd.context" => match &mut self.top {
                Some(Top::Detail(d)) => d.open_menu_at_focus(now) || d.open_versions_at_play(true),
                Some(Top::Series(s)) => s.open_menu_at_focus(now) || s.open_versions_at_play(true),
                Some(Top::Page(s)) => s.open_menu_at_focus(now),
                Some(Top::Downloads(d)) => d.open_menu_at_focus(now),
                None => front!(self, s => s.open_menu_at_focus(now)),
                Some(_) => false,
            },
            // "Fassung wählen…": the title page in front opens the version list of its Play button (Ctrl+Enter). False when no page is in front or it has nothing to choose.
            "cmd.versions" => match &mut self.top {
                Some(Top::Detail(d)) => d.open_versions_at_play(true),
                Some(Top::Series(s)) => s.open_versions_at_play(true),
                _ => false,
            },
            "cmd.back" => self.back(now),
            "cmd.forward" => self.forward(now),
            "cmd.quit" => {
                self.quit = true;
                true
            }
            _ => false,
        }
    }

    /// The window action the last input asked for, left in place.
    pub fn peek_window_action(&self) -> Option<crate::desk::WinAction> {
        self.win_action
    }

    /// The window action the last input asked for since the last call.
    pub fn take_window_action(&mut self) -> Option<crate::desk::WinAction> {
        self.win_action.take()
    }

    /// The window should close.
    pub fn quit_asked(&self) -> bool {
        self.quit
    }

    /// Whether the arrows can go back and forward.
    pub fn can_step(&self) -> (bool, bool) {
        let here = self.here();
        (
            self.top.is_some() || self.history.iter().any(|p| *p != here),
            self.future.iter().any(|p| *p != here),
        )
    }

    /// Forward in the history (mouse forward button, Alt+Right, the arrow).
    pub fn forward(&mut self, now: f64) -> bool {
        self.player.is_none() && self.step(false, now)
    }

    /// The vertical scroll offset of the page in front (tests, measuring).
    pub fn page_offset(&mut self) -> f64 {
        match self.tab {
            0 => self.home.page_offset(),
            _ => 0.0,
        }
    }

    /// Whether the foreground page accepts direct mouse-wheel scrolling.
    pub fn wheel_direct(&self) -> bool {
        if self.remote_front() {
            return false;
        }
        // The player takes the wheel only for its episode strip (the volume wheel is handled before).
        if let Some(p) = &self.player {
            return p.episodes_open();
        }
        match &self.top {
            Some(Top::Settings(settings)) => {
                !settings.sheet_open()
                    && !self.who_open()
                    && !self.report.open()
                    && !self.delete.open()
                    && !self.together_front()
            }
            None | Some(Top::Detail(_) | Top::Series(_) | Top::Page(_)) => !self.me.is_open(),
            Some(Top::Login(_)) => self
                .pointer_at
                .is_some_and(|(x, y)| self.on_place_list(x, y)),
            _ => false,
        }
    }

    /// Pushes a page of `kind` (a person, a playlist, a genre, a collection) over the tabs.
    pub fn open_page(&mut self, kind: PageKind, now: f64) {
        self.record(Rec::Demo(kind));
        let mut top = Top::Page(Box::new(PageScreen::new(
            self.env,
            self.cx.clone(),
            kind,
            Scenario::Ready,
        )));
        {
            let pe = self.page_env();
            on_top!(&mut top, s => s.set_env(pe));
            on_top!(&mut top, s => s.open(now));
        }
        self.top = Some(top);
        self.pushes += 1;
    }

    /// Pushes a live genre, collection or playlist page over the page in front, with its pictures.
    fn push_live_page(&mut self, page: PageScreen, w: &crate::live::Wiring, rec: Rec, now: f64) {
        self.record(rec);
        let mut top = Top::Page(Box::new(page.with_images(Rc::clone(&w.hub))));
        let pe = self.page_env();
        on_top!(&mut top, s => s.set_env(pe));
        on_top!(&mut top, s => s.open(now));
        self.top = Some(top);
        self.pushes += 1;
    }

    /// What the sidebar highlights now (the navigation machine's answer; tests).
    pub fn selected(&self) -> crate::nav_machine::Selected {
        self.nav.selected()
    }

    /// Whether a form page is travelling (tests): the profile's cover on the desktop.
    pub fn sliding(&self) -> bool {
        self.slide.as_ref().is_some_and(Nav::is_animating)
    }

    /// The shift of the page behind a moving page in the last frame, in points (negative: left of its place; tests).
    pub fn below_shift(&self) -> f32 {
        self.last_below_dx
    }

    /// Whether the pushed page is open (not on its way out; tests). A page that is closed must leave with its slide.
    pub fn top_open(&self) -> bool {
        self.top
            .as_ref()
            .is_some_and(|t| on_top!(t, s => s.is_open()))
    }

    /// Which pushed page is in front: "detail", "series", "page" (tests).
    pub fn top_kind(&self) -> Option<&'static str> {
        match &self.top {
            Some(Top::Detail(_)) => Some("detail"),
            Some(Top::Series(_)) => Some("series"),
            Some(Top::Page(_)) => Some("page"),
            _ => None,
        }
    }

    /// Remembers the tooltip the press at `(x, y)` just hid on the page in front.
    fn note_press_tip(&mut self, x: f32, y: f32) {
        self.press_tip = front!(self, s => s.dismissed_tooltip()).map(|t| ((x, y), t));
    }

    /// The pointer moved with no button held: hover, tooltips, cursor and the rail arrows of the page in front.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.pointer_at = Some((x, y));
        self.pointer_last = self.pointer_at;
        if self.who_open() {
            if let Some(w) = &mut self.who {
                let (x, y) = profile_point(x, y, 0.0);
                w.pointer_move(x, y, now);
            }
            return;
        }
        // A click that changed the page (a sidebar row) hid its tooltip: the page in front keeps it hidden while the
        // pointer rests on the same spot (the Mac's help tag comes back only after the pointer left the row).
        match self.press_tip.clone() {
            Some((at, text)) if at == (x, y) => {
                front!(self, s => s.inherit_dismissed_tooltip(Some(text.clone())));
            }
            _ => self.press_tip = None,
        }
        let off = self.side();
        if self.report.open() {
            self.report.pointer_move(x, y, now);
            return;
        }
        if self.delete.open() {
            self.delete.pointer_move(x, y, now);
            return;
        }
        if self.me.is_open() {
            self.me.pointer_move(x, y, now);
            return;
        }
        #[cfg(feature = "share")]
        if self.support_up() {
            let (x, y) = profile_point(x, y, 0.0);
            if let Some(w) = &mut self.support_page {
                w.pointer_move(x, y, now);
            }
            return;
        }
        if self.player.is_none() && self.whats_new.open() {
            let (x, y) = profile_point(x, y, 0.0);
            self.whats_new.pointer_move(x, y, now);
            return;
        }
        if self.player.is_none()
            && let Some(panel) = self.looks.as_mut().filter(|p| p.is_open())
        {
            panel.pointer_move(x - off, y, now);
            return;
        }
        if self.together_front() {
            self.together_ui.pointer_move(x, y, now);
            return;
        }
        if self.player.is_some() {
            return;
        }
        if self.remote_front() {
            self.elsewhere.page.pointer_move(x, y, now);
            return;
        }
        if self.discord.is_open() {
            let (x, y) = profile_point(x, y, 0.0);
            self.discord.pointer_move(x, y, now);
            return;
        }
        if self.elsewhere_shown() && self.elsewhere.hits(x - off, y) {
            front!(self, s => s.pointer_leave(now));
            self.top_pointer_leave(now);
            return;
        }
        if !self.first_run() && crate::desk::NavArrows::hits(x, y) {
            self.arrows.pointer(x, y, now);
        } else {
            self.arrows.leave(now);
        }
        if self
            .top_row_hit(x, y)
            .is_some_and(|tap| tap != crate::desk::TopTap::Search || !self.has_live_search())
        {
            self.top_row.pointer(x, y, now);
            front!(self, s => s.pointer_leave(now));
            self.top_pointer_leave(now);
            return;
        }
        self.top_row.leave(now);
        if self.top.is_some() {
            // The strip beside the pushed page belongs to the base page, the rest to the pushed one. The pointer can jump
            // from one to the other in one move (a fast flick, a touch pad): the page it left never sees another move,
            // so it is told here, or its row stays hovered.
            let in_side = x < off;
            if in_side != self.side_hot {
                self.side_hot = in_side;
                if in_side {
                    self.top_pointer_leave(now);
                } else {
                    front!(self, s => s.pointer_leave(now));
                }
            }
            if in_side {
                front!(self, s => s.pointer_move(x, y, now));
                return;
            }
        } else {
            // Nothing is pushed: the base page has the pointer. When a page (the profile sheet covers the whole window, so
            // there is no strip) is pushed over it later, the first move into that page tells the base page it left.
            self.side_hot = true;
        }
        let on_list = self.on_place_list(x, y);
        if std::mem::replace(&mut self.list_hot, on_list) != on_list {
            if on_list {
                self.top_pointer_leave(now);
            } else if let Some(s) = self.place_beside() {
                s.pointer_leave(now);
            }
        }
        if on_list {
            if let Some(s) = self.place_beside() {
                s.pointer_move(x, y, now);
            }
            return;
        }
        let (lx, ly) = self.cover_point(x, y);
        match &mut self.top {
            None => front!(self, s => s.pointer_move(x, y, now)),
            Some(Top::Detail(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Series(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Page(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Settings(s)) if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                s.pointer_move(lx, ly, now)
            }
            Some(Top::Settings(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Downloads(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Live(s)) => s.pointer_move(x - off, y, now),
            Some(Top::Login(s)) => s.pointer_move(lx, ly, now),
        }
    }

    /// The pointer left the window.
    pub fn pointer_leave(&mut self, now: f64) {
        self.pointer_at = None;
        self.arrows.leave(now);
        self.top_row.leave(now);
        if self.who_open() {
            if let Some(w) = &mut self.who {
                w.pointer_leave(now);
            }
            return;
        }
        if self.player.is_some() {
            return;
        }
        if self.remote_front() {
            self.elsewhere.page.pointer_leave(now);
            return;
        }
        self.discord.pointer_leave(now);
        if self.top.is_some() {
            // The pointer may have been over the base page beside the pushed one (the sidebar strip).
            front!(self, s => s.pointer_leave(now));
        }
        self.side_hot = false;
        if std::mem::take(&mut self.list_hot)
            && let Some(s) = self.place_beside()
        {
            s.pointer_leave(now);
        }
        match &mut self.top {
            None => front!(self, s => s.pointer_leave(now)),
            Some(_) => self.top_pointer_leave(now),
        }
    }

    /// The pushed page is told the pointer is not on it.
    fn top_pointer_leave(&mut self, now: f64) {
        match &mut self.top {
            None => {}
            Some(Top::Detail(s)) => s.pointer_leave(now),
            Some(Top::Series(s)) => s.pointer_leave(now),
            Some(Top::Page(s)) => s.pointer_leave(now),
            Some(Top::Settings(s)) => s.pointer_leave(now),
            Some(Top::Downloads(s)) => s.pointer_leave(now),
            Some(Top::Live(s)) => s.pointer_leave(now),
            Some(Top::Login(s)) => s.pointer_leave(now),
        }
    }

    /// The cursor the page in front asks for.
    pub fn cursor(&mut self) -> swiftly_ui::Cursor {
        if self.player.is_some() {
            return swiftly_ui::Cursor::Arrow;
        }
        match &mut self.top {
            None => front!(self, s => s.cursor()),
            Some(Top::Detail(s)) => s.cursor(),
            Some(Top::Series(s)) => s.cursor(),
            Some(Top::Page(s)) => s.cursor(),
            Some(Top::Settings(s)) => s.cursor(),
            Some(_) => swiftly_ui::Cursor::Arrow,
        }
    }

    /// The tooltip the base page in front has earned at `now` (tests).
    #[doc(hidden)]
    pub fn base_tooltip(&mut self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        front!(self, s => s.visible_tooltip(now))
    }

    /// How much of the surface of the Start page's node `key` shows (tests: is a sidebar row under the pointer).
    #[doc(hidden)]
    pub fn home_highlight(&self, key: &str) -> f32 {
        self.home.highlight_of(key)
    }

    /// The tooltip of the window's history arrows at `now` (tests).
    #[doc(hidden)]
    pub fn arrows_tooltip(&self, now: f64) -> Option<String> {
        self.arrows.tooltip(now).map(|(t, _)| t)
    }

    /// The tooltip to draw over the page in front (the pushed pages draw their own through `Ui::frame`).
    pub fn tooltip(&mut self, now: f64) -> Option<(String, swiftly_layout::Rect)> {
        match &mut self.top {
            Some(Top::Detail(s)) => s.visible_tooltip(now),
            Some(Top::Series(s)) => s.visible_tooltip(now),
            Some(Top::Page(s)) => s.visible_tooltip(now),
            _ => None,
        }
    }

    /// A right click: the context menu of a tile or button under the pointer.
    pub fn secondary_click(&mut self, x: f32, y: f32, now: f64) -> bool {
        let off = self.side();
        if let Some(p) = &mut self.player {
            return p.secondary_click(x, y, now);
        }
        if self.remote_front() {
            return false;
        }
        self.busy_until = self.busy_until.max(now + 2500.0);
        let (lx, ly) = self.cover_point(x, y);
        match &mut self.top {
            None => front!(self, s => s.secondary_click(x, y, now)),
            Some(Top::Detail(s)) => s.secondary_click(x - off, y, now),
            Some(Top::Series(s)) => s.secondary_click(x - off, y, now),
            Some(Top::Downloads(s)) => s.secondary_click(x - off, y, now),
            Some(Top::Page(s)) => s.secondary_click(x - off, y, now),
            Some(Top::Live(s)) => s.secondary_click(x - off, y, now),
            // Only the desktop has one there.
            Some(Top::Settings(s)) => s.secondary_click(lx, ly, now),
            Some(_) => false,
        }
    }

    /// A wheel notch on the page in front.
    pub fn wheel_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, now: f64) -> bool {
        #[cfg(feature = "share")]
        if self.support_up() {
            let (x, y) = profile_point(x, y, 0.0);
            if let Some(w) = &mut self.support_page {
                w.wheel_scroll(x, y, dx, dy, now);
            }
            return true;
        }
        let off = self.side();
        if !self.wheel_direct() {
            return false;
        }
        if let Some(p) = &mut self.player {
            return p.wheel_scroll(x, y, dx, dy, now);
        }
        self.snow.moved(now);
        let (lx, ly) = self.cover_point(x, y);
        if self.on_place_list(x, y) {
            return self
                .place_beside()
                .is_some_and(|s| s.wheel_scroll(x, y, dx, dy, now));
        }
        match &mut self.top {
            None => front!(self, s => s.wheel_scroll(x, y, dx, dy, now)),
            Some(Top::Detail(s)) => s.wheel_scroll(x - off, y, dx, dy, now),
            Some(Top::Series(s)) => s.wheel_scroll(x - off, y, dx, dy, now),
            Some(Top::Page(s)) => s.wheel_scroll(x - off, y, dx, dy, now),
            Some(Top::Settings(s)) if self.env.idiom == swiftly_ui::Idiom::Desktop => {
                s.wheel_scroll(lx, ly, dx, dy, now)
            }
            Some(Top::Settings(s)) => s.wheel_scroll(x - off, y, dx, dy, now),
            Some(Top::Live(s)) => s.wheel_scroll(x - off, y, dx, dy, now),
            Some(_) => false,
        }
    }

    /// Home, End, Page up and down on the page in front.
    pub fn scroll_key(&mut self, key: swiftly_ui::shortcuts::ScrollKey, now: f64) -> bool {
        if self.top.is_some() || self.player.is_some() || !self.wheel_direct() {
            return false;
        }
        self.snow.moved(now);
        front!(self, s => s.scroll_key(key, now))
    }

    /// Catalyst PadTopSearch: root pages edit locally until there is committed text.
    fn has_live_search(&self) -> bool {
        self.tab == 3 && self.top.is_none()
    }

    pub(crate) fn cancel_top_search(&mut self) -> bool {
        if !self.top_row.field.focused {
            return false;
        }
        let _ = self.top_row.take_field();
        true
    }

    fn edit_top_search(&mut self, ev: &swiftly_text::TextInputEvent) {
        self.search
            .edit_top(&mut self.top_row.field, ev, self.clock);
        // Preedit lives in display(), while text() contains only committed input.
        if self.top_row.field.editor.text().is_empty() {
            return;
        }
        let field = self.top_row.take_field();
        // A fresh query must not disappear behind an old result's detail page.
        let _ = self.goto_tab(3, self.clock);
        if self.tab == 3 {
            if self.top.is_some() {
                self.under.clear();
                self.trail[3].clear();
                self.finish_pop(false);
            }
            self.search.accept_top(field);
        }
    }

    /// Whether a focused text field takes typed text. The player has none: its keys (Space, arrows, letters) go to the
    /// window rules, so only a real field in front (search, settings, sign-in, a Together code) may swallow keys.
    pub fn wants_text(&self) -> bool {
        if self.top_row.field.focused {
            return true;
        }
        if self.report.wants_text() {
            return true;
        }
        if self.together_ui.wants_text() && self.together_front() {
            return true;
        }
        if self.player.is_some() {
            return false;
        }
        match &self.top {
            Some(Top::Settings(s)) => s.wants_text(),
            Some(Top::Login(l)) => l.wants_text(),
            Some(Top::Page(p)) => p.wants_text(),
            Some(Top::Live(p)) => p.wants_text(),
            Some(_) => false,
            None => self.tab == 3 && self.search.wants_text(),
        }
    }

    /// What the input method needs for the screen in front: open only over a text field, a password purpose on a
    /// password field, and the caret's rectangle in window points.
    pub fn ime_state(&self) -> crate::ime::ImeState {
        if self.top_row.field.focused {
            return self.top_row.ime_state(self.clock);
        }
        if self.report.open() {
            return crate::ime::ImeState {
                allowed: self.report.wants_text(),
                password: false,
                area: None,
            };
        }
        if self.player.is_some() {
            return crate::ime::ImeState::default();
        }
        match &self.top {
            Some(Top::Settings(s)) if self.desktop_profile_cover() => {
                let mut ime = s.ime_state();
                ime.area = ime.area.map(|b| self.cover_bounds(b));
                ime
            }
            Some(Top::Settings(s)) => s.ime_state(),
            Some(Top::Login(l)) => {
                let mut ime = l.ime_state();
                if self.window_cover() {
                    ime.area = ime.area.map(|b| self.cover_bounds(b));
                }
                ime
            }
            Some(Top::Page(p)) => p.ime_state(),
            Some(Top::Live(p)) => p.ime_state(),
            Some(_) => crate::ime::ImeState::default(),
            None if self.tab == 3 => self.search.ime_state(),
            None => crate::ime::ImeState::default(),
        }
    }

    /// Typed text for the search field.
    pub fn type_text(&mut self, s: &str) {
        if self.top_row.field.focused {
            self.edit_top_search(&swiftly_text::TextInputEvent::Text(s.to_owned()));
            return;
        }
        if self.report.open() {
            let _ = self
                .report
                .text_event(&swiftly_text::TextInputEvent::Text(s.to_owned()));
            return;
        }
        if let Some(p) = &mut self.player {
            p.type_text(s, self.clock);
            return;
        }
        if !self.wants_text() {
            return;
        }
        if self.together_ui.wants_text() {
            self.together_ui.type_text(s);
            return;
        }
        if let Some(Top::Settings(st)) = &mut self.top {
            st.type_text(s);
        } else if let Some(Top::Login(l)) = &mut self.top {
            l.type_text(s);
        } else if let Some(Top::Live(p)) = &mut self.top {
            let _ = p.text_event(&swiftly_text::TextInputEvent::Text(s.to_owned()));
        } else if let Some(Top::Page(p)) = &mut self.top {
            let _ = p.text_event(&swiftly_text::TextInputEvent::Text(s.to_owned()));
        } else {
            self.search.type_text(s);
        }
    }

    /// A full text-input event (composition, caret keys, clipboard, undo) for the field in front. The login form only
    /// takes typed text, Backspace and Return. Returns whether the field used it.
    pub fn text_event(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        if self.top_row.field.focused {
            self.edit_top_search(ev);
            return true;
        }
        if self.report.open() {
            return self.report.text_event(ev);
        }
        if (self.player.is_some() && !self.together_front()) || !self.wants_text() {
            return false;
        }
        if self.together_ui.wants_text() {
            return self.together_ui.text_event(ev);
        }
        if let Some(Top::Settings(st)) = &mut self.top {
            return st.edit(ev);
        }
        if let Some(Top::Login(l)) = &mut self.top {
            return l.edit(ev);
        }
        if let Some(Top::Live(p)) = &mut self.top {
            return p.text_event(ev);
        }
        if let Some(Top::Page(p)) = &mut self.top {
            return p.text_event(ev);
        }
        let _ = self.search.text_event(ev);
        true
    }

    /// Whether something of its own lies over the page in front: a dialog, a card, a panel or another device's player.
    fn covered(&self) -> bool {
        self.who_open()
            || self.report.open()
            || self.delete.open()
            || self.me.is_open()
            || self.whats_new.open()
            || self.support_up()
            || self.together_ui.open()
            || self.remote_front()
            || self.discord.is_open()
            || self.looks_open()
    }

    /// Copy and "select all" for the marked text of the page in front (a server log file). Never while a field has the
    /// keyboard, a player runs or something lies over the page. Returns whether the page used it.
    pub fn page_text_event(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        if self.wants_text() || self.player.is_some() || self.covered() {
            return false;
        }
        match &mut self.top {
            Some(Top::Settings(s)) => s.page_text_event(ev),
            _ => false,
        }
    }

    /// Backspace in the search field.
    pub fn backspace(&mut self) {
        if self.top_row.field.focused {
            self.edit_top_search(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Backspace,
                swiftly_text::Mods::NONE,
            ));
            return;
        }
        if self.report.open() {
            let _ = self.report.text_event(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Backspace,
                swiftly_text::Mods::NONE,
            ));
            return;
        }
        if (self.player.is_some() && !self.together_front()) || !self.wants_text() {
            return;
        }
        if self.together_ui.wants_text() {
            self.together_ui.backspace();
            return;
        }
        if let Some(Top::Settings(st)) = &mut self.top {
            st.backspace();
        } else if let Some(Top::Login(l)) = &mut self.top {
            l.backspace();
        } else if let Some(Top::Live(p)) = &mut self.top {
            let _ = p.text_event(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Backspace,
                swiftly_text::Mods::NONE,
            ));
        } else if let Some(Top::Page(p)) = &mut self.top {
            let _ = p.text_event(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Backspace,
                swiftly_text::Mods::NONE,
            ));
        } else {
            self.search.backspace();
        }
    }

    /// Return in the search field.
    pub fn submit(&mut self) {
        if self.top_row.field.focused {
            self.edit_top_search(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Enter,
                swiftly_text::Mods::NONE,
            ));
            return;
        }
        if self.report.open() {
            self.report.enter();
            return;
        }
        if self.delete.open() {
            self.delete.enter();
            return;
        }
        if (self.player.is_some() && !self.together_front()) || !self.wants_text() {
            return;
        }
        if self.together_ui.wants_text() {
            self.together_ui.confirm();
            return;
        }
        if let Some(Top::Settings(st)) = &mut self.top {
            st.submit();
        } else if let Some(Top::Login(l)) = &mut self.top {
            l.submit();
        } else if let Some(Top::Page(p)) = &mut self.top {
            let _ = p.text_event(&swiftly_text::TextInputEvent::Key(
                swiftly_text::EditKey::Enter,
                swiftly_text::Mods::NONE,
            ));
        } else {
            self.search.submit();
        }
    }

    /// One frame at `now` ms. Returns the quads and whether another frame is wanted.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.settle_text_press(now);
        if self.top_row.field.focused
            && (!self.top_row_shown()
                || self.sheet_modal()
                || self.together_front()
                || self.report.open()
                || self.delete.open()
                || self.whats_new.open()
                || self.support_up()
                || self.looks_open())
        {
            self.cancel_top_search();
        }
        self.rest_fields_below();
        self.sync_sidebar(now);
        self.sync_live_shelf(now);
        self.sync_search_channels(now);
        // While Downloads is the page in front its own row is the active one, no tab row.
        self.resync_nav();
        let sel = self.nav.selected();
        crate::desk::set_downloads_front(
            sel == crate::nav_machine::Selected::Downloads && self.player.is_none(),
        );
        // The profile cover lies over the page that stays selected behind it (Start keeps its filled row while the profile
        // slides in and out): the profile row lights only for a panel that sits beside the sidebar.
        crate::desk::set_settings_front(
            sel == crate::nav_machine::Selected::Settings
                && self.player.is_none()
                && !self.window_cover(),
        );
        crate::desk::set_requests_front(self.requests_in_front());
        crate::tile_menu::pump_writes();
        let t = crate::stats::span("suite frame: pump_support");
        self.pump_support(now);
        drop(t);
        let t = crate::stats::span("suite frame: frame_inner");
        let (mut list, mut more) = self.frame_inner(now);
        drop(t);
        more |= self.frame_phase(&mut list, now);
        more |= self.frame_stage(&mut list, now);
        more |= self.frame_recede(&mut list, now);
        let _t = crate::stats::span("suite frame: frame_report");
        more |= self.frame_report(&mut list, now);
        if crate::load_sheets::report_failed_starts(now) {
            // The answer comes between input events.
            self.busy_until = self.busy_until.max(now + 500.0);
        }
        if let Some(tv) = &self.live_tv {
            tv.tell_answers();
        }
        // What a page posted while it ran (a play that cannot start) shows in the strip, on the next frame.
        let posted = crate::desk::take_hints();
        let more = more || !posted.is_empty();
        for text in &posted {
            self.show_hint(text, now);
        }
        // The real app waits for the network: view models and pictures arrive between input events, so it keeps asking.
        // Not while a title plays: the player says what it needs (a film must not redraw the interface at the video's rate).
        let waiting = (self.live.is_some()
            && (self.player.is_none() && now < self.busy_until
                || self.starting.is_some()
                || self.season_read.is_some()
                || self.film_read.is_some()))
            || matches!(&self.top, Some(Top::Login(l)) if l.pending());
        (list, more || waiting)
    }

    /// Fades the window of the phase that was left out over the new one. True while it runs.
    fn frame_phase(&mut self, list: &mut DrawList, now: f64) -> bool {
        let Some((old, since)) = &mut self.phase else {
            return false;
        };
        let t = (now - *since.get_or_insert(now)).max(0.0) / 1000.0;
        let id = if self.env.reduce_motion {
            Id::Reduced
        } else {
            Id::Change
        };
        let curve = id.curve();
        if t >= curve.settle_seconds() {
            self.phase = None;
            return false;
        }
        let mut over = old.clone();
        over.fade((1.0 - curve.progress(t)).clamp(0.0, 1.0) as f32);
        over.rebase_scale(list.scale());
        list.append_shifted(&over, 0.0);
        true
    }

    /// The player fades over the page and the page's content steps back under it (`PlayerRecede`). Returns whether another
    /// frame is wanted.
    fn frame_recede(&mut self, list: &mut DrawList, now: f64) -> bool {
        if self.env.idiom != swiftly_ui::Idiom::Desktop {
            return false;
        }
        let drawn = crate::player_recede::Drawn {
            player: self.drew_player,
            page: self.page_quads.clone(),
            left: self.side(),
            // The card from another device zooms into the player itself.
            at_once: self.together_ui.receiving(),
        };
        self.recede
            .compose(list, &drawn, now, self.env.reduce_motion);
        if self.recede.leaving() {
            // The last picture stays under the interface until the player has faded.
            self.cx.video.borrow_mut().alive = true;
        }
        // The player opened or closed while this frame was built: the next one shows it.
        self.recede.moving() || self.drew_player != self.player.is_some()
    }

    /// "Problem melden": keeps the Seerr desk the rule and the send run on, tells the screens whether the account may
    /// report (`desk::report_offered`), starts a requested report (the place is read on the network runtime) and draws
    /// the sheet over the page or the player. Returns whether another frame is wanted.
    fn frame_report(&mut self, list: &mut DrawList, now: f64) -> bool {
        let Some(w) = self.live.clone() else {
            crate::desk::set_report_offered(false);
            crate::desk::set_delete_offered(false);
            return false;
        };
        if now - self.report_checked >= 2000.0 {
            self.report_checked = now;
            let access = w.core.seerr_access();
            // Signed out, or another Seerr for the same account: the old one's rights say nothing about the new one.
            if self.report_desk.as_ref().map(|d| d.access()) != access.as_ref() {
                self.report_desk = None;
            }
            if self.report_desk.is_none()
                && let Some(access) = access
            {
                let desk = crate::seerr_desk::Desk::over(&w.core, access);
                // The hub reads who the account is and what it may do once; the entries appear when it is in.
                let hub = Arc::clone(desk.hub());
                desk.run(async move {
                    hub.ensure().await;
                    hub.ask_deletes().await;
                });
                self.report_desk = Some(desk.with_account(w.account.clone()));
            }
        }
        let menu = self
            .report_desk
            .as_ref()
            .map(|d| d.hub().title_menu())
            .unwrap_or_default();
        let has = |k| menu.iter().any(|e| e.kind == k);
        let offered = has(swiftly_vm::TitleMenuKind::ReportProblem);
        crate::desk::set_report_offered(offered);
        // "Vom Server löschen": the core's rule (`SeerrHub::may_delete`).
        let delete_offered = has(swiftly_vm::TitleMenuKind::DeleteFromServer);
        crate::desk::set_delete_offered(delete_offered);
        // "Gemeinsam schauen" from the player's menu: the create panel opens over the player (the Mac's `createFor`).
        let may_create = self
            .live
            .as_ref()
            .and_then(|l| l.together())
            .is_some_and(|h| h.may_create() && !h.in_group());
        crate::desk::set_together_offered(may_create);
        for (id, line) in crate::desk::take_together_requests() {
            if may_create {
                self.together_ui
                    .show(crate::together_ui::Mode::Create { title_id: id, line });
            }
        }
        // "Server wechseln" of an offline page: the accounts (Catalyst asks "Von \u{2026} abmelden?"; they hold the sign-out too).
        if crate::desk::take_switch_server() {
            self.show_accounts(now);
        }
        for (id, seconds) in crate::desk::take_report_requests() {
            if let (true, Some(desk)) = (offered, &self.report_desk) {
                self.report.begin(desk, &w.core, &w.account, &id, seconds);
            }
        }
        for (id, back) in crate::desk::take_delete_requests() {
            if let (true, Some(desk)) = (delete_offered, &self.report_desk) {
                self.delete.begin(desk, &w.core, &w.account, &id, back);
            }
        }
        self.report.poll(now);
        self.delete.poll(now);
        for text in self.delete.take_notes() {
            crate::desk::post_hint(text);
        }
        let waiting = self.report_desk.as_ref().is_some_and(|d| d.busy());
        let mut more = waiting;
        if self.report.open() {
            let (sheet, wants) = self.report.frame(now);
            list.append_shifted(&sheet, 0.0);
            more |= wants;
        } else {
            more |= self.report.opening();
        }
        if self.delete.open() {
            let (sheet, wants) = self.delete.frame(now);
            list.append_shifted(&sheet, 0.0);
            more |= wants;
        } else {
            more |= self.delete.opening();
        }
        if self.player.is_none() {
            let (menu, wants) = self.me.frame(now);
            list.append_shifted(&menu, 0.0);
            more |= wants;
        } else if self.me.is_open() {
            self.me.close();
        }
        // The title is gone from the server and its sheet was closed: the page behind goes back (the Mac's `finished`).
        if self.delete.take_went() {
            self.back(now);
            more = true;
        }
        more
    }

    /// Feeds the watch time while the player is open and lets "Was ist neu" have its turn.
    fn pump_support(&mut self, now: f64) {
        let Some(w) = self.live.clone() else { return };
        let wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        if self.support.is_none() {
            #[cfg(feature = "share")]
            {
                crate::share_link::check_at_start(&w.core);
                crate::share_give::renew_at_start(&w.core);
            }
            // The looks follow the stored status by themselves (`sync_home_settings`).
            #[cfg(feature = "supporter-key")]
            {
                let _ended = crate::support_key::keep_fresh(&w.core);
                #[cfg(feature = "share")]
                {
                    self.key_ended = _ended;
                }
            }
            self.support = Some((
                crate::support_card::SupportCard::new(Arc::clone(&w.core.settings), wall),
                false,
            ));
        }
        // The key ended, but this device may have a support by connecting as well: that one counts again.
        #[cfg(feature = "share")]
        if self
            .key_ended
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            crate::share_link::check_at_start(&w.core);
        }
        let open = self.player.is_some();
        let playing = open && self.now_playing().is_some_and(|n| n.playing);
        self.pump_whats_new(now);
        let Some((card, was_open)) = self.support.as_mut() else {
            return;
        };
        if open {
            card.feed(playing, wall);
        } else if *was_open {
            card.stopped(wall);
        }
        *was_open = open;
    }

    /// "Was ist neu" and the gift offer (`GiftFlow.evaluate`): after Start has its rails and stood quiet for
    /// [`WHATS_NEW_QUIET_MS`], on Start itself, and never with a player, another sheet or the Discord card in
    /// view (one big ask a session). The core decides what comes (`gift_flow::evaluate`). `SWIFTLY_WHATSNEW_VERSION`
    /// stands in for the app version and `SWIFTLY_LOOK_DATE` (unix seconds) for the date of the season windows (the proof
    /// runs, like the Mac's `-lookDate`).
    fn pump_whats_new(&mut self, now: f64) {
        self.pump_gift(now);
        if self.whats_new_done || self.whats_new.open() || self.gift.presented() {
            return;
        }
        let blocked = self.player.is_some()
            || self.top.is_some()
            // Nobody is chosen yet; Start is loaded behind the cover. Nothing is noted as seen until the cover is gone.
            || self.who.is_some()
            || self.tab != 0
            || self.together_ui.open()
            || self.me.is_open()
            || self.discord.is_open()
            || self.nudge.is_some()
            || self.looks_open()
            // A click into the search field leaves the tab on Start until something is typed: the sheet would take the
            // field's focus and swallow the words.
            || self.top_row.field.focused
            || !self.home.loaded();
        if blocked {
            self.whats_new_since = None;
            return;
        }
        let since = *self.whats_new_since.get_or_insert(now);
        if now - since < WHATS_NEW_QUIET_MS {
            return;
        }
        self.whats_new_done = true;
        let version = whats_new_version();
        let Some((card, _)) = &self.support else {
            return;
        };
        let (eval, entry) = card.gift_evaluate(
            &version,
            crate::looks_panel::now_seconds(),
            (now - since) / 1000.0,
            false,
            &self.gift,
        );
        self.gift.apply(&eval);
        match eval.outcome {
            GiftOutcome::WhatsNew { gift } => {
                if let Some(entry) = entry {
                    let language = swiftly_l10n::current_locale().language().to_owned();
                    self.whats_new.show(&entry, &language, gift);
                }
            }
            GiftOutcome::Offer(look) => self.whats_new.show_offer(look),
            GiftOutcome::Nothing => {}
        }
    }

    /// Whether the support page is up: it takes every click and key.
    #[cfg(feature = "share")]
    fn support_up(&self) -> bool {
        self.player.is_none() && self.support_page.as_ref().is_some_and(|w| w.is_open())
    }

    /// Without the switch there is nothing to open.
    #[cfg(not(feature = "share"))]
    const fn support_up(&self) -> bool {
        false
    }

    /// Whether the support page draws on by itself.
    #[cfg(feature = "share")]
    fn support_moves(&self) -> bool {
        self.player.is_none() && self.support_page.as_ref().is_some_and(|w| w.wants_frame())
    }

    /// Without the switch there is nothing that moves.
    #[cfg(not(feature = "share"))]
    const fn support_moves(&self) -> bool {
        false
    }

    /// Opens the support page over whatever is there.
    #[cfg(feature = "share")]
    fn open_support_page(&mut self, now: f64) {
        let Some(core) = self.core.clone() else {
            self.open_key_page(now);
            return;
        };
        let (env, cx) = (Self::profile_env(self.env), self.cx.clone());
        let name = core.account_name().unwrap_or_default();
        let page = self.support_page.get_or_insert_with(|| {
            crate::share_window::SupportWindow::new(env, cx, Arc::clone(&core.settings))
        });
        page.open(
            Box::new(crate::share_link::LiveConnect::new(Arc::clone(&core))),
            &name,
            now,
            crate::looks_panel::now_seconds(),
        );
    }

    /// Without sharing the way to the looks is the key.
    #[cfg(not(feature = "share"))]
    fn open_support_page(&mut self, now: f64) {
        self.open_key_page(now);
    }

    /// The page with the key field, in the settings window; back leads to "Konto".
    fn open_key_page(&mut self, now: f64) {
        if !matches!(self.top, Some(Top::Settings(_))) {
            let _ = self.open_settings(now);
        }
        if let Some(Top::Settings(s)) = &mut self.top {
            s.open_support();
        }
    }

    /// The hint on Start: when it is due it comes (`SupportPresentation.ask`: a minute after the start, never with a player
    /// or a page above Start), a press on it opens the page, and the support puts it away.
    #[cfg(feature = "share")]
    fn pump_ask(&mut self, now: f64) {
        let since = *self.up_since.get_or_insert(now);
        if self.home.take_ask() {
            self.open_support_page(now);
        }
        let Some((card, _)) = &self.support else {
            return;
        };
        if self.home.asks() {
            if card.supports() {
                self.home.set_ask(false, now);
            }
            return;
        }
        let bare = self.player.is_none()
            && self.top.is_none()
            && self.who.is_none()
            && self.tab == 0
            && self.home.loaded()
            && !self.covered();
        if bare
            && card.ask_due(
                crate::looks_panel::now_seconds(),
                false,
                (now - since) / 1000.0,
            )
        {
            self.home.set_ask(true, now);
        }
    }

    /// Goes where the page sent the person.
    #[cfg(feature = "share")]
    fn follow_support(&mut self, now: f64) {
        use crate::share_window::Pick;
        let Some(pick) = self.support_page.as_mut().and_then(|w| w.take_pick()) else {
            return;
        };
        match pick {
            Pick::TryLook(place) => {
                self.open_looks();
                let looks = crate::share_window::wheel_looks(crate::looks_panel::now_seconds());
                if let (Some(look), Some(panel)) = (looks.get(place), self.looks.as_mut()) {
                    let _ = panel.tap(&format!("look:{}", look.id));
                    panel.theme();
                }
            }
            Pick::Home => {
                self.home.set_ask(false, now);
                let _ = self.goto_tab(0, now);
            }
            Pick::Key => self.open_key_page(now),
        }
    }

    /// "Was ist neu" from its row under "Hilfe" (`HilfeView`: `GiftFlow.show(.whatsNew)`); nothing without an entry for this
    /// version.
    fn show_whats_new(&mut self) {
        let now = crate::looks_panel::now_seconds();
        let Some((entry, gift)) = self
            .support
            .as_ref()
            .and_then(|(card, _)| card.whats_new(&whats_new_version(), now))
        else {
            return;
        };
        let language = swiftly_l10n::current_locale().language().to_owned();
        self.gift
            .show(swiftly_support::gift_flow::GiftStage::WhatsNew { gift });
        self.whats_new.show(&entry, &language, gift);
    }

    /// The steps of the gift sheet after a tap or a key: "Hol ihn dir" picks the look up and the app turns to it while the
    /// ring runs, then the looks panel comes (`GiftFlow.grab`); the sheet and the panel closing close the flow.
    fn pump_gift(&mut self, now: f64) {
        match self.whats_new.take_tap() {
            Some(SheetTap::Grab(look)) => {
                let reduce = self.env.reduce_motion;
                if let Some(look) = self.gift.grab(look, reduce) {
                    if let Some((card, _)) = &self.support {
                        card.claim_gift(&look);
                    }
                    if reduce {
                        self.land_gift();
                    } else {
                        self.whats_new.show_claiming(look);
                        self.claim_at = Some(now + CLAIM_MS);
                    }
                }
            }
            Some(SheetTap::OpenLooks) => {
                let _ = self.whats_new.take_closed();
                self.gift.open_looks();
                self.open_looks();
            }
            Some(SheetTap::Skip) => self.land_gift(),
            None => {}
        }
        if self.claim_at.is_some_and(|t| now >= t) {
            self.land_gift();
        }
        if self.whats_new.take_closed() {
            self.claim_at = None;
            self.gift.close();
        }
        // The panel was closed by its own buttons, Esc or the bar.
        if self.gift.looks_open() && !self.looks_open() && self.claim_at.is_none() {
            self.gift.close();
        }
    }

    /// The pick-up animation is over (its time, or a tap on it): the sheet goes and the looks panel comes.
    fn land_gift(&mut self) {
        self.claim_at = None;
        self.gift.land();
        if !self.gift.looks_open() {
            return;
        }
        self.whats_new.close();
        let _ = self.whats_new.take_closed();
        self.open_looks();
    }

    /// The "Laden" of a film's detail page reads the live title and opens the add sheet on the Downloads page.
    fn pump_film_read(&mut self, now: f64) {
        if let Some(Top::Detail(d)) = &mut self.top
            && let Some(anchor) = d.take_download()
            && let Some(w) = &self.live
        {
            let (id, _) = w.last_title.borrow().clone();
            // A zero-size anchor is the spot the card grows from, in window points (the page drew the spot from the field that
            // opened it, not from the pointer, which has moved on by now); the sheet is drawn in the area right of the
            // sidebar, so its left edge is taken off.
            let anchor = anchor.map(|r| {
                if r.w == 0.0 && r.h == 0.0 {
                    swiftly_layout::Rect::new(r.x, r.y, 0.0, 0.0)
                } else {
                    r
                }
            });
            self.film_read = crate::live_downloads::film_read(&w.core, &w.account, &id, anchor);
            self.busy_until = self.busy_until.max(now + 2500.0);
        }
        // A tile menu's "Laden" (Home, libraries, search, rails): the same read, the sheet centred. One read at a time;
        // the other picks wait their turn.
        if self.film_read.is_none()
            && let Some(w) = &self.live
        {
            let mut picks = crate::desk::take_download_requests();
            if !picks.is_empty() {
                let id = picks.remove(0);
                for rest in picks {
                    crate::desk::request_download(&rest);
                }
                self.film_read = crate::live_downloads::film_read(&w.core, &w.account, &id, None);
                self.busy_until = self.busy_until.max(now + 2500.0);
            }
        }
        let Some(read) = self.film_read.take() else {
            return;
        };
        match read.poll() {
            Ok(Some(request)) => self.request_load(request, now),
            Ok(None) => self.film_read = Some(read),
            Err(()) => {}
        }
    }

    /// The window-point frame of the control `key` on the detail page in front (tests).
    #[doc(hidden)]
    pub fn detail_frame_of(&mut self, key: &str) -> Option<[f32; 4]> {
        let off = self.side();
        match self.top.as_mut()? {
            Top::Detail(d) => d.frame_of(key).map(|f| [f[0] + off, f[1], f[2], f[3]]),
            _ => None,
        }
    }

    /// The window-point frame of the control `key` on the pushed page (person, collection, ...) in front (tests).
    #[doc(hidden)]
    pub fn page_frame_of(&mut self, key: &str) -> Option<[f32; 4]> {
        let off = self.side();
        match self.top.as_mut()? {
            Top::Page(p) => p.frame_of(key).map(|f| [f.x + off, f.y, 0.0, 0.0]),
            _ => None,
        }
    }

    /// The reading list of the pushed page (person, collection, ...) in front (tests).
    #[doc(hidden)]
    pub fn page_a11y_nodes(&mut self) -> Vec<swiftly_ui::a11y::A11yNode> {
        match self.top.as_mut() {
            Some(Top::Page(p)) => p.a11y_nodes(),
            _ => Vec::new(),
        }
    }

    /// The "Laden" of a series page starts the live season read; its answers feed the season sheet on the Downloads page.
    fn pump_season_read(&mut self, now: f64) {
        if let Some(Top::Series(s)) = &mut self.top
            && let Some(anchor) = s.take_download()
            && let Some(w) = &self.live
        {
            let (id, name) = w.last_title.borrow().clone();
            self.season_read =
                crate::live_downloads::season_read(&w.core, &w.account, &id, &name, anchor);
            self.busy_until = self.busy_until.max(now + 2500.0);
        }
        if let Some(Top::Downloads(d)) = &mut self.top {
            crate::live_downloads::read_again(d, &mut self.season_read, &mut self.season_ended);
        }
        let Some(mut read) = self.season_read.take() else {
            return;
        };
        let pending: Vec<String> = self.season_pending().concat();
        let poll = read.poll(self.load_open(), &pending);
        if let Some(request) = poll.open {
            self.request_load(request, now);
        }
        for (id, episodes) in poll.loaded {
            self.season_loaded(&id, episodes);
        }
        if poll.finished {
            self.season_finished();
        }
        if !poll.gone {
            self.season_read = Some(read);
        } else if poll.finished {
            self.season_ended = Some(read);
        }
    }

    /// "Wieder aufnehmen" on the Downloads page: the server items of the offered files come back as finished downloads.
    fn pump_reclaim_read(&mut self, now: f64) {
        let offers = self.downloads().and_then(|d| d.take_reclaim());
        if let (Some(offers), Some(w)) = (offers, &self.live)
            && self.reclaim_read.is_none()
        {
            self.reclaim_read = crate::live_downloads::reclaim_read(&w.core, &w.account, offers);
            self.busy_until = self.busy_until.max(now + 2500.0);
        }
        let Some(rx) = self.reclaim_read.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(items) => {
                if let Some(d) = self.downloads() {
                    d.reclaim(items);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.reclaim_read = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    /// A `swiftly://` link arrived (command line or second launch): see `link_route`.
    pub fn open_link(&mut self, link: crate::deep_link::DeepLink, now: f64) {
        self.link_step(crate::link_route::Event::Arrived(link), now);
        self.busy_until = self.busy_until.max(now + 2500.0);
    }

    /// Runs one event through the link machine and does what comes out.
    fn link_step(&mut self, event: crate::link_route::Event, now: f64) {
        use crate::link_route::{Action, Ctx};
        let ctx = Ctx {
            signed_in: self.live.is_some(),
            player_busy: self.player.is_some() || self.starting.is_some(),
        };
        let (next, action) = crate::link_route::reduce(
            std::mem::replace(&mut self.link, crate::link_route::LinkState::Idle),
            ctx,
            event,
        );
        self.link = next;
        match action {
            Action::None => {}
            Action::PlayerBusy => {
                if let Some(p) = &mut self.player {
                    p.announce(
                        swiftly_l10n::tr(
                            "Es läuft schon ein Titel. Schließe ihn, dann öffnet der Link.",
                        )
                        .to_owned(),
                        now,
                    );
                }
            }
            Action::Fetch(id) => {
                let (tx, rx) = crate::login_screen::Pending::channel();
                if let Some(w) = &self.live
                    && let Ok(server) = w.core.server_for(&w.account)
                {
                    w.core.spawn(async move {
                        let found = crate::live_server::item(&server, &id).await.ok().map(|i| {
                            crate::link_route::Found {
                                kind: i.type_.clone().unwrap_or_default(),
                                id: i.id,
                                title: i.name,
                            }
                        });
                        let _ = tx.send(found);
                    });
                } else {
                    let _ = tx.send(None);
                }
                self.link_fetch = Some(rx);
            }
            Action::Play(id) => {
                // An open player closes first, through the same path as Esc and the window close: the old title is
                // reported as stopped with its resume position before the new one starts.
                drop(self.close_open_player(now));
                self.starting = None;
                self.reset_to_start(now);
                self.resume(&id, now);
            }
            Action::Show(found) => {
                self.reset_to_start(now);
                if let Some(w) = &self.live {
                    *w.next_kind.borrow_mut() = found.kind.clone();
                    *w.last_title.borrow_mut() = (found.id.clone(), found.title.clone());
                    *w.next_spec.borrow_mut() = swiftly_vm::SeriesSpec::default();
                    *w.seed_tile.borrow_mut() = None;
                }
                let target = crate::title_target::Target {
                    series: found.series_page(),
                    id: found.id.clone(),
                    name: found.title.clone(),
                    kind: found.kind.clone(),
                    spec: swiftly_vm::SeriesSpec::default(),
                };
                self.push_page(
                    found.series_page(),
                    Some((found.id, found.title)),
                    Some(target),
                    now,
                );
            }
            Action::Home => self.reset_to_start(now),
            Action::Settings => {
                self.reset_to_start(now);
                self.open_settings(now);
            }
            Action::Search(q) => {
                self.reset_to_start(now);
                self.goto_tab(3, now);
                self.search.type_text(&q);
            }
        }
    }

    /// Start with no page pushed on any area: where the Mac sends a link (`section = .start`, stacks emptied).
    fn reset_to_start(&mut self, now: f64) {
        if self.player.is_some() || matches!(self.top, Some(Top::Login(_))) {
            return;
        }
        self.top = None;
        self.slide = None;
        self.form = None;
        self.parked = Default::default();
        self.parked_under = Default::default();
        self.under.clear();
        self.trail = Default::default();
        self.history.clear();
        self.future.clear();
        self.sliding_out = false;
        if self.tab != 0 {
            self.goto_tab(0, now);
        }
    }

    /// Feeds the link machine: the account being there and the finished read of a title.
    fn poll_link(&mut self, now: f64) {
        if let Some(p) = &self.link_fetch
            && let Ok(found) = p.0.try_recv()
        {
            self.link_fetch = None;
            self.link_step(crate::link_route::Event::Fetched(found), now);
        } else if matches!(
            self.link,
            crate::link_route::LinkState::WaitingForAccount(_)
        ) {
            self.link_step(crate::link_route::Event::Tick, now);
        }
    }

    /// What the hub of the account has for the app: steps and remote commands go to the open player, a title to start
    /// (the group's, a "play on this device" order, a takeover that went through) opens the player on it.
    fn pump_hub(&mut self, now: f64) {
        use crate::together::HubEvent as E;
        let Some(w) = self.live.clone() else { return };
        let Some(hub) = w.together() else { return };
        for line in hub.take_log() {
            eprintln!("together: {line}");
        }
        for event in hub.take_events() {
            let start = match event {
                E::LoadTitle { title, since } => {
                    self.group_start = true;
                    Some((title, since, None))
                }
                E::StartHere { item_id, since } => Some((item_id, since, None)),
                E::SteerRefused { session } => {
                    self.elsewhere.refused(&session);
                    None
                }
                E::Play(order) => {
                    let id = order.item_id().map(str::to_owned);
                    id.map(|i| (i, order.start, order.media_source_id.clone()))
                }
                other => {
                    if let Some(p) = &mut self.player {
                        p.hub_event(other, now);
                    }
                    None
                }
            };
            if let Some((item_id, since, source_id)) = start {
                // The old picture goes without leaving the group: the new player joins in again on its own. A group's
                // title only drops it; any other order closes it first, so the old title is reported as stopped.
                if self.group_start {
                    self.player = None;
                } else {
                    drop(self.close_open_player(now));
                }
                let req = crate::live_play::PlayRequest {
                    item_id,
                    since,
                    source_id,
                };
                self.starting = Some(w.core.prepare_play(&w.account, req));
            }
        }
    }

    // ---- watching together and continuing on another device ----

    /// The sessions that play elsewhere and the groups open to join (`OfferingRow`: groups count only while in none).
    fn together_offers(
        hub: &crate::together::Hub,
    ) -> (Vec<swiftly_vm::TakeoverRow>, Vec<swiftly_vm::GroupRow>) {
        use swiftly_vm::TakeoverPart as T;
        let sessions = match hub.takeover().1 {
            T::Badge { rows } | T::Choosing { rows } => rows,
            T::Hidden | T::Taking { .. } | T::Failed { .. } => Vec::new(),
        };
        let part = hub.part();
        let groups = if part.current.is_none() && part.may_join {
            part.groups
        } else {
            Vec::new()
        };
        (sessions, groups)
    }

    /// The pages scroll `room` further than their end while the mini player stands over their foot.
    fn keep_foot(&mut self, room: f32) {
        if self.env.foot != room {
            self.env.foot = room;
            self.set_env(self.env);
        }
    }

    /// Once per frame: the offer row of the sidebars, the rows and the state of the panel, what the panel chose and the
    /// requests of the tile menus.
    fn together_tick(&mut self, now: f64) {
        use crate::together_ui::{Act, Mode, PickRow, PickTarget};
        let hub = self.live.as_ref().and_then(|w| w.together());
        // Behind the settings window it stays as it stood.
        let shown = if self.window_page() {
            self.mini_shown
        } else {
            self.elsewhere_shown()
        };
        self.mini_shown = shown;
        let core = &self.core;
        let jumps = || {
            let base = swiftly_vm::PlayerPrefs::default();
            let p = core.as_ref().map_or(base.clone(), |c| {
                crate::player_screen::prefs_from_store(&c.settings, &base, None, None)
            });
            (p.back_seconds, p.forward_seconds)
        };
        self.elsewhere.tick(hub.as_deref(), shown, jumps, now);
        let room = self.elsewhere.room();
        self.keep_foot(room);
        let Some(hub) = hub else {
            crate::desk::set_offer(None);
            if self.together_ui.open() {
                self.together_ui.close();
            }
            return;
        };
        if self.player.is_none() && now - self.together_at >= 8000.0 {
            self.together_at = now;
            hub.refresh();
            hub.poll_now();
        }
        let (sessions, groups) = Self::together_offers(&hub);
        let count = sessions.len() + groups.len();
        let offer = (count > 0 && self.player.is_none()).then(|| crate::desk::Offer {
            symbol: sessions
                .first()
                .map_or("users.fill", |s| crate::together_ui::device_symbol(s.kind))
                .to_owned(),
            title: if count > 1 {
                swiftly_l10n::tr("Läuft gerade")
            } else if sessions.is_empty() {
                swiftly_l10n::tr("Gemeinsam schauen")
            } else {
                swiftly_l10n::tr("Hier weiterschauen")
            }
            .to_owned(),
            under: sessions
                .iter()
                .map(|s| s.title.clone())
                .chain(groups.iter().map(|g| g.name.clone()))
                .collect::<Vec<_>>()
                .join(", "),
            count,
        });
        crate::desk::set_offer(offer);
        // The picker of several devices and a failed takeover come from the hub.
        let take = hub.takeover().1;
        match (&take, self.together_ui.mode()) {
            (swiftly_vm::TakeoverPart::Choosing { .. }, Mode::Closed) => {
                self.together_ui.show(Mode::Pick);
            }
            (swiftly_vm::TakeoverPart::Taking { .. }, m) if !matches!(m, Mode::Receive { .. }) => {
                if let Some((title, line, device)) = hub.taking_texts() {
                    self.together_ui.show(Mode::Receive {
                        title,
                        line,
                        device,
                    });
                }
            }
            (swiftly_vm::TakeoverPart::Failed { .. }, Mode::Receive { .. }) => {
                self.together_ui.receive_cancel();
            }
            (swiftly_vm::TakeoverPart::Failed { message }, m)
                if !matches!(m, Mode::Failed(_) | Mode::Receive { .. }) =>
            {
                self.together_ui.show(Mode::Failed(message.clone()));
            }
            _ => {}
        }
        let rows: Vec<PickRow> = sessions
            .iter()
            .map(|s| PickRow {
                target: PickTarget::Session(s.id.clone()),
                symbol: crate::together_ui::device_symbol(s.kind).to_owned(),
                title: if s.device.is_empty() {
                    swiftly_l10n::tr("Gerät").to_owned()
                } else {
                    s.device.clone()
                },
                under: s.title.clone(),
            })
            .chain(groups.iter().map(|g| PickRow {
                target: PickTarget::Group(g.clone()),
                symbol: "users.fill".to_owned(),
                title: g.name.clone(),
                under: g.who.clone(),
            }))
            .collect();
        let empty = rows.is_empty();
        self.together_ui.set_rows(rows);
        self.together_ui.set_works(hub.part().works);
        match self.together_ui.mode().clone() {
            Mode::Pick if empty => self.together_ui.close(),
            Mode::Create { .. } | Mode::Join(_) if hub.in_group() => self.together_ui.close(),
            Mode::Exit { .. } if self.together_ui.exit_over() => self.together_ui.close(),
            Mode::Receive { .. } if self.together_ui.receive_over() => self.together_ui.close(),
            _ => {}
        }
        for act in self.together_ui.take_acts() {
            match act {
                Act::Cancel => {
                    hub.takeover_cancel();
                    self.together_ui.close();
                }
                Act::Create { name, title_id } => hub.create(&name, &title_id),
                Act::Join(g) => {
                    hub.join(&g.id);
                    self.together_ui.close();
                }
                Act::Take(id) => {
                    self.together_ui.close();
                    hub.takeover_pick(&id);
                }
            }
        }
        self.pump_tile_requests(&hub);
    }

    /// The sidebar row was clicked: one device is taken at once, one group opens its "Beitreten", the rest opens the picker
    /// (`MainView.badgePressed`).
    fn badge_tapped(&mut self) {
        let Some(hub) = self.live.as_ref().and_then(|w| w.together()) else {
            return;
        };
        let (sessions, groups) = Self::together_offers(&hub);
        // The picker grows out of the middle of the row.
        self.together_ui.set_origin(
            swiftly_design::tokens_generated::desktop::SIZE_SIDEBAR_WIDTH / 2.0,
            self.env.size.h - 48.0 - 10.0 - 12.0 - 20.0,
        );
        if groups.is_empty() {
            hub.badge_tapped();
        } else if sessions.is_empty() && groups.len() == 1 {
            self.together_ui
                .show(crate::together_ui::Mode::Join(groups[0].clone()));
        } else {
            self.together_ui.show(crate::together_ui::Mode::Pick);
        }
    }

    /// "Abspielen auf …" and "Gemeinsam schauen" of the tile menus on the pages and in the rails.
    fn pump_tile_requests(&mut self, hub: &crate::together::Hub) {
        use swiftly_vm::TileRequest as R;
        let mut requests: Vec<R> = Vec::new();
        match &mut self.top {
            Some(Top::Detail(d)) => requests.extend(d.take_requests()),
            Some(Top::Series(s)) => requests.extend(s.take_requests()),
            Some(Top::Page(p)) => requests.extend(p.take_requests()),
            _ => {}
        }
        requests.extend(self.search.take_requests());
        for screen in [&self.movies, &self.series, &self.watch] {
            requests.extend(screen.vm().take_requests());
        }
        for line in self.home.take_requests() {
            let mut parts = line.splitn(3, ':');
            match (parts.next(), parts.next(), parts.next()) {
                // The writes of the Home menu: the same `DetailVm` intents the Mac's `setWatched` and `setWatchlist` run
                // (removing from Continue Watching is the core's `HomeIntent::RemoveFromContinue`, sent by the page).
                (Some(name @ ("Watched" | "Unwatched" | "Remember")), Some(id), flag) => {
                    let entry = match name {
                        "Watched" => crate::tile_menu::Entry::Watched,
                        "Unwatched" => crate::tile_menu::Entry::Unwatched,
                        _ => crate::tile_menu::Entry::Remember,
                    };
                    if let Some(tile) = self.home.tile_of(id) {
                        // "Remember" carries the way its row was labelled ("Merken" / "Nicht mehr merken"): the write
                        // is what the row promised, whatever the badge says by now.
                        let favourite = crate::tile_menu::favourite_of_request(flag, &tile);
                        let cx = crate::tile_menu::rail_cx(false, favourite);
                        let _ = crate::tile_menu::run(&entry, &tile, &cx);
                    }
                }
                (Some("Together"), Some(id), _) => requests.push(R::Together { id: id.to_owned() }),
                (Some("PlayOn"), Some(id), Some(device)) => requests.push(R::PlayOn {
                    id: id.to_owned(),
                    device: device.to_owned(),
                }),
                _ => {}
            }
        }
        for request in requests {
            match request {
                R::PlayOn { id, device } => hub.play_on(&id, &device, None),
                R::Together { id } => {
                    let line = self.together_line(&id);
                    self.together_ui
                        .show(crate::together_ui::Mode::Create { title_id: id, line });
                }
                R::Load { .. } => {}
            }
        }
    }

    fn open_from_downloads(&mut self, title: Option<swiftly_vm::Tile>, now: f64) {
        let prev = self.top.take();
        self.push(title, now);
        if let Some(prev) = prev {
            self.under.push(prev);
        }
    }

    fn poll_start(&mut self, now: f64) {
        self.together_tick(now);
        self.pump_hub(now);
        self.poll_link(now);
        self.pump_season_read(now);
        self.pump_reclaim_read(now);
        self.pump_film_read(now);
        // A finished title or a series tapped in Downloads: its own page, Back leads here again.
        let title = self.downloads().and_then(|d| d.take_titles().pop());
        if title.is_some() {
            self.open_from_downloads(title, now);
        }
        if self.player.is_none() {
            self.start_asked_play();
        }
        let Some(p) = &self.starting else { return };
        let done = match p.0.try_recv() {
            Ok(done) => done,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            // The work ended without an answer: none will come, and the frames would go on for good.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("no answer".to_owned()),
        };
        self.starting = None;
        let (Some(w), true) = (&self.live, self.player.is_none()) else {
            return;
        };
        let opened_id = done
            .as_ref()
            .ok()
            .and_then(|p| p.ready())
            .map(|r| r.item_id().to_owned());
        match done.and_then(|prep| w.core.open_player(self.env, self.cx.clone(), now, prep)) {
            Ok(mut screen) => {
                self.group_start = false;
                if let (Some(hub), Some(id)) = (w.together(), &opened_id) {
                    screen.attach_together(hub, id);
                }
                // The next episode, a quality choice and a subtitle on a transcode all go through this host.
                screen.set_planner(w.core.planner(&w.account));
                self.player = Some(Box::new(screen));
                self.together_ui.receive_player_up();
            }
            Err(e) => {
                eprintln!("play: {e}");
                self.together_ui.receive_cancel();
                // The group's title does not open here: the group is told, so it does not wait for this device.
                if std::mem::take(&mut self.group_start)
                    && let Some(hub) = w.together()
                {
                    hub.title_load_failed();
                }
                // The Mac's `PlayControls`: no player, the strip at the bottom of the content says it.
                let server = match crate::desk::card() {
                    crate::desk::Card::Account { server, .. } => Some(server),
                    _ => None,
                };
                self.show_hint(&plan_refused_text(server.as_deref()), now);
            }
        }
    }

    /// A finished title earned `nudge`: the card comes [`crate::desk::DISCORD_CARD_DELAY_MS`] after `now`.
    pub fn queue_nudge(&mut self, nudge: swiftly_vm::Nudge, now: f64) {
        self.nudge = Some((nudge, now + crate::desk::DISCORD_CARD_DELAY_MS));
    }

    /// Puts the card up when its time has come and no player is open; while a player runs the wait starts again, so the card
    /// never appears over a film (`RootView.swift:84`). It counts as shown only now.
    fn discord_due(&mut self, now: f64) {
        let Some((n, at)) = self.nudge else { return };
        if self.player.is_some() {
            self.nudge = Some((n, now + crate::desk::DISCORD_CARD_DELAY_MS));
            return;
        }
        if now < at {
            return;
        }
        self.nudge = None;
        match n {
            swiftly_vm::Nudge::Discord => {
                if let Some(w) = &self.live {
                    w.core.after_play().mark_shown(n);
                }
                let at = self.pointer_last.map(|(x, y)| profile_point(x, y, 0.0));
                self.discord.open_at(at);
            }
            // No review prompt on the desktop (`AfterPlay` is built without one), so this never comes.
            swiftly_vm::Nudge::Rating => {}
        }
    }

    /// Whether the Discord card is in view.
    pub fn discord_card_open(&self) -> bool {
        self.discord.is_open()
    }

    /// Where a part of the Discord card stands in the window (tests).
    pub fn discord_card_frame(&self, key: &str) -> Option<[f32; 4]> {
        self.discord.frame_of(key).map(|b| profile_bounds(b, 0.0))
    }

    /// Shows `text` in the strip at the bottom of the content for four seconds.
    pub fn show_hint(&mut self, text: &str, now: f64) {
        self.hint.show(text, now);
    }

    /// Shows `text` in the strip for what went wrong with the shared session (above the tile strip).
    pub fn show_shared_error(&mut self, text: &str, now: f64) {
        self.hint.show_in(crate::desk::Strip::Shared, text, now);
    }

    /// The text of the shared-session strip, when one is in view.
    pub fn shared_error_text(&self) -> Option<&str> {
        self.hint.text_in(crate::desk::Strip::Shared)
    }

    /// The text of the strip at the bottom of the content, when one is in view.
    pub fn hint_text(&self) -> Option<&str> {
        self.hint.text()
    }

    fn frame_inner(&mut self, now: f64) -> (DrawList, bool) {
        self.in_snow = None;
        self.sheet_over = None;
        if crate::settings_request::take() {
            self.open_settings(now);
        }
        // Read before the pages are built: the frame after the Engine's answer shows it.
        let asking = self.core.as_ref().is_some_and(|c| c.requests_asking());
        let (mut list, mut more) = self.frame_pages(now);
        self.held_window = list.holds_window();
        more |= asking;
        self.page_quads = self.in_snow.take().unwrap_or(0..list.quads().len());
        more |= self.frame_looks(&mut list, now);
        // A player that closed while it was drawn is gone here, but the picture is still its own: what lies over the pages
        // would be painted into it and stay on the film while it fades.
        if !self.drew_player {
            let (panel, wants) = self.together_ui.frame(now);
            list.append_shifted(&panel, 0.0);
            more |= wants;
        }
        if self.env.idiom == swiftly_ui::Idiom::Desktop && !self.drew_player {
            let mut wants = false;
            let mut row_quads = 0..0;
            if !self.first_run() {
                if crate::desk::ARROWS_SHOWN {
                    let (arrows, w) = self.arrows.frame(self.can_step(), now);
                    list.append_shifted(&arrows, 0.0);
                    wants = w;
                }
                if self.top_row_shown() {
                    self.top_row.set_live(self.has_live_search());
                    self.top_row.set_page(self.row_page());
                    let (row, w) = self.top_row.frame(now);
                    row_quads = list.insert_below_front(&row);
                    wants |= w;
                }
            }
            if let Some(sheet) = self.sheet_over.take() {
                list.append_shifted(&sheet, self.side());
            }
            more |= self.frame_who(&mut list, now);
            if self.who.is_some() {
                // The flying picture is the one picture until it rests on the header's (`LaunchEntrance.profileHeld`).
                let [x, y, w, h] = self.top_row.rects().1;
                for q in &mut list.quads_mut()[row_quads] {
                    let mid = (q.rect.x + q.rect.w / 2.0, q.rect.y + q.rect.h / 2.0);
                    if mid.0 >= x && mid.0 <= x + w && mid.1 >= y && mid.1 <= y + h {
                        q.opacity = 0.0;
                    }
                }
            }
            // Behind the settings window it is drawn with the app.
            if !std::mem::take(&mut self.drew_window) {
                wants |= self.paint_mini(&mut list, now);
            }
            self.hint.set_env(self.page_env());
            let (hint, hint_wants) = self.hint.frame(now);
            list.append_shifted(&hint, self.side());
            wants |= hint_wants;
            self.discord_due(now);
            // Like the looks and "Was ist neu" it hangs on the root view, outside `MacScale`: drawn in unscaled points.
            self.discord.set_env(Self::profile_env(self.env));
            let (mut card, card_wants) = self.discord.frame(now);
            card.rebase_scale(self.env.scale);
            list.append_shifted(&card, 0.0);
            wants |= card_wants || self.nudge.is_some();
            let (remote, remote_wants) = self.elsewhere.page.frame(now);
            list.append_shifted(&remote, 0.0);
            wants |= remote_wants;
            let (mut sheet, sheet_wants) = self.whats_new.frame(now);
            sheet.rebase_scale(self.env.scale);
            list.append_shifted(&sheet, 0.0);
            wants |= sheet_wants || self.whats_new_since.is_some_and(|_| !self.whats_new_done);
            #[cfg(feature = "share")]
            {
                self.pump_ask(now);
                if let Some(w) = &mut self.support_page {
                    let (mut page, page_wants) = w.frame(now);
                    page.rebase_scale(self.env.scale);
                    list.append_shifted(&page, 0.0);
                    wants |= page_wants;
                }
            }
            return (list, more || wants);
        }
        if let Some(sheet) = self.sheet_over.take() {
            list.append_shifted(&sheet, self.side());
        }
        (list, more)
    }

    fn paint_mini(&mut self, list: &mut DrawList, now: f64) -> bool {
        let (mini, wants) = self.elsewhere.frame_mini(self.page_env(), now);
        list.append_shifted(&mini, self.side());
        wants
    }

    /// The looks panel over the page: opens once the page above Start has slid away, draws over the page and keeps the
    /// glow behind it on what is tried on.
    fn frame_looks(&mut self, list: &mut DrawList, now: f64) -> bool {
        if self.drew_player {
            return false;
        }
        // Not while the profile is still leaving: the content column is the whole window until then (no sidebar), so a panel
        // opened now stood too far left and jumped to the middle when the sidebar came back.
        if self.looks_at.is_some_and(|t| now >= t) && !self.window_cover() {
            self.looks_at = None;
            self.open_looks();
        }
        let env = self.page_env();
        let side = self.side();
        let Some(panel) = self.looks.as_mut() else {
            return self.looks_at.is_some();
        };
        panel.set_env(env);
        let (over, wants) = panel.frame(now);
        list.append_shifted(&over, side);
        wants || self.looks_at.is_some()
    }

    /// Opens the looks panel on the saved look (`GiftFlow.openLooks`); real app only.
    pub fn open_looks(&mut self) {
        let Some(core) = self.core.clone().filter(|_| self.live.is_some()) else {
            return;
        };
        let (env, cx) = (self.page_env(), self.cx.clone());
        let panel = self.looks.get_or_insert_with(|| {
            crate::looks_panel::LooksPanel::new(Arc::clone(&core.settings), env, cx)
        });
        panel.open();
        panel.theme();
    }

    /// Whether the looks panel (or its preview bar) is up.
    pub fn looks_open(&self) -> bool {
        self.looks.as_ref().is_some_and(|p| p.is_open())
    }

    /// Closes the looks panel; a look only tried on is dropped.
    fn close_looks(&mut self) {
        if let Some(p) = &mut self.looks {
            p.close();
            p.theme();
        }
    }

    /// A press on the looks panel: runs what it hit, nothing reaches the page under it. Returns whether the press was its.
    fn looks_press(&mut self, x: f32, y: f32, now: f64) -> bool {
        let x = x - self.side();
        let Some(panel) = self.looks.as_mut().filter(|p| p.is_open()) else {
            return false;
        };
        let hit = panel.hit(x, y);
        let swallowed = panel.hits(x, y);
        let mut enter_key = false;
        if let Some(key) = hit {
            let tap = panel.tap(&key);
            enter_key = tap == Some(crate::looks_panel::LookTap::Support);
            if enter_key {
                panel.close();
            }
            panel.theme();
        }
        if enter_key {
            self.open_support_page(now);
        }
        // The page under the panel does not react while it is up (`looksOpen`); a click beside it is its own too.
        let _ = swallowed;
        true
    }

    /// The tab in front; after a change of section its content comes in where it stands ([`Self::enter_section`]).
    fn base_frame(&mut self, now: f64) -> (DrawList, bool) {
        let (mut list, wants) = front!(self, s => s.frame(now));
        Self::place_section(self.section, &mut list, self.side(), now);
        self.paint_tab_snow(&mut list, now);
        (list, wants || self.section.is_some())
    }

    /// Whether a tab is one of the pages that get the snow: Start, Filme, Serien, Suche (Live TV and Anfragen are pages of
    /// their own, see `snow_top`). The Merkliste has none.
    fn snow_tab(tab: usize) -> bool {
        tab <= 3
    }

    /// Whether the page pushed in front is one of the sidebar's own pages that get the snow (Live TV, Anfragen at its root).
    fn snow_top(&self) -> bool {
        match &self.top {
            Some(Top::Live(p)) => p.is_root(),
            Some(Top::Page(p)) => p.is_root(),
            _ => false,
        }
    }

    fn paint_tab_snow(&mut self, list: &mut DrawList, now: f64) {
        if Self::snow_tab(self.tab) {
            self.paint_snow_at(list, crate::sidebar_width::width(), now);
        } else {
            self.snow.pause();
        }
    }

    /// Whether the snow shows now (Winter worn, the switch on, nothing covering the window). With reduced motion it
    /// shows as one still picture (`Snow::set_still`).
    fn snow_allowed(&self) -> bool {
        self.env.idiom == swiftly_ui::Idiom::Desktop
            && self.player.is_none()
            && !self.first_run()
            && crate::look_glow::snow_enabled()
    }

    /// The snow field over a page's ground and under its content; `left` is the page's own x (the sidebar's width on a tab).
    fn paint_snow_at(&mut self, list: &mut DrawList, left: f32, now: f64) {
        if self.snow_allowed() {
            self.snow.set_still(self.env.reduce_motion);
            self.in_snow = Some(self.snow.paint(list, left, now));
        } else {
            self.snow.pause();
        }
    }

    fn frame_pages(&mut self, now: f64) -> (DrawList, bool) {
        self.clock = now;
        // The pictures that failed while the server was away, on whatever page (F-355).
        let returns = crate::net::server_returns();
        if std::mem::replace(&mut self.returns, returns) != returns
            && let Some(hub) = &self.hub
        {
            hub.server_back();
            if let Some(core) = &self.core {
                crate::seerr_engine::refresh(core);
            }
        }
        self.home.set_front(self.start_seen());
        self.title_pages_seen();
        let t = crate::stats::span("pages: poll_start");
        self.poll_start(now);
        drop(t);
        if self.player.is_some() || self.top.is_some() && !self.window_cover() && !self.snow_top() {
            self.snow.pause();
        }
        self.drew_player = self.player.is_some();
        if let Some(p) = &mut self.player {
            let mut r = p.frame(now);
            // The live session is driven on every built frame too (not only on the video-only redraws, which never come
            // while the spinner animates): tune once the list is loaded, feed the first picture, word the time left.
            if let (true, Some(tv)) = (self.live_playing, &self.live_tv) {
                tv.feed_session(p.video_frames());
                tv.tick();
                p.set_live_note(tv.after_text());
                p.set_live_shell(tv.shell());
                if let Some((first, count)) = p.take_shown_channels() {
                    tv.vm()
                        .send_channels(swiftly_vm::channels_vm::ChannelsIntent::Window {
                            first,
                            count,
                        });
                }
                if let Some(id) = p.take_picked_channel() {
                    tv.tuned();
                    tv.vm().select(swiftly_livetv::ChannelId(id));
                }
                if let Some(ask) = p.take_live_ask() {
                    tv.answer(ask);
                }
            }
            // The arriving card lies over the player until its first picture is up, then it zooms into it.
            if self.together_ui.receiving()
                || (self.together_ui.open()
                    && matches!(
                        self.together_ui.mode(),
                        crate::together_ui::Mode::Create { .. }
                    ))
            {
                if self.together_ui.receiving() && p.video_frames() > 0 {
                    self.together_ui.receive_picture();
                }
                let (card, wants) = self.together_ui.frame(now);
                r.0.append_shifted(&card, 0.0);
                r.1 |= wants;
            }
            self.after_player();
            return r;
        }
        // The player went away some other way (the window closed it): Live TV still stops its session.
        self.after_player();
        let t = crate::stats::span("pages: sync_* + hover");
        self.sync_mine(now);
        self.sync_side();
        let row = self.live_row();
        // The server's answer can come while the profile is open: its rows and their number follow (only on a change).
        if let (Some((_, c)), Some(Top::Settings(s))) = (&self.live_avail, &mut self.top) {
            s.set_live_offered(c.load(std::sync::atomic::Ordering::SeqCst) == 1);
        }
        crate::desk::set_live_row(
            if row > 0 && matches!(self.top, Some(Top::Live(_))) && self.player.is_none() {
                2
            } else {
                row
            },
        );
        if let Some(Top::Live(p)) = &mut self.top
            && let Some(id) = p.take_play()
        {
            let _ = self.open_live_tv(Some(&id), now);
        }
        if let Some(id) = self.search.take_channel() {
            let _ = self.open_live_tv(Some(&id), now);
        }
        self.sync_home_settings(now);
        self.refresh_home_if_stale();
        self.sync_seerr_home();
        self.refresh_hover(now);
        drop(t);
        self.frame_stack(now)
    }

    /// The page in front over what lies behind it.
    fn frame_stack(&mut self, now: f64) -> (DrawList, bool) {
        let _t = crate::stats::span("pages: sections pump + top frame");
        // The sections behind the one in front read their libraries too, so none opens on skeleton tiles.
        for (i, screen) in [
            (1, &mut self.movies),
            (2, &mut self.series),
            (4, &mut self.watch),
        ] {
            if i != self.tab {
                screen.pump(now);
            }
        }
        let off = self.side();
        let page_w = self.page_env().size.w;
        // The add sheet is done: the page or the tab under it is in front again.
        if (self.under_sheet.is_some() || self.sheet_floats()) && !self.load_open() {
            self.top = self.under_sheet.take();
            if let Some(page) = self.top.as_mut() {
                Self::close_page_menu(page);
            }
        }
        if self.window_page() {
            return self.frame_window(now);
        }
        // The key page from Start, and a sign-in page that lies over the window like it.
        let profile_cover = self.window_cover();
        let snow_allowed = self.snow_allowed();
        let snow_top = self.snow_top();
        if std::mem::take(&mut self.section_due) {
            self.section = Some(now);
        }
        if self
            .section
            .is_some_and(|t| crate::page_recede::section_scale((now - t) / 1000.0).is_none())
        {
            self.section = None;
        }
        // A section has no page in front that would ask ([`Self::after_top`]): its titles must not stay until the next click.
        // Behind the settings window that one asks: here `top` is only set aside.
        let alone = self.player.is_none() && self.stage.is_none() && self.who.is_none();
        if alone && !self.behind && self.top.is_none() {
            self.leave_refused();
        }
        // The add sheet over a tab: the tab is drawn as if nothing were pushed, the sheet comes last (`frame_inner`).
        if self.under_sheet.is_none()
            && self.sheet_floats()
            && let Some(mut sheet) = self.top.take()
        {
            let (over, sheet_wants) = on_top!(&mut sheet, s => s.frame(now));
            if let Some(hub) = &self.hub {
                hub.set_hidden(None);
            }
            let (list, wants) = self.base_frame(now);
            self.top = Some(sheet);
            self.sheet_over = Some(over);
            self.after_top();
            return (list, wants || sheet_wants);
        }
        let section = self.section.filter(|_| !profile_cover);
        let signed_in = !self.nobody_signed_in();
        let mut profile_in_motion = false;
        self.profile_dy = 0.0;
        self.profile_p = if profile_cover { 1.0 } else { 0.0 };
        // The page of the stack below the one in front.
        let lower = self.under.len().checked_sub(1);
        if let Some(t) = &mut self.top {
            let (over, more_top) = on_top!(t, s => (s.frame(now), s.covers()));
            let ((mut over, mut wants_top), mut covers) = (over, more_top);
            if profile_cover {
                over.rebase_scale(self.env.scale);
            }
            if let Some(u) = self.under_sheet.as_mut() {
                let ((mut page, w2), c2) = on_top!(u, s => (s.frame(now), s.covers()));
                page.append_shifted(&over, 0.0);
                (over, wants_top, covers) = (page, wants_top || w2, c2);
            }
            if let Some(form) = &mut self.form
                && matches!(t, Top::Login(_))
            {
                let closed = !on_top!(t, s => s.is_open());
                if closed {
                    form.retarget(false, now);
                }
                let left = form.sample(now);
                let shown = left.content;
                if closed {
                    over = Self::ground_over(&over, crate::desk::ground(), left.ground);
                }
                if profile_cover && self.under.is_empty() {
                    self.profile_p = shown;
                }
                covers = covers && !closed;
                wants_top = wants_top || form.moving;
            }
            let title_in_motion = self.env.idiom == swiftly_ui::Idiom::Desktop
                && matches!(
                    t,
                    Top::Detail(_) | Top::Series(_) | Top::Page(_) | Top::Login(_)
                )
                && !covers;
            let mut below = match t {
                Top::Detail(s) => s.below(),
                Top::Series(s) => s.below(),
                Top::Page(s) => s.below(),
                _ => None,
            };
            if let Some(nav) = &mut self.slide {
                let closed = !on_top!(t, s => s.is_open());
                if closed && !self.sliding_out {
                    self.sliding_out = true;
                    nav.pop(now);
                }
                nav.update(now);
                if profile_cover {
                    profile_in_motion = nav.is_animating();
                    let progress = nav.position().clamp(0.0, 1.0) as f32;
                    self.profile_p = progress;
                    if self.env.reduce_motion {
                        over.fade(progress);
                    } else {
                        self.profile_dy = (1.0 - progress) * self.env.size.h;
                        over.shift_down(self.profile_dy);
                    }
                } else {
                    let layers = Layers::at(nav.position(), 2);
                    let style = NavStyle::for_idiom(self.env.idiom);
                    let place = |i| swiftly_ui::nav::place(style, &layers, i, page_w);
                    over.shift_all(place(1).x);
                    let b = place(0);
                    below = nav.is_animating().then_some((b.x, b.dim));
                }
                covers = covers && !nav.is_animating() && !closed;
                wants_top = wants_top || nav.is_animating();
            }

            // A section with a page in front comes in with that page.
            Self::place_section(section, &mut over, 0.0, now);
            wants_top = wants_top || section.is_some();
            // The profile has no snow of its own (it used to paint a second field at its own width, which jumped against the one
            // of Start when the profile opened and closed): Start's field is drawn on the tab below while the profile
            // moves and goes on at the same place. Live TV and Anfragen are pages of their own and carry the same field.
            if snow_top && !profile_cover && !title_in_motion {
                if snow_allowed {
                    self.in_snow = Some(self.snow.paint(&mut over, 0.0, now));
                } else {
                    self.snow.pause();
                }
            }
            // The page below the one in front stays drawn while it slides in or out, at every depth (a title page
            // under a person page, the profile page under the account pages), not the base page of the section. It
            // is drawn before `after_top`: the frame in which the page in front is gone still shows it.
            let under_page = if below.is_some() || !covers {
                lower.and_then(|i| self.under.get_mut(i)).map(|u| {
                    let mut page = on_top!(u, s => s.frame(now)).0;
                    if matches!(u, Top::Settings(_)) || signed_in && matches!(u, Top::Login(_)) {
                        page.rebase_scale(self.env.scale);
                    }
                    page
                })
            } else {
                None
            };
            // One trace line per frame of a push or pop (`Werkzeuge/desktop-live/stack-trace-check.py` reads them): whether the
            // page below was drawn.
            if crate::script::tracing() && (below.is_some() || !covers) {
                crate::script::trace(&format!(
                    "stack below={:?} covers={covers} under={} under_quads={:?} over_quads={} slide={}",
                    below.map(|b| b.0),
                    self.under.len(),
                    under_page.as_ref().map(|p| p.quads().len()),
                    over.quads().len(),
                    self.slide.is_some()
                ));
            }
            self.after_top();
            if covers && off == 0.0 {
                if !profile_cover {
                    self.snow.pause();
                }
                return (over, wants_top);
            }
            // The tab below a page at rest shows only its sidebar: its pictures must not push the page's own out.
            let hidden = covers && under_page.is_none() && off > 0.0;
            if let Some(hub) = &self.hub {
                hub.set_hidden(hidden.then(|| front!(self, s => s.hub_owner())));
            }
            let (mut list, wants) = front!(self, s => s.frame(now));
            if profile_cover {
                let left = crate::sidebar_width::width();
                Self::place_section(self.section, &mut list, left, now);
                wants_top = wants_top || self.section.is_some();
            }
            if profile_cover && profile_in_motion && under_page.is_none() {
                self.paint_tab_snow(&mut list, now);
            }
            if let Some(page) = &under_page {
                list.append_shifted(page, off);
            }
            if hidden {
                // The page in front is at rest: it alone fills the content column, over its own opaque ground (the Mac's
                // window background), so a part it has not drawn yet (a backdrop still loading, a gradient that fades
                // out) never shows the rows of the tab below. Only the sidebar of the tab stays.
                let (w, h) = (self.env.size.w, self.env.size.h);
                list.clip_x(0.0, off);
                list.fill(
                    swiftly_render::Rect::new(off, 0.0, w - off, h),
                    crate::desk::ground(),
                    0.0,
                );
            }
            // Push parallax: the page below moves back and dims while the title page slides over it. On the desktop only
            // the content column moves and dims; the sidebar stays where it is and stays clickable.
            self.last_below_dx = below.map_or(0.0, |b| b.0);
            if let Some((dx, dim)) = below {
                if off > 0.0 {
                    let mut side = list.clone();
                    side.clip_x(0.0, off);
                    list.shift_all(dx);
                    list.clip_x(off, self.env.size.w);
                    let (w, h) = (self.env.size.w, self.env.size.h);
                    list.fill(
                        swiftly_render::Rect::new(off, 0.0, w - off, h),
                        swiftly_render::Color::new(0.063, 0.063, 0.063, dim),
                        0.0,
                    );
                    list.append_shifted(&side, 0.0);
                } else {
                    list.shift_all(dx);
                    list.veil(dim);
                }
            }
            if (profile_in_motion || title_in_motion)
                && !self.top_row_shown()
                && lower.is_none()
                && under_page.is_none()
            {
                // Keep the root toolbar with the page beneath the transition.
                self.top_row.set_live(self.tab == 3);
                self.top_row.set_page(crate::desk::RowPage::default());
                let (toolbar, toolbar_wants) = self.top_row.frame(now);
                list.append_shifted(&toolbar, 0.0);
                wants_top |= toolbar_wants;
            }
            // The page in front moves to the end of the list, and what is known of its snow with it.
            // Counted from both ends: a quad wholly outside the window is dropped on the way.
            let first = list.quads().len();
            list.append_shifted(&over, off);
            let (drawn, all) = (list.quads().len(), over.quads().len());
            self.in_snow = self
                .in_snow
                .take()
                .filter(|_| snow_top && !profile_cover)
                .map(|r| first + r.start..drawn - (all - r.end));
            return (list, wants || wants_top);
        }
        if let Some(hub) = &self.hub {
            hub.set_hidden(None);
        }
        let (list, wants) = self.base_frame(now);
        self.after_base(now);
        (list, wants)
    }

    /// What is left of a page that closed: the ground in its place, giving way over the page behind (`TitleFade`).
    fn ground_over(page: &DrawList, ground: swiftly_render::Color, alpha: f32) -> DrawList {
        let mut list = DrawList::new(page.width(), page.height(), page.scale());
        let all = swiftly_render::Rect::new(0.0, 0.0, page.width(), page.height());
        list.fill(all, ground, 0.0);
        list.fade(alpha);
        list
    }

    /// The settings window, with the sign-in page that stands in it, over the app: dimmed, standing still and out of reach.
    fn frame_window(&mut self, now: f64) -> (DrawList, bool) {
        self.drew_window = true;
        let place = self.place_below();
        let still = self.env.reduce_motion;
        let (at, window) = (self.page_at(), window_rows::window_rect(self.env.size));
        let Some(top) = &mut self.top else {
            return (DrawList::new(0.0, 0.0, 1.0), false);
        };
        let (mut over, mut wants) = on_top!(top, s => s.frame(now));
        let closed = !on_top!(top, s => s.is_open());
        if let Some(Top::Settings(s)) = place.and_then(|i| self.under.get_mut(i)) {
            if let Some(form) = self.form.as_mut() {
                if closed {
                    form.retarget(false, now);
                }
                let left = form.sample(now);
                if closed {
                    over = Self::ground_over(&over, window_rows::ground(), left.ground);
                }
                wants |= form.moving;
            }
            let (mut page, more) = s.frame(now);
            page.append_into(&over, on_canvas(at), on_canvas(window), metric::RADIUS);
            over = page;
            wants |= more;
        }
        self.profile_p = 1.0;
        if let Some(nav) = &mut self.slide {
            if closed && !self.sliding_out {
                self.sliding_out = true;
                nav.pop(now);
            }
            nav.update(now);
            self.profile_p = nav.position().clamp(0.0, 1.0) as f32;
            wants |= nav.is_animating();
        }
        // The support page is lower than the settings window: it takes the window's place, so no second frame looks out behind it.
        let (up, motion) = (self.support_up(), swiftly_ui::feel::sheet());
        self.aside
            .set_target(f64::from(u8::from(up)), now, motion.resolved(still));
        self.aside.advance(now);
        wants |= self.aside.is_active();
        let aside = self.aside.value().clamp(0.0, 1.0) as f32;
        let shown = self.profile_p;

        // The app as if the window were not there. Its own pages take no part in it.
        let held = self.under.split_off(place.unwrap_or(self.under.len()));
        let front = std::mem::replace(&mut self.top, self.under.pop());
        let (slide, form) = (self.slide.take(), self.form.take());
        self.behind = true;
        let (mut list, mut more) = self.frame_stack(now);
        if self.top_row_shown() {
            self.top_row.set_live(self.has_live_search());
            self.top_row.set_page(self.row_page());
            let (row, w) = self.top_row.frame(now);
            list.insert_below_front(&row);
            more |= w;
        }
        more |= self.paint_mini(&mut list, now);
        self.behind = false;
        self.under.extend(std::mem::replace(&mut self.top, front));
        self.under.extend(held);
        (self.slide, self.form) = (slide, form);
        self.profile_p = shown;
        self.in_snow = None;

        list.fill(
            swiftly_render::Rect::new(0.0, 0.0, self.env.size.w, self.env.size.h),
            swiftly_render::Color::new(0.0, 0.0, 0.0, metric::SCRIM * shown * (1.0 - aside)),
            0.0,
        );
        if shown < 1.0 {
            over.fade(shown);
            if !still {
                over.zoom(metric::ENTER_SCALE + (1.0 - metric::ENTER_SCALE) * shown);
            }
        }
        if aside > 0.0 {
            over.fade(1.0 - aside);
        }
        if aside < 1.0 {
            list.append_shifted(&over, 0.0);
        }
        self.after_top();
        (list, wants || more)
    }

    /// What a screen reader gets for the screen in front (player, pushed page or tab), with its window-level title.
    pub fn a11y_nodes(&self) -> (&'static str, Vec<swiftly_ui::a11y::A11yNode>) {
        if let Some(w) = self.who.as_ref().filter(|w| w.open()) {
            let mut nodes = w.a11y_nodes();
            profile_nodes(&mut nodes, 0.0);
            return (swiftly_l10n::tr("Wer schaut?"), nodes);
        }
        if self.report.open() {
            return (swiftly_l10n::tr("Problem melden"), self.report.a11y_nodes());
        }
        if self.delete.open() {
            return (
                swiftly_l10n::tr("Vom Server löschen"),
                self.delete.a11y_nodes(),
            );
        }
        if self.player.is_none() && self.me.is_open() {
            return (swiftly_l10n::tr("Profil"), self.me.a11y_nodes());
        }
        #[cfg(feature = "share")]
        if let Some(w) = self.support_page.as_ref().filter(|_| self.support_up()) {
            let mut nodes = w.a11y_nodes();
            profile_nodes(&mut nodes, 0.0);
            return (crate::share_fan::title(), nodes);
        }
        if self.player.is_none() && self.whats_new.open() {
            let mut nodes = self.whats_new.a11y_nodes();
            profile_nodes(&mut nodes, 0.0);
            return (swiftly_l10n::tr("Was ist neu"), nodes);
        }
        // The together panel is modal over the whole window (it takes every click and key): it alone is reachable.
        if self.together_front() {
            return (
                swiftly_l10n::tr("Gemeinsam schauen"),
                self.together_ui.a11y_nodes(),
            );
        }
        if self.remote_front() {
            return (swiftly_l10n::tr("Player"), self.elsewhere.page.a11y_nodes());
        }
        // The looks panel (or its bar) is modal over Start: it takes every click, so it alone is reachable, in window points.
        if self.player.is_none() && self.looks_open() {
            let mut nodes = self
                .looks
                .as_ref()
                .map(|p| p.a11y_nodes())
                .unwrap_or_default();
            shift_x(&mut nodes, self.side());
            return (swiftly_l10n::tr("Looks"), nodes);
        }
        let (title, mut nodes) = self.a11y_pages();
        // The player covers the whole window: its nodes are already in window points, with no sidebar beside them.
        if self.top_shown() && self.player.is_none() {
            if self.window_cover() {
                self.cover_nodes(&mut nodes);
                if let Some(Top::Settings(s)) = self.place_below().and_then(|i| self.under.get(i)) {
                    collect_side(&s.a11y_nodes(), self.page_at().x, &mut nodes);
                }
            }
            shift_x(&mut nodes, self.side());
            // The sidebar stays beside a pushed page and is still the tabs'.
            if self.side() > 0.0 {
                let mut side = Vec::new();
                collect_side(&self.a11y_tab().1, self.side(), &mut side);
                nodes.extend(side);
            }
        }
        if self.env.idiom == swiftly_ui::Idiom::Desktop
            && self.player.is_none()
            && !self.first_run()
        {
            if crate::desk::ARROWS_SHOWN {
                nodes.extend(self.arrows.a11y_nodes());
            }
            if self.top_row_shown() {
                nodes.extend(self.top_row.a11y_nodes());
            }
            if !self.window_page() {
                let mut mini = self.elsewhere.a11y_mini();
                shift_x(&mut mini, self.side());
                nodes.extend(mini);
            }
        }
        (title, nodes)
    }

    /// The bounds of the covering page's reading list in points of the window.
    fn cover_nodes(&self, nodes: &mut [swiftly_ui::a11y::A11yNode]) {
        for n in nodes {
            n.bounds = n.bounds.map(|b| self.cover_bounds(b));
            self.cover_nodes(&mut n.children);
        }
    }

    /// The page under the pointer changed (a page opened, closed or left, a section changed) while the pointer rests:
    /// hover follows what is under it now, not what was under it before (a tile kept its hover for seconds).
    fn refresh_hover(&mut self, now: f64) {
        let kind = match &self.top {
            None => 0,
            Some(Top::Detail(_)) => 1,
            Some(Top::Series(_)) => 2,
            Some(Top::Page(_)) => 3,
            Some(Top::Settings(_)) => 4,
            Some(Top::Downloads(_)) => 5,
            Some(Top::Login(_)) => 6,
            Some(Top::Live(_)) => 7,
        };
        let sig = (self.tab, kind, self.top_shown(), self.under_sheet.is_some());
        if sig == self.hover_page {
            return;
        }
        self.hover_page = sig;
        if let Some((x, y)) = self.pointer_at {
            self.pointer_move(x, y, now);
        }
    }

    /// Whether the pushed page is the one the window shows. A title page that was closed is only on its way out (it
    /// slides away under the page behind it): the reading list and the window title are already the page behind's.
    fn top_shown(&self) -> bool {
        match &self.top {
            None => false,
            Some(Top::Detail(_) | Top::Series(_) | Top::Page(_)) => self.top_open(),
            Some(_) => true,
        }
    }

    fn a11y_pages(&self) -> (&'static str, Vec<swiftly_ui::a11y::A11yNode>) {
        if let Some(p) = &self.player {
            return (swiftly_l10n::tr("Player"), p.a11y_nodes());
        }
        if let Some(t) = self.top.as_ref().filter(|_| self.top_shown()) {
            let (title, nodes) = match t {
                Top::Detail(s) => (swiftly_l10n::tr("Film"), s.a11y_nodes()),
                Top::Series(s) => (swiftly_l10n::tr("Serie"), s.a11y_nodes()),
                Top::Settings(s) => (swiftly_l10n::tr("Einstellungen"), s.a11y_nodes()),
                Top::Downloads(s) => (swiftly_l10n::tr("Downloads"), s.a11y_nodes()),
                Top::Live(s) => (swiftly_l10n::tr("Live TV"), s.a11y_nodes()),
                Top::Login(s) => (swiftly_l10n::tr("Anmelden"), s.a11y_nodes()),
                Top::Page(s) => (s.window_title(), s.a11y_nodes()),
            };
            // The add sheet floats over a page or a tab: the window is still that one, only its input is the sheet's.
            let title = match &self.under_sheet {
                None if self.sheet_floats() => self.a11y_tab().0,
                Some(Top::Detail(_)) => swiftly_l10n::tr("Film"),
                Some(Top::Series(_)) => swiftly_l10n::tr("Serie"),
                Some(Top::Page(p)) => p.window_title(),
                _ => title,
            };
            return (title, nodes);
        }
        self.a11y_tab()
    }

    /// The reading list of the tab in front (its sidebar included).
    fn a11y_tab(&self) -> (&'static str, Vec<swiftly_ui::a11y::A11yNode>) {
        match self.tab {
            0 => (swiftly_l10n::tr("Start"), self.home.a11y_nodes()),
            1 => (swiftly_l10n::tr("Filme"), self.movies.a11y_nodes()),
            2 => (swiftly_l10n::tr("Serien"), self.series.a11y_nodes()),
            4 => (swiftly_l10n::tr("Merkliste"), self.watch.a11y_nodes()),
            _ => (swiftly_l10n::tr("Suche"), self.search.a11y_nodes()),
        }
    }

    /// Why the screen on top wants the next frame (for the frame statistics): the player says exactly, any other page
    /// is "page".
    pub fn frame_reason(&self) -> &'static str {
        match &self.player {
            Some(p) => p.frame_reason().unwrap_or("shell"),
            None => "page",
        }
    }

    /// The next moment (ms, app clock) for a blinking caret or the next snow frame.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        let sheets = [
            self.snow.wake(now),
            self.top_row
                .field
                .focused
                .then(|| swiftly_ui::field::next_blink_at(now, self.top_row.field.last_input_ms)),
            self.report.next_wake(now),
            self.player.as_ref().and_then(|p| p.next_wake(now)),
            (self.player.is_none())
                .then(|| self.together_ui.next_wake(now))
                .flatten(),
            (self.player.is_none())
                .then(|| self.elsewhere.page.next_wake(now))
                .flatten(),
        ];
        let page = if self.player.is_some() {
            None
        } else if let Some(Top::Page(p)) = &self.top {
            p.next_wake(now)
        } else if let Some(Top::Live(p)) = &self.top {
            p.next_wake(now)
        } else if self.top.is_none() && self.tab == 3 {
            self.search.next_wake(now)
        } else {
            None
        };
        sheets.into_iter().chain([page]).flatten().reduce(f64::min)
    }

    /// Whether a frame is wanted without a new event.
    pub fn wants_frame(&self) -> bool {
        if self.stage.is_some()
            || self.phase.is_some()
            || self.who.is_some()
            || self.recede.moving()
            || self.player.is_none() && self.section_running()
            || crate::sidebar_width::animating()
            || (self.clock < self.shelf_until && matches!(self.tab, 0 | 3) && self.top.is_none())
            || crate::tile_menu::writing()
            || self.looks_at.is_some()
            || self.looks_open()
            || self.whats_new.wants_frame()
            || self.support_moves()
            || self.player.is_none() && self.elsewhere.wants_frame()
            || self.live.is_some()
                && (self.player.is_none() && self.clock < self.busy_until
                    || self.starting.is_some())
            || matches!(&self.top, Some(Top::Login(l)) if l.pending())
        {
            return true;
        }
        if (self.player.is_none() || self.together_ui.receiving()) && self.together_ui.wants_frame()
        {
            return true;
        }
        if let Some(p) = &self.player {
            return p.wants_frame();
        }
        if [(1, &self.movies), (2, &self.series), (4, &self.watch)]
            .iter()
            .any(|(i, s)| *i != self.tab && s.awaiting_libraries())
        {
            return true;
        }
        let top = self
            .top
            .as_ref()
            .is_some_and(|t| on_top!(t, s => s.wants_frame()))
            || self.slide.as_ref().is_some_and(Nav::is_animating)
            || self.form.as_ref().is_some_and(|f| f.moving);
        top || match self.tab {
            0 => self.home.wants_frame(),
            1 => self.movies.wants_frame(),
            2 => self.series.wants_frame(),
            4 => self.watch.wants_frame(),
            _ => self.search.wants_frame(),
        }
    }
}

/// A press on a text field. It is the field's own until the button goes up.
#[derive(Clone, Copy)]
struct TextPress {
    /// Where; far outside the window once the drag has begun.
    at: (f32, f32),
    /// 1, 2 (a double click) or 3.
    clicks: u8,
    shift: bool,
    /// The page got the press too, because the field had no keyboard yet.
    routed: bool,
    /// The caret or the mark is set.
    placed: bool,
    held: bool,
    /// A field that never gets the keyboard is not waited for any longer.
    until: f64,
}

/// How long a press waits for the text of its field.
const TEXT_PRESS_MS: f64 = 400.0;

/// A hand is never quite still: a drag begins beyond this.
const DRAG_PT: f32 = 3.0;

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() <= DRAG_PT && (a.1 - b.1).abs() <= DRAG_PT
}

fn profile_point(x: f32, y: f32, dy: f32) -> (f32, f32) {
    let k = crate::desk::BASE_FACTOR;
    (x * k, (y - dy) * k)
}

fn profile_bounds(b: [f32; 4], dy: f32) -> [f32; 4] {
    let mut b = b.map(|v| v / crate::desk::BASE_FACTOR);
    b[1] += dy;
    b
}

fn profile_nodes(nodes: &mut [swiftly_ui::a11y::A11yNode], dy: f32) {
    for n in nodes {
        n.bounds = n.bounds.map(|b| profile_bounds(b, dy));
        profile_nodes(&mut n.children, dy);
    }
}

/// Moves the bounds of reading-list nodes `dx` right (a pushed page lives in the content column).
fn shift_x(nodes: &mut [swiftly_ui::a11y::A11yNode], dx: f32) {
    for n in nodes {
        if let Some(b) = n.bounds.as_mut() {
            b[0] += dx;
        }
        shift_x(&mut n.children, dx);
    }
}

/// The nodes that lie wholly in the sidebar (x within `width`), without their children.
fn collect_side(
    nodes: &[swiftly_ui::a11y::A11yNode],
    width: f32,
    out: &mut Vec<swiftly_ui::a11y::A11yNode>,
) {
    for n in nodes {
        if n.bounds.is_some_and(|b| b[0] + b[2] <= width + 1.0) {
            let mut c = n.clone();
            c.children.clear();
            out.push(c);
        } else {
            collect_side(&n.children, width, out);
        }
    }
}

#[cfg(test)]
mod player_resize_tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::Idiom;

    /// A play link while a title plays closes the old one through the Close path: the engine stops and the stop report goes.
    #[test]
    fn closing_the_open_player_for_a_new_title_stops_the_old_one() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        assert!(
            s.close_open_player(0.0).is_none(),
            "nothing open, nothing to close"
        );
        s.player = Some(Box::new(PlayerScreen::new(
            env,
            s.cx.clone(),
            PlayerScenario::Playing,
            0.0,
        )));
        let old = s.close_open_player(500.0).expect("the open player");
        assert!(s.player.is_none());
        assert!(old.is_closed(), "closed through the Close intent");
        assert!(
            old.engine_calls().iter().any(|c| c.starts_with("stop")),
            "{:?}",
            old.engine_calls()
        );
    }

    /// F-357: the player closes while its last picture is built. The search field and the profile picture were painted into
    /// that picture and lay on the film until it had faded.
    #[test]
    fn the_last_picture_of_a_player_carries_nothing_of_the_pages() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let _ = s.frame(0.0);
        s.show_player(PlayerScreen::new(
            env,
            s.cx.clone(),
            PlayerScenario::Playing,
            0.0,
        ));
        let _ = s.frame(1000.0);
        s.player().unwrap().window_closing(1010.0);
        let (last, _) = s.frame_inner(1016.0);
        assert!(s.player.is_none(), "it closed in this frame");
        let (page, _) = s.frame_inner(1032.0);
        let (row, _) = s.top_row.frame(1032.0);
        assert!(!row.quads().is_empty());
        let has_row = |list: &DrawList| {
            row.quads()
                .iter()
                .all(|q| list.quads().iter().any(|o| o.rect == q.rect))
        };
        assert!(has_row(&page), "the page has its row again");
        assert!(!has_row(&last), "the film has none");
    }

    /// F-357: the picture after that is the page's, still under the whole player: the glass of the search field and of the
    /// strip at the foot must not lie on the film.
    #[test]
    fn the_glass_of_the_page_is_not_on_the_film_when_the_player_starts_to_go() {
        let glass = |list: &DrawList| {
            list.quads()
                .iter()
                .filter(|q| q.kind == swiftly_render::QuadKind::BackdropBlur && q.blur > 0.0)
                .count()
        };
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let _ = s.frame(0.0);
        let (page, _) = s.frame(900.0);
        assert!(glass(&page) > 0, "the page has glass");
        s.show_player(PlayerScreen::new(
            env,
            s.cx.clone(),
            PlayerScenario::Playing,
            1000.0,
        ));
        let _ = s.frame(1000.0);
        let _ = s.frame(4000.0);
        s.player().unwrap().window_closing(4010.0);
        let (last, _) = s.frame(4016.0);
        assert!(s.player.is_none(), "it closed in this frame");
        let (first, _) = s.frame(4032.0);
        assert!(first.quads().len() > last.quads().len(), "both are drawn");
        assert_eq!(glass(&first), glass(&last), "only the player's own");
        let (rest, _) = s.frame(9000.0);
        assert_eq!(glass(&rest), glass(&page), "the page has it again");
    }

    /// Going fullscreen changes the window size: the open player lays out at the new size (it stayed in the old, small one,
    /// squeezed into the top left corner).
    #[test]
    fn an_open_player_follows_the_window_size() {
        let small = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let mut s = Suite::new(small, Cx::deterministic());
        s.player = Some(Box::new(PlayerScreen::new(
            small,
            s.cx.clone(),
            PlayerScenario::Playing,
            0.0,
        )));
        let width = |s: &mut Suite, now: f64| s.player().unwrap().frame(now).0.width();
        assert_eq!(width(&mut s, 0.0), 1280.0);
        let full = Env::new(Size::new(2560.0, 1440.0), 1.5, Idiom::Desktop);
        s.set_env(full);
        assert_eq!(width(&mut s, 16.0), 2560.0);
    }
}

#[cfg(test)]
mod sidebar_panel_tests {
    use super::*;
    use crate::nav_machine::Selected;
    use swiftly_layout::Size;
    use swiftly_ui::Idiom;

    /// F-394: every sign-out (and every change of account at another scale) cut a new picture region out of the image page
    /// beside the old one, until neither posters nor new icons had room.
    #[test]
    fn a_sign_out_takes_no_new_room_for_pictures() {
        let dir = std::env::temp_dir().join(format!("swiftly-hub-room-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let cx = crate::frame_surface::app_cx();
        let free = || cx.images.borrow().shelf_free();
        // Nobody is signed in: each look at the accounts builds the sign-in anew, as a sign-out does.
        let mut s = Suite::new_live(env, cx.clone(), std::sync::Arc::new(core));
        let first = free();
        let hub = s.hub.clone().expect("the sign-in has a hub");
        s.reload_live();
        assert_eq!(free(), first, "after a sign-out");
        s.set_env(Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop));
        s.reload_live();
        // The sign-in's symbols were drawn once more at the new scale; nothing is added after that.
        let first = free();
        for round in 0..3 {
            s.reload_live();
            assert_eq!(free(), first, "at another scale, sign-out {round}");
        }
        let now = s.hub.as_ref().expect("the sign-in has a hub");
        assert!(Rc::ptr_eq(now, &hub), "a hub with a region of its own");
        assert_eq!(s.hub.as_ref().map(|h| h.scale()), Some(2.0));
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Laden" asks the server first; an answer that comes after a change of account opens no sheet there.
    #[test]
    fn a_change_of_account_drops_the_reads_of_the_downloads() {
        let dir = std::env::temp_dir().join(format!("swiftly-late-read-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new_live(env, Cx::deterministic(), std::sync::Arc::new(core));
        let _ = s.frame(0.0);
        let (film, read) = crate::live_downloads::FilmRead::scripted();
        s.film_read = Some(read);
        let (_reclaim, read) = std::sync::mpsc::channel();
        s.reclaim_read = Some(read);
        crate::desk::request_download("m2");
        let _ = s.frame(100.0);
        assert!(s.film_read.is_some(), "still on its way");

        s.reload_live();
        let item = swiftly_model::Item {
            id: "m1".into(),
            name: "Film".into(),
            ..swiftly_model::Item::default()
        };
        let _ = film.send(Some(crate::live_downloads::film_request(
            &item, "one|a", 0.0, None, None,
        )));
        let _ = s.frame(200.0);
        assert!(matches!(&s.top, Some(Top::Login(_))), "no sheet opens");
        assert!(s.film_read.is_none() && s.reclaim_read.is_none());
        assert!(crate::desk::take_download_requests().is_empty());
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Abspielen" asks the server first; a title still being prepared at a change of account does not start after it.
    #[test]
    fn a_change_of_account_drops_the_title_being_prepared() {
        let dir = std::env::temp_dir().join(format!("swiftly-late-start-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new_live(env, Cx::deterministic(), std::sync::Arc::new(core));
        let _ = s.frame(0.0);
        let (_answer, pending) = crate::login_screen::Pending::channel();
        s.starting = Some(pending);
        s.group_start = true;
        let _ = s.frame(100.0);
        assert!(s.starting.is_some(), "still on its way");
        s.reload_live();
        assert!(s.starting.is_none() && !s.group_start);
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every title the pages, the search and the sidebar hold.
    fn titles_held(s: &Suite) -> Vec<String> {
        let grid = |l: &LibraryScreen| l.vm().grid().tiles.clone();
        let rails = s.home.vm().rails();
        let found = s.search.vm().results();
        (rails.rails.iter().flat_map(|r| r.tiles.clone()))
            .chain([&s.movies, &s.series, &s.watch].into_iter().flat_map(grid))
            .chain(found.groups.iter().flat_map(|g| g.tiles.clone()))
            .map(|t| t.title)
            .chain(crate::desk::side().bookmarks.into_iter().map(|b| b.title))
            .collect()
    }

    /// Nobody signed in, no titles: after the last account is signed out and after its session is refused the pages are
    /// empty, not only out of reach. The next sign-in fills them again.
    #[test]
    fn the_pages_are_empty_when_nobody_is_signed_in() {
        let dir = std::env::temp_dir().join(format!("swiftly-empty-pages-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(browse::transport(browse::Scenario::Ready, 9, false)))
        })
        .expect("the scripted core");
        let core = std::sync::Arc::new(core);
        let session = || swiftly_jellyfin::Session {
            access_token: "t-anna".into(),
            user_id: "anna".into(),
            user_name: "anna".into(),
            server_url: "http://127.0.0.1:1".into(),
            kind: swiftly_jellyfin::ServerKind::Jellyfin,
        };
        let sign_in = || {
            let mut all = swiftly_accounts::load_bundles(&*core.secrets);
            swiftly_accounts::add_account(&mut all, swiftly_accounts::Account::new(session()));
            swiftly_accounts::save_bundles(&*core.secrets, &all);
        };
        sign_in();
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new_live(env, Cx::deterministic(), std::sync::Arc::clone(&core));
        let mut now = 0.0;
        for way in ["signed out", "refused"] {
            let began = std::time::Instant::now();
            s.search.type_text("titel");
            while s.movies.vm().grid().tiles.is_empty()
                || s.watch.vm().grid().tiles.is_empty()
                || s.search.vm().results().groups.is_empty()
            {
                assert!(began.elapsed().as_secs() < 20, "{way}: no titles came");
                now += 16.0;
                let _ = s.frame(now);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(s.goto_tab(1, now), "{way}");
            s.top_row.field.editor.set_text("nord");
            now += 16.0;
            let _ = s.frame(now);
            assert!(!titles_held(&s).is_empty(), "{way}");

            if way == "refused" {
                assert!(crate::live::revoke_active_by_token(
                    &*core.secrets,
                    "t-anna"
                ));
                (core.revoked).store(true, std::sync::atomic::Ordering::SeqCst);
                let _ = s.frame(now);
            } else {
                let key = core.active_entry().expect("an account").key;
                assert!(core.sign_out_account(&key), "{way}");
                s.reload_live();
            }
            for _ in 0..40 {
                now += 16.0;
                let _ = s.frame(now);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(s.nobody_signed_in(), "{way}");
            assert_eq!(titles_held(&s), Vec::<String>::new(), "{way}");
            assert_eq!(s.top_row.field.editor.text(), "", "{way}");
            assert_eq!(s.tab, 0, "{way}");
            sign_in();
            s.reload_live();
        }
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F-394: after the first sign-out and sign-in at 2x every poster stayed grey ("no room in the page (0 placed)").
    #[test]
    fn posters_show_after_every_sign_in_at_double_size() {
        use crate::hub::{ImageHub, RemoteSlot};
        let cx = crate::frame_surface::app_cx();
        let poster = swiftly_vm::ImageRef {
            address: "http://fixture.test/Items/m1/Images/Primary?tag=t&maxHeight=360".to_owned(),
            kind: swiftly_vm::ImageKind::Poster,
            wanted_width: 151,
            wanted_height: 227,
        };
        let mut hub = None;
        // The sign-in and the account behind it each take the next hub.
        for turn in 0..8 {
            let loader = swiftly_images::ImageLoader::new(
                Arc::new(swiftly_images::fixture::FixtureImages),
                None,
                swiftly_images::Device::Mac,
            );
            let device = swiftly_images::Device::Mac;
            let next = ImageHub::next(hub.take(), Box::new(loader), &cx, 2.0, device);
            let ask = || {
                next.begin_build();
                next.slot(
                    Some(&poster),
                    151.5,
                    227.0,
                    swiftly_images::Priority::Visible,
                )
            };
            assert!(matches!(ask(), RemoteSlot::Loading), "turn {turn}");
            next.settle(0.0);
            assert!(matches!(ask(), RemoteSlot::Ready { .. }), "turn {turn}");
            hub = Some(next);
        }
    }

    #[test]
    fn closed_profile_releases_the_toolbar_even_with_pending_input() {
        let env = Env::new(Size::new(900.0, 560.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        assert!(s.open_settings(0.0));
        let _ = s.frame(1000.0);
        // Keep a press alive while Back closes the cover. This keeps the form
        // asking for frames, just like an outstanding image in the live hub.
        let [x, y, w, h] = s.top_frame_of("place:close").expect("visible profile X");
        s.touch_down(x + w * 0.5, y + h * 0.5, 1010.0);
        assert!(matches!(&s.top, Some(Top::Settings(p)) if p.wants_frame()));
        assert!(s.back(1020.0));
        let _ = s.frame(1030.0);
        assert_eq!(s.form_open(), Some("settings"), "pop must animate");
        let _ = s.frame(2000.0);
        assert_eq!(s.form_open(), None, "invisible profile still owns input");
        assert!(s.top_row_shown());
        s.touch_cancel(2001.0);
        assert!(s.open_settings(2010.0));
    }

    /// F-287: the server's answer about Live TV comes after the profile was opened: the open list takes "Läuft gerade" in.
    #[test]
    fn an_open_profile_follows_a_late_live_tv_answer() {
        use std::sync::atomic::{AtomicU8, Ordering};
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let answer = Arc::new(AtomicU8::new(0));
        s.live_avail = Some(("account".to_owned(), Arc::clone(&answer)));
        assert!(s.open_settings(0.0));
        let live_row = |s: &Suite| {
            let Some(Top::Settings(p)) = &s.top else {
                panic!("the profile is open");
            };
            let rows = p.vm().home().rows;
            let at = rows.iter().position(|r| r.id == "live:now").unwrap();
            assert!(p.frame_of("home.sw.0").is_some(), "the list is drawn");
            p.frame_of(&format!("home.sw.{at}")).is_some()
        };
        if let Some(Top::Settings(p)) = &mut s.top {
            p.open_page("presentation");
        }
        let _ = s.frame(1000.0);
        let _ = s.frame(2000.0);
        assert!(!live_row(&s), "no answer yet");
        answer.store(1, Ordering::SeqCst);
        let _ = s.frame(2100.0);
        let _ = s.frame(3000.0);
        assert!(live_row(&s), "the answer is in");
    }

    /// F-326: the mini player of another device lay over the button "2 entfernen" of the Downloads page. In edit mode it goes,
    /// and it comes back when the editing ends; in the profile's column it never shows.
    #[test]
    fn the_mini_player_leaves_the_foot_to_the_delete_button_of_downloads() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let screen = DownloadsScreen::new(s.page_env(), s.cx.clone(), DlScenario::Mixed);
        s.show_downloads(screen, 0.0);
        let _ = s.frame(1000.0);
        assert!(s.elsewhere_shown(), "the page carries it");
        s.downloads().unwrap().set_editing(true);
        let _ = s.frame(1100.0);
        assert!(!s.elsewhere_shown(), "the delete button stands there");
        s.downloads().unwrap().set_editing(false);
        assert!(s.elsewhere_shown());
        // The profile opens only with no page in front: Downloads closes first, as in the window.
        assert!(s.back(1200.0));
        for step in 1..=10 {
            let _ = s.frame(1200.0 + f64::from(step) * 100.0);
        }
        assert!(s.downloads().is_none(), "Downloads is closed");
        assert!(s.open_settings(2210.0));
        assert!(!s.elsewhere_shown(), "nor over the profile");
    }

    /// Ctrl+A and Ctrl+C reach the text of an open log file only when no field has the keyboard and no player runs.
    #[test]
    fn copy_reaches_a_log_file_but_never_past_a_field_or_the_player() {
        use swiftly_text::TextInputEvent as E;
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        assert!(!s.page_text_event(&E::SelectAll), "the home page has none");
        assert!(s.open_settings(0.0));
        assert!(!s.page_text_event(&E::SelectAll), "nor has the profile");
        if let Some(Top::Settings(p)) = &mut s.top {
            p.open_log("a.log", "eins\nzwei");
            p.set_clipboard(Box::new(swiftly_text::MemoryClipboard::default()));
        }
        let _ = s.frame(1000.0);
        assert!(!s.page_text_event(&E::Copy), "nothing is marked");
        assert!(s.page_text_event(&E::SelectAll));
        assert!(s.page_text_event(&E::Copy));
        assert!(!s.page_text_event(&E::Paste), "it is no editor");
        // A right click reaches the text as well.
        let at = s
            .top_frame_of("logs-piece:0")
            .map(|[x, y, ..]| (x + 4.0, y + 4.0));
        let (x, y) = at.expect("the lines");
        assert!(s.secondary_click(x, y, 1100.0));
        assert!(s.back(1110.0), "closes the menu");
        assert!(matches!(&s.top, Some(Top::Settings(_))));

        // A field has the keyboard: the keys are the field's, as before.
        s.top_row.field.focused = true;
        assert!(!s.page_text_event(&E::SelectAll) && !s.page_text_event(&E::Copy));
        assert!(s.text_event(&E::SelectAll) && s.text_event(&E::Copy));
        s.top_row.field.focused = false;

        // The player: neither the field path nor the page takes them, so its own keys stay as they are.
        s.player = Some(Box::new(PlayerScreen::new(
            env,
            s.cx.clone(),
            PlayerScenario::Playing,
            1000.0,
        )));
        assert!(!s.page_text_event(&E::SelectAll) && !s.page_text_event(&E::Copy));
        assert!(!s.text_event(&E::SelectAll) && !s.text_event(&E::Copy));
        assert_eq!(s.cursor(), swiftly_ui::Cursor::Arrow);
    }

    #[test]
    fn requests_first_frame_never_contains_the_previous_section() {
        let env = Env::new(Size::new(900.0, 560.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let _ = s.frame(1000.0);
        let mut old = PageScreen::new(s.page_env(), s.cx.clone(), PageKind::Genre, Scenario::Ready);
        old.open(1000.0);
        s.under.push(Top::Page(Box::new(old)));
        let mut root = PageScreen::new(
            s.page_env(),
            s.cx.clone(),
            PageKind::Requests,
            Scenario::Ready,
        );
        root.set_root(true);
        root.open(2000.0);
        s.top = Some(Top::Page(Box::new(root)));
        // Even a pending change of section cannot expose a different root.
        s.section_due = true;
        let (first, _) = s.frame(2020.0);
        assert_eq!(s.under.len(), 1);
        s.under.clear();
        let (alone, _) = s.frame(2020.0);
        assert_eq!(first.quads().len(), alone.quads().len());
        assert!(first.quads() == alone.quads(), "previous section leaked");
    }

    /// F-384: Ctrl+comma opens the profile over an open page too, as the click on the profile picture does; Back gives that
    /// page back as it was. A second press, a sheet over the page and the player leave everything as it is.
    #[test]
    fn the_settings_shortcut_opens_the_profile_over_an_open_page() {
        let settle = |s: &mut Suite, now: &mut f64| {
            for _ in 0..60 {
                *now += 16.7;
                let _ = s.frame(*now);
            }
        };
        let app = || {
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
            let mut s = Suite::new(env, Cx::deterministic());
            let mut now = 0.0;
            settle(&mut s, &mut now);
            (s, now)
        };
        let front = |s: &Suite| (s.top_kind(), s.form_open(), s.tab());
        for page in ["film", "series", "downloads"] {
            let (mut s, mut now) = app();
            match page {
                "film" => s.push_page(false, None, None, now),
                "series" => s.push_page(true, None, None, now),
                _ => {
                    let screen = s.downloads_page();
                    s.show(Top::Downloads(Box::new(screen)), now);
                }
            }
            settle(&mut s, &mut now);
            let before = (front(&s), s.under.len());
            assert!(s.top.is_some(), "{page}");

            assert!(s.open_settings(now), "{page}: the shortcut opens it");
            settle(&mut s, &mut now);
            assert_eq!(s.form_open(), Some("settings"), "{page}");
            assert!(!s.open_settings(now), "{page}: once is enough");
            assert_eq!(s.under.len(), before.1 + 1, "{page}: the page waits");

            assert!(s.back(now), "{page}");
            settle(&mut s, &mut now);
            assert_eq!((front(&s), s.under.len()), before, "{page}: back on it");
        }

        // The add sheet floats over the page: it is modal.
        let (mut s, now) = app();
        s.push_page(false, None, None, now);
        let mut sheet = s.downloads_page();
        sheet.set_sheet_only(true);
        s.under_sheet = s.top.replace(Top::Downloads(Box::new(sheet)));
        assert!(!s.open_settings(now), "not under a sheet");
        assert!(s.under_sheet.is_some() && s.under.is_empty());
    }

    fn window_app(size: Size, still: bool) -> (Suite, f64) {
        let mut env = Env::new(size, 1.0, Idiom::Desktop);
        env.reduce_motion = still;
        let mut s = Suite::new(env, Cx::deterministic());
        let mut now = 0.0;
        run(&mut s, &mut now, 60);
        (s, now)
    }

    fn run(s: &mut Suite, now: &mut f64, frames: usize) {
        for _ in 0..frames {
            *now += 16.7;
            let _ = s.frame(*now);
        }
    }

    fn press_at(s: &mut Suite, x: f32, y: f32, now: &mut f64) {
        s.pointer_move(x, y, *now);
        s.touch_down(x, y, *now);
        *now += 40.0;
        s.touch_up(x, y, *now);
        run(s, now, 60);
    }

    fn page_of(s: &mut Suite) -> &mut SettingsScreen {
        match &mut s.top {
            Some(Top::Settings(p)) => p,
            _ => panic!("the settings are in front"),
        }
    }

    /// The window opens by the shortcut, by a request from anywhere in the app and by the menu under the picture; it closes with
    /// the X, with Escape and with a click beside it. A click in it, also on empty ground, leaves it open.
    #[test]
    fn the_settings_window_opens_and_closes_every_way() {
        let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), false);
        let window = window_rows::window_rect(s.env.size);
        assert_eq!((window.w, window.h), metric::SIZE);
        type Way = fn(&mut Suite, &mut f64);
        let open: [(&str, Way); 3] = [
            ("shortcut", |s, now| {
                assert!(s.run_command("cmd.settings", *now));
            }),
            ("request", |_, _| {
                crate::settings_request::request_settings()
            }),
            ("menu", |s, now| {
                let [x, y, w, h] = s.top_row_frame_of("top.profile").expect("the picture");
                press_at(s, x + w / 2.0, y + h / 2.0, now);
                assert!(s.me.is_open());
                s.me.nav_key(NavKey::Escape);
                run(s, now, 30);
                press_at(s, x + w / 2.0, y + h / 2.0, now);
                let [x, y, w, h] = s.me.frame_of("me.settings").expect("Einstellungen");
                press_at(s, x + w / 2.0, y + h / 2.0, now);
            }),
        ];
        let close: [(&str, Way); 3] = [
            ("x", |s, now| {
                let [x, y, w, h] = s.top_frame_of("place:close").expect("the X");
                press_at(s, x + w / 2.0, y + h / 2.0, now);
            }),
            ("escape", |s, now| {
                let _ = s.nav_key(NavKey::Escape, true, *now);
                let _ = s.nav_key(NavKey::Escape, false, *now);
            }),
            ("beside", |s, now| press_at(s, 40.0, 450.0, now)),
        ];
        for (by, open) in open {
            for (way, close) in &close {
                open(&mut s, &mut now);
                run(&mut s, &mut now, 60);
                assert_eq!(s.form_open(), Some("settings"), "{by}");
                press_at(&mut s, window.x + 30.0, window.max_y() - 20.0, &mut now);
                assert_eq!(s.form_open(), Some("settings"), "{by}: a click in it");
                close(&mut s, &mut now);
                run(&mut s, &mut now, 60);
                assert_eq!(s.form_open(), None, "{by}, {way}");
                assert!(s.top_row_shown(), "{by}, {way}: the app is in front");
            }
        }
    }

    /// The gift stands in front of everything: the shortcut opens nothing behind it, and works again once it is gone.
    #[test]
    fn the_settings_shortcut_waits_for_the_gift() {
        let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), false);
        s.whats_new.show_offer(swiftly_support::look::Look::WINTER);
        run(&mut s, &mut now, 60);
        assert!(s.whats_new.open());
        assert!(!s.run_command("cmd.settings", now));
        assert!(!s.run_command("cmd.profile", now));
        run(&mut s, &mut now, 60);
        assert_eq!(s.form_open(), None, "nothing opened behind it");
        let _ = s.nav_key(NavKey::Escape, true, now);
        let _ = s.nav_key(NavKey::Escape, false, now);
        run(&mut s, &mut now, 60);
        assert!(!s.whats_new.open());
        assert!(s.run_command("cmd.settings", now));
    }

    /// Escape goes back one level: the menu, the page, then the window.
    #[test]
    fn escape_leaves_the_settings_window_one_level_at_a_time() {
        let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), false);
        assert!(s.open_settings(now));
        page_of(&mut s).open_page("subtitles");
        run(&mut s, &mut now, 60);
        let deep = |s: &Suite| s.top_frame_of("sub.style").is_some();
        let menu = s.top_frame_of("sub.style").expect("the style's menu");
        press_at(
            &mut s,
            menu[0] + menu[2] / 2.0,
            menu[1] + menu[3] / 2.0,
            &mut now,
        );
        assert!(s.top_frame_of("window.menu").is_some(), "the menu is open");
        let mut escape = |s: &mut Suite| {
            let _ = s.nav_key(NavKey::Escape, true, now);
            let _ = s.nav_key(NavKey::Escape, false, now);
            run(s, &mut now, 60);
        };
        escape(&mut s);
        assert!(s.top_frame_of("window.menu").is_none() && deep(&s));
        escape(&mut s);
        assert_eq!(s.form_open(), Some("settings"), "the page above");
        assert!(!deep(&s));
        escape(&mut s);
        assert_eq!(s.form_open(), None, "then the window");
    }

    /// The app stands dimmed behind the window and gets neither the pointer nor the wheel nor a click.
    #[test]
    fn the_app_behind_the_settings_window_stands_still() {
        let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), false);
        let (bare, _) = s.frame(now);
        let bare = bare.quads().len();
        assert!(s.open_settings(now));
        run(&mut s, &mut now, 60);
        let window = window_rows::window_rect(s.env.size);
        let picture = |s: &mut Suite, now: f64| {
            let (l, _) = s.frame(now);
            let scrim = l
                .quads()
                .iter()
                .position(|q| {
                    q.rect.w >= 1440.0
                        && q.rect.h >= 900.0
                        && (q.color.a - metric::SCRIM).abs() < 1e-3
                })
                .expect("the app is dimmed");
            (l.quads()[..scrim].to_vec(), l.quads()[scrim + 1..].to_vec())
        };
        let (behind, over) = picture(&mut s, now);
        assert!(
            behind.len() * 10 >= bare * 9,
            "the whole app is there: {} of {bare}",
            behind.len()
        );
        for q in &over {
            let r = q.rect;
            assert!(
                q.clip[2] <= window.max_x() + 1.0 || r.max_x() <= window.max_x() + 60.0,
                "nothing of the window beside it: {r:?}"
            );
        }
        s.pointer_move(700.0, 40.0, now);
        let _ = s.wheel_scroll(60.0, 700.0, 0.0, 300.0, now);
        run(&mut s, &mut now, 30);
        assert!(picture(&mut s, now).0 == behind, "it stands still");
    }

    /// With less motion the window only fades: its parts stand where they will stay from the first picture.
    #[test]
    fn with_less_motion_the_settings_window_only_fades() {
        for still in [true, false] {
            let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), still);
            let last = |s: &mut Suite, now: f64| {
                let (l, _) = s.frame(now);
                *l.quads().last().expect("a picture")
            };
            assert!(s.open_settings(now));
            let _ = s.frame(now);
            now += 33.0;
            let first = last(&mut s, now);
            run(&mut s, &mut now, 60);
            let rest = last(&mut s, now);
            assert_eq!(first.rect == rest.rect, still, "still: {still}");
            assert!(first.opacity < rest.opacity, "it fades: {still}");
        }
    }

    /// A small window gets a smaller settings window, never one that leaves it.
    #[test]
    fn a_small_app_window_keeps_the_settings_window_inside() {
        for (w, h) in [(700.0, 560.0), (900.0, 600.0), (1600.0, 700.0)] {
            let (mut s, mut now) = window_app(Size::new(w, h), false);
            assert!(s.open_settings(now));
            run(&mut s, &mut now, 60);
            let r = window_rows::window_rect(s.env.size);
            assert!(r.x >= metric::MARGIN && r.max_x() <= w - metric::MARGIN + 0.1);
            for key in ["place:close", "col:account", "col:help", "go:account-add"] {
                let [x, y, fw, fh] = s
                    .top_frame_of(key)
                    .unwrap_or_else(|| panic!("{key} at {w}"));
                assert!(
                    x >= r.x && x + fw <= r.max_x() + 0.1,
                    "{key} at {w}: {x} {fw}"
                );
                assert!(y >= r.y - 0.1, "{key} at {w}: {y} {fh}");
            }
        }
    }

    /// The support page takes the place of the settings window: nothing of the window looks out behind it, and it is back once
    /// the page closes.
    #[cfg(feature = "share")]
    #[test]
    fn the_settings_step_aside_for_the_support_page() {
        for still in [false, true] {
            let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), still);
            assert!(s.open_settings(now));
            run(&mut s, &mut now, 60);
            let r = window_rows::window_rect(s.env.size);
            let drawn = |s: &mut Suite, now: f64| {
                s.frame(now).0.quads().iter().any(|q| {
                    (q.rect.x - r.x).abs() < 1.0
                        && (q.rect.y - r.y).abs() < 1.0
                        && (q.rect.w - r.w).abs() < 1.0
                        && (q.rect.h - r.h).abs() < 1.0
                })
            };
            assert!(drawn(&mut s, now), "the window stands there");
            let dir = crate::testdir::TestDir::new("swiftly-suite-support-aside");
            let settings =
                Arc::new(swiftly_settings::JsonFileStore::open(dir.join("s.json")).expect("store"));
            let mut page = crate::share_window::SupportWindow::new(s.env, s.cx.clone(), settings);
            let link = crate::share_link::ScriptedConnect::default();
            page.open(Box::new(link), "Mara", now, 1_798_000_000.0);
            s.support_page = Some(page);
            run(&mut s, &mut now, 90);
            assert!(!drawn(&mut s, now), "it looks out behind the support page");
            s.support_page.as_mut().expect("the page").close();
            run(&mut s, &mut now, 90);
            assert!(drawn(&mut s, now), "it is back");
            assert_eq!(s.form_open(), Some("settings"));
        }
    }

    /// "Konto hinzufügen" under the picture opens the sign-in in the settings window; back leads to "Konto".
    #[test]
    fn add_account_of_the_profile_menu_stands_in_the_settings_window() {
        let (mut s, mut now) = window_app(Size::new(1440.0, 900.0), false);
        s.me.open(s.top_row.face_place(), s.people());
        run(&mut s, &mut now, 30);
        let [x, y, w, h] = s.me.frame_of("me.add").expect("the row");
        press_at(&mut s, x + w / 2.0, y + h / 2.0, &mut now);
        assert!(matches!(&s.top, Some(Top::Login(_))));
        assert!(s.window_page(), "inside the window");
        assert!(s.back(now));
        run(&mut s, &mut now, 60);
        assert_eq!(s.form_open(), Some("settings"));
    }

    /// A page pushed over the open Settings panel (Profile > "Meine Anfragen", the management pages) keeps the profile
    /// row selected: the sidebar follows the panel underneath, not the tab behind it.
    #[test]
    fn a_page_opened_from_settings_keeps_settings_selected() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        assert!(s.open_settings(0.0));
        s.resync_nav();
        assert_eq!(s.selected(), Selected::Settings);
        // The same push as `check_seerr` makes for the requests page.
        let mut page = Top::Page(Box::new(PageScreen::new(
            env,
            s.cx.clone(),
            PageKind::Genre,
            Scenario::Ready,
        )));
        on_top!(&mut page, p => p.open(100.0));
        let prev = s.top.take().expect("the settings panel");
        s.under.push(prev);
        s.top = Some(page);
        s.resync_nav();
        assert_eq!(s.selected(), Selected::Settings, "page over Settings");
        // Back to the panel and then closed: the tab row is selected again.
        let page = s.top.take();
        drop(page);
        s.top = s.under.pop();
        s.resync_nav();
        assert_eq!(s.selected(), Selected::Settings, "panel again");
    }

    /// F-271: a title opened from "Anfragen" keeps that row selected, also when Requests was opened over another section.
    #[test]
    fn a_title_opened_from_requests_keeps_requests_selected() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let page = |s: &Suite, kind: PageKind, root: bool| {
            let mut p = PageScreen::new(s.page_env(), s.cx.clone(), kind, Scenario::Ready);
            p.set_root(root);
            p.open(0.0);
            Top::Page(Box::new(p))
        };
        assert!(!s.requests_in_front(), "Start");
        s.top = Some(page(&s, PageKind::Requests, true));
        assert!(s.requests_in_front(), "Requests itself");
        // A title page over it, then a second one from "Ähnliche Titel".
        for _ in 0..2 {
            let next = page(&s, PageKind::Genre, false);
            let prev = s.top.replace(next).expect("the page before");
            s.under.push(prev);
            assert!(s.requests_in_front(), "a title over Requests");
        }
        let _ = s.frame(1000.0);
        assert!(crate::desk::side().requests_front, "the sidebar is told");
        // "Meine Anfragen" from the profile is no section: the profile row stays selected there.
        s.under.clear();
        s.top = None;
        assert!(s.open_settings(2000.0));
        let settings = s.top.take().expect("the settings panel");
        s.under.push(page(&s, PageKind::Requests, true));
        s.under.push(settings);
        s.top = Some(page(&s, PageKind::Requests, false));
        assert!(!s.requests_in_front(), "a page over Settings");
    }

    /// F-80: a title opened from "Anfragen" is gone when another row is clicked, and "Anfragen" does not come up again
    /// on the row of the tab it was opened over.
    #[test]
    fn a_row_leaves_requests_and_the_title_opened_from_it() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        let requests = |s: &mut Suite| {
            for root in [true, false] {
                let kind = if root {
                    PageKind::Requests
                } else {
                    PageKind::Genre
                };
                let mut p = PageScreen::new(s.page_env(), s.cx.clone(), kind, Scenario::Ready);
                p.set_root(root);
                p.open(0.0);
                if let Some(prev) = s.top.replace(Top::Page(Box::new(p))) {
                    s.under.push(prev);
                }
            }
        };
        assert!(s.goto_tab(4, 0.0));
        let _ = s.frame(1000.0);
        // The row of the tab behind: the Merkliste stands there.
        requests(&mut s);
        assert!(s.goto_tab(4, 2000.0));
        assert!(s.top.is_none() && s.under.is_empty(), "the Merkliste");
        let _ = s.frame(2100.0);
        assert_eq!(s.selected(), Selected::Watchlist);
        assert!(!crate::desk::side().requests_front);
        // Another row, then the Merkliste again: "Anfragen" was not kept in it.
        requests(&mut s);
        assert!(s.goto_tab(2, 3000.0));
        assert!(s.top.is_none(), "Serien");
        assert!(s.goto_tab(4, 4000.0));
        assert!(s.top.is_none() && s.under.is_empty(), "the Merkliste again");
    }

    /// The window draws on while a title is prepared for the player. Once the player is closed again it rests: nothing of the
    /// start is waited for any more.
    #[test]
    fn a_closed_player_leaves_no_wait_of_its_start_behind() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let dir = std::env::temp_dir().join(format!("swiftly-start-wait-{}", std::process::id()));
        let core = Arc::new(
            crate::store::open_in_config_dir(&dir, || {
                crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
            })
            .expect("the scripted core"),
        );
        let mut s = Suite::new(env, Cx::deterministic());
        let device = swiftly_images::Device::Mac;
        let loader = swiftly_images::ImageLoader::new(Arc::clone(&core.net), None, device);
        let hub = crate::hub::ImageHub::new(Box::new(loader), &s.cx, 1.0, device);
        let account = crate::home_data::account();
        s.live = Some(Rc::new(crate::live::Wiring::new(core, account, hub)));
        assert!(s.live_idle(1000.0));
        s.resume("film", 1000.0);
        assert!(s.wants_frame(), "the start is waited for");
        assert!(!s.live_idle(60_000.0), "however long it takes");
        // The answer opens the player (`poll_start`), and the viewer goes back at once.
        s.starting = None;
        let player = PlayerScreen::new(env, s.cx.clone(), PlayerScenario::Playing, 2000.0);
        s.show_player(player);
        assert!(!s.live_idle(2000.0));
        assert!(s.close_open_player(3000.0).is_some());
        assert!(s.live_idle(3000.0), "nothing is left to wait for");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F-633: a paused player stood still until the pointer moved when somebody else in the group pressed play.
    #[test]
    fn a_paused_player_is_still_stepped() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new(env, Cx::deterministic());
        assert!(!s.player_steps_unseen(), "no player, nothing to step");
        let player = PlayerScreen::new(env, s.cx.clone(), PlayerScenario::Playing, 0.0);
        s.show_player(player);
        let mut now = 0.0;
        while !s.now_playing().is_some_and(|p| p.playing) {
            now += 16.0;
            assert!(now < 20_000.0, "it plays");
            let _ = s.frame(now);
        }
        s.player_intent(swiftly_vm::PlayerIntent::TogglePlay, now);
        // Until everything of it rests.
        let began = now;
        while s.wants_frame() || s.now_playing().is_some_and(|p| p.playing) {
            now += 16.0;
            assert!(now - began < 60_000.0, "it rests");
            let _ = s.frame(now);
        }
        assert!(s.player_steps_unseen(), "the group may go on");
    }

    /// The app over a scripted server with somebody signed in, and its folder.
    fn signed_in(name: &str) -> (Suite, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(browse::transport(browse::Scenario::Ready, 9, false)))
        })
        .expect("the scripted core");
        let session = swiftly_jellyfin::Session {
            access_token: "t-anna".into(),
            user_id: "anna".into(),
            user_name: "anna".into(),
            server_url: "http://127.0.0.1:1".into(),
            kind: swiftly_jellyfin::ServerKind::Jellyfin,
        };
        let mut all = swiftly_accounts::load_bundles(&*core.secrets);
        swiftly_accounts::add_account(&mut all, swiftly_accounts::Account::new(session));
        swiftly_accounts::save_bundles(&*core.secrets, &all);
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let s = Suite::new_live(env, Cx::deterministic(), Arc::new(core));
        assert!(s.live.is_some(), "signed in");
        (s, dir)
    }

    /// The Downloads row needs the switch and the account's right to load. Whoever stands on the page when either goes lands
    /// on Start; the next person's right counts from their own answer.
    #[test]
    fn the_downloads_row_follows_the_switch_and_the_right() {
        use swiftly_rules::download_right::DownloadPermission;
        use swiftly_settings::{KeyValueStore, Value};
        let (mut s, dir) = signed_in("downloads-row");
        let mut now = 0.0;
        let switch = |on: bool| {
            let w = crate::live::current().expect("signed in");
            let _ = w.core.settings.set("downloadsAn", Value::Bool(on));
        };
        let right = |to: DownloadPermission| {
            let w = crate::live::current().expect("signed in");
            // The scripted server is not asked: the answer is set here.
            w.asked_right.set(true);
            *w.download_right.lock().expect("right") = to;
        };
        let row = |s: &mut Suite, now: &mut f64| {
            for _ in 0..90 {
                *now += 16.0;
                let _ = s.frame(*now);
            }
            crate::desk::mine().1
        };
        right(DownloadPermission::Unknown);
        assert!(!row(&mut s, &mut now), "off until switched on");
        switch(true);
        assert!(row(&mut s, &mut now), "switched on while the app runs");
        for gone in ["switch", "right"] {
            switch(true);
            right(DownloadPermission::Allowed);
            assert!(row(&mut s, &mut now));
            assert!(s.run_command("cmd.downloads", now));
            assert!(row(&mut s, &mut now));
            assert!(matches!(s.top, Some(Top::Downloads(_))));
            if gone == "switch" {
                switch(false);
            } else {
                right(DownloadPermission::Forbidden);
            }
            assert!(!row(&mut s, &mut now), "{gone}");
            assert!(s.top.is_none() && s.tab == 0, "{gone}: back on Start");
            assert!(!s.run_command("cmd.downloads", now), "{gone}: no shortcut");
        }
        // Another person comes in: nothing is known of their right yet, and that counts as allowed.
        s.reload_live();
        right(DownloadPermission::Unknown);
        assert!(row(&mut s, &mut now), "the last person's right is not kept");
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A start that comes to no player, refused by the server or ended without an answer: the strip says it in the very frame
    /// that finds out, goes again by itself, and nothing of the start is waited for after that.
    #[test]
    fn a_start_without_a_player_is_said_at_once_and_then_forgotten() {
        let (mut s, dir) = signed_in("start-refused");
        let mut now = 0.0;
        for refused in [true, false] {
            let _ = s.frame(now);
            let (answer, pending) = crate::login_screen::Pending::channel();
            s.starting = Some(pending);
            // Long after the press: only the answer is waited for.
            now += 60_000.0;
            assert!(s.frame(now).1 && !s.live_idle(now), "it is waited for");
            assert_eq!(s.hint_text(), None);
            if refused {
                let _ = answer.send(Err("refused".to_owned()));
            } else {
                drop(answer);
            }
            now += 16.0;
            let (_, more) = s.frame(now);
            assert!(s.starting.is_none() && s.player.is_none());
            assert!(s.hint_text().is_some(), "refused {refused}: it is said");
            assert!(more, "refused {refused}: the strip comes in");
            assert!(s.live_idle(now), "refused {refused}: nothing is due");
            // As the app draws: a frame when one is wanted, else a look four times a second.
            let began = now;
            let mut more = more;
            while s.hint_text().is_some() {
                assert!(now - began < 60_000.0, "refused {refused}: it stays");
                now += if more { 100.0 } else { 250.0 };
                more = s.frame(now).1;
            }
        }
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A server that answers as `before` until it is held. Then every request waits for the release and gets `after`.
    struct Turning {
        before: swiftly_net::MockTransport,
        after: swiftly_net::MockTransport,
        stage: std::sync::Mutex<Stage>,
        bell: std::sync::Condvar,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Stage {
        Before,
        Held,
        After,
    }

    impl Turning {
        fn set(&self, stage: Stage) {
            *self.stage.lock().expect("stage") = stage;
            self.bell.notify_all();
        }
    }

    impl crate::net::HostHttp for Turning {
        fn send(
            &self,
            request: swiftly_net::HttpRequest,
        ) -> Result<swiftly_net::HttpResponse, swiftly_net::ErrorKind> {
            use swiftly_net::HttpTransport as _;
            let mut stage = self.stage.lock().expect("stage");
            if *stage == Stage::Before {
                drop(stage);
                return futures_executor::block_on(self.before.send(request));
            }
            while *stage == Stage::Held {
                stage = self.bell.wait(stage).expect("stage");
            }
            drop(stage);
            futures_executor::block_on(self.after.send(request))
        }
    }

    /// Lets held requests go and stops the runtime, also when the test fails: a held one would keep it from ending.
    struct Release(Arc<Turning>, Option<tokio::runtime::Runtime>);

    impl Drop for Release {
        fn drop(&mut self) {
            self.0.set(Stage::After);
            if let Some(runtime) = self.1.take() {
                runtime.shutdown_background();
            }
        }
    }

    /// Start asks again once the player is closed. An answer that comes long after that, with no input and no start still
    /// waited for, is drawn by itself.
    #[test]
    fn an_answer_after_the_closed_player_shows_by_itself() {
        let (mut s, dir) = signed_in("late-start-page");
        let film = r#"{"Items":[{"Id":"late","Name":"Spätlese","Type":"Movie","RunTimeTicks":54000000000,"ImageTags":{},"UserData":{"PlaybackPositionTicks":9000000000,"PlayedPercentage":17.0,"Played":false}}],"TotalRecordCount":1}"#;
        let views = r#"{"Items":[{"Id":"lib-movies","Name":"Filme","Type":"CollectionFolder","CollectionType":"movies"}],"TotalRecordCount":1}"#;
        let none = r#"{"Items":[],"TotalRecordCount":0}"#;
        let server = Arc::new(Turning {
            before: crate::home_data::transport(Scenario::Ready),
            after: swiftly_net::MockTransport::new()
                .route("UserViews", 200, views)
                .route("UserItems/Resume", 200, film)
                .route("Shows/NextUp", 200, none)
                .route("/Items", 200, none),
            stage: std::sync::Mutex::new(Stage::Before),
            bell: std::sync::Condvar::new(),
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .expect("runtime");
        let net = crate::net::AppTransport::Host(
            Arc::clone(&server) as Arc<dyn crate::net::HostHttp>,
            runtime.handle().clone(),
        );
        let _release = Release(Arc::clone(&server), Some(runtime));
        let _ = s.frame(0.0);
        let home = crate::home_data::home_vm_through(net);
        s.home = HomeScreen::over(s.env, s.cx.clone(), home);
        let _ = s.frame(16.0);
        // The rows of Start that stand on the page.
        let stands = |s: &Suite, id: &str| s.home.frame_of(&format!("rail-row:{id}")).is_some();
        let rails = s.home.vm().rails();
        let rows: Vec<String> = (rails.rails.iter().map(|r| r.id.clone()))
            .filter(|id| stands(&s, id))
            .collect();
        assert!(rows.len() > 1, "Start has its rows: {rows:?}");
        let player = PlayerScreen::new(s.env, s.cx.clone(), PlayerScenario::Playing, 1000.0);
        s.show_player(player);
        let _ = s.frame(1000.0);
        server.set(Stage::Held);
        assert!(s.close_open_player(2000.0).is_some());

        // The request goes out, and its answer takes a minute.
        let _ = s.frame(2016.0);
        let mut now = 62_000.0;
        let (_, mut more) = s.frame(now);
        assert!(s.live_idle(now), "neither the start nor an input holds it");
        assert!(rows.iter().all(|id| stands(&s, id)), "still the old rows");
        server.set(Stage::After);
        let began = std::time::Instant::now();
        // One film is all the server has left: rows go.
        while rows.iter().all(|id| stands(&s, id)) {
            assert!(began.elapsed().as_secs() < 20, "the answer never shows");
            now += if more { 16.0 } else { 250.0 };
            more = s.frame(now).1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F-282: Live TV is left for good: neither the row of the tab it was opened over nor a later visit there shows it.
    #[test]
    fn a_row_leaves_live_tv() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.5, Idiom::Desktop);
        let dir = std::env::temp_dir().join(format!("swiftly-leave-live-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let tv = std::sync::Arc::new(
            core.live_tv(
                &crate::home_data::account(),
                std::sync::Arc::new(crate::player_screen::SimEngine::default()),
                std::sync::Arc::new(crate::player_screen::NoReports),
                Vec::new(),
                Vec::new(),
            )
            .expect("live tv"),
        );
        let mut s = Suite::new(env, Cx::deterministic());
        // What "cmd.live_tv" does once the server offers Live TV.
        let live = |s: &mut Suite, now: f64| {
            s.parked[s.tab] = s.top.take();
            let page = crate::live_page::LivePage::new(
                s.env,
                s.cx.clone(),
                std::sync::Arc::clone(&tv),
                crate::live_page::Mode::Guide,
            );
            s.show(Top::Live(Box::new(page)), now);
        };
        let _ = s.frame(0.0);
        live(&mut s, 1000.0);
        assert!(s.goto_tab(1, 2000.0));
        assert!(s.top.is_none(), "Filme");
        assert!(s.goto_tab(0, 3000.0));
        assert!(s.top.is_none(), "Start, not Live TV");
        // The row of the tab Live TV was opened over, also with "Anfragen" opened from Live TV.
        live(&mut s, 4000.0);
        assert!(s.goto_tab(0, 5000.0));
        assert!(s.top.is_none(), "Start again");
        live(&mut s, 6000.0);
        let mut p = PageScreen::new(
            s.page_env(),
            s.cx.clone(),
            PageKind::Requests,
            Scenario::Ready,
        );
        p.set_root(true);
        let live_page = s.top.replace(Top::Page(Box::new(p))).expect("Live TV");
        s.under.push(live_page);
        assert!(s.goto_tab(0, 7000.0));
        assert!(s.top.is_none() && s.under.is_empty(), "both are left");
        // Over the open profile it is as wide as over Start.
        let edges = |s: &mut Suite, now: f64| -> Vec<(String, f32)> {
            let page = crate::live_page::LivePage::new(
                s.env,
                s.cx.clone(),
                std::sync::Arc::clone(&tv),
                crate::live_page::Mode::Guide,
            );
            s.show(Top::Live(Box::new(page)), now);
            let _ = s.frame(now + 1000.0);
            let _ = s.frame(now + 2000.0);
            let nodes = s.a11y_nodes().1;
            nodes
                .into_iter()
                .filter_map(|n| n.bounds.map(|b| (n.label, b[0] + b[2])))
                .collect()
        };
        let want = edges(&mut s, 8000.0);
        assert!(s.goto_tab(0, 11_000.0));
        assert!(s.open_settings(12_000.0));
        let _ = s.frame(14_000.0);
        let got = edges(&mut s, 15_000.0);
        assert_eq!(got, want, "Live TV over the profile");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An update from 1.1.1 with two people signed in: "Was ist neu" came over "Wer schaut?" and counted as seen.
    /// Green: `cargo test -p swiftly-desktop what_is_new_waits`. Red: the same after
    /// `perl -pi -e 's/\|\| self\.who\.is_some\(\)$/|| false/' crates/swiftly-desktop/src/suite.rs`.
    #[test]
    fn what_is_new_waits_until_somebody_is_chosen() {
        // 21 September 2026, in no season, and 25 December 2026 at noon, in the window of the Christmas gift.
        for (day, gift) in [(1_790_000_000.0, false), (1_798_200_000.0, true)] {
            crate::looks_panel::TEST_NOW.with(|t| t.set(Some(day)));
            the_sheet_waits(day, gift);
        }
        crate::looks_panel::TEST_NOW.with(|t| t.set(None));
    }

    fn the_sheet_waits(day: f64, gift: bool) {
        use swiftly_l10n::whats_new::LAST_SEEN_KEY;
        use swiftly_settings::KeyValueStore as _;
        let dir =
            std::env::temp_dir().join(format!("swiftly-new-who-{}-{day}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = dir.join("s.json");
        let start = || {
            let settings =
                Arc::new(swiftly_settings::JsonFileStore::open(file.clone()).expect("store"));
            let card =
                crate::support_card::SupportCard::new(Arc::clone(&settings), 1_790_000_000.0);
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
            let mut s = Suite::new(env, Cx::deterministic());
            for i in 0..90 {
                let _ = s.frame(f64::from(i) * 16.0);
            }
            assert!(s.home.loaded(), "Start stands behind the cover");
            s.support = Some((card, false));
            (s, settings)
        };
        let seen = |settings: &swiftly_settings::JsonFileStore| match settings.get(LAST_SEEN_KEY) {
            Some(swiftly_settings::Value::Str(v)) => v,
            other => panic!("no version: {other:?}"),
        };
        let asks = |s: &mut Suite| {
            let people = ["ada", "bo"].map(|name| crate::who_cover::Person {
                key: name.to_owned(),
                name: name.to_owned(),
                address: None,
                active: name == "ada",
                server: "demo".to_owned(),
            });
            s.who = Some(crate::who_cover::WhoCover::new(
                Suite::profile_env(s.env),
                s.cx.clone(),
                people.into(),
                "demo",
                None,
                None,
            ));
        };
        let stands = |s: &mut Suite, from: f64| {
            for i in 0..20 {
                s.pump_whats_new(from + f64::from(i) * 500.0);
            }
        };
        let (mut s, settings) = start();
        settings
            .set(
                LAST_SEEN_KEY,
                swiftly_settings::Value::Str("1.1.1".to_owned()),
            )
            .expect("stored");
        asks(&mut s);
        stands(&mut s, 2000.0);
        assert!(!s.whats_new.open(), "over the choice");
        assert_eq!(seen(&settings), "1.1.1", "seen without being shown");
        drop((s, settings));
        // Closed during the choice: the next start still has it, once somebody is chosen.
        let (mut s, settings) = start();
        asks(&mut s);
        stands(&mut s, 2000.0);
        assert!(!s.whats_new.open());
        s.who = None;
        stands(&mut s, 20_000.0);
        assert!(s.whats_new.open(), "on Start after the choice");
        assert_eq!(seen(&settings), whats_new_version());
        drop((s, settings));
        // Seen once. In its season the gift is next, and it waits for the choice as well.
        let (mut s, _settings) = start();
        asks(&mut s);
        stands(&mut s, 2000.0);
        assert!(
            !s.whats_new.open() && !s.gift.presented(),
            "gift over the choice"
        );
        s.who = None;
        stands(&mut s, 20_000.0);
        assert_eq!(
            matches!(
                s.gift.stage(),
                Some(swiftly_support::gift_flow::GiftStage::Offer(_))
            ),
            gift,
            "the offer, in its season only"
        );
        assert_eq!(s.whats_new.open(), gift, "\"Was ist neu\" comes once");
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The window of a person who opens titles and sections with real clicks in the sidebar.
    struct Clicks {
        s: Suite,
        now: f64,
        tv: Arc<crate::live_tv::LiveTv>,
        dir: std::path::PathBuf,
    }

    impl Clicks {
        fn new(name: &str) -> Clicks {
            let dir =
                std::env::temp_dir().join(format!("swiftly-f474-{name}-{}", std::process::id()));
            let core = crate::store::open_in_config_dir(&dir, || {
                crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
            })
            .expect("the scripted core");
            let tv = core
                .live_tv(
                    &crate::home_data::account(),
                    Arc::new(crate::player_screen::SimEngine::default()),
                    Arc::new(crate::player_screen::NoReports),
                    Vec::new(),
                    Vec::new(),
                )
                .expect("live tv");
            crate::sidebar_width::restore(false);
            crate::desk::set_mine(true, true);
            let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
            let mut c = Clicks {
                s: Suite::new(env, Cx::deterministic()),
                now: 0.0,
                tv: Arc::new(tv),
                dir,
            };
            c.run(1200.0);
            c
        }

        fn run(&mut self, ms: f64) {
            let end = self.now + ms;
            while self.now < end {
                self.now += 1000.0 / 60.0;
                let _ = self.s.frame(self.now);
            }
        }

        /// The sidebar row whose name begins with `name`, clicked where it is drawn.
        fn row(&mut self, name: &str) {
            fn find(nodes: &[swiftly_ui::a11y::A11yNode], name: &str) -> Option<[f32; 4]> {
                nodes.iter().find_map(|n| {
                    n.bounds
                        .filter(|b| b[0] < 220.0 && b[2] < 240.0 && n.label.starts_with(name))
                        .or_else(|| find(&n.children, name))
                })
            }
            let nodes = self.s.a11y_nodes().1;
            let [x, y, w, h] = find(&nodes, name).unwrap_or_else(|| panic!("no row {name}"));
            let (x, y) = (x + w / 2.0, y + h / 2.0);
            self.s.touch_down(x, y, self.now);
            self.s.touch_up(x, y, self.now + 40.0);
            self.now += 60.0;
            self.run(1500.0);
        }

        /// The sidebar rows that are drawn as the chosen one.
        fn marked_rows(&self) -> Vec<String> {
            fn find(nodes: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<String>) {
                for n in nodes {
                    if n.role == swiftly_ui::a11y::Role::Tab
                        && n.selected == Some(true)
                        && n.bounds.is_some_and(|b| b[0] < 220.0 && b[2] < 240.0)
                    {
                        out.push(n.label.clone());
                    }
                    find(&n.children, out);
                }
            }
            let mut out = Vec::new();
            find(&self.s.a11y_nodes().1, &mut out);
            out
        }

        /// The newest bookmark of the sidebar, clicked; its id.
        fn bookmark(&mut self) -> String {
            self.bookmark_at(0)
        }

        fn bookmark_at(&mut self, at: usize) -> String {
            let mark = crate::desk::side().bookmarks[at].clone();
            self.row(&mark.title);
            assert!(self.title(), "the bookmark's page");
            assert_eq!(crate::desk::side().mark.as_ref(), Some(&mark.id));
            mark.id
        }

        /// A title of a row on Start.
        fn rail(&mut self) {
            let tile = (self.s.home.vm().rails().rails.iter())
                .flat_map(|r| r.tiles.iter())
                .next()
                .cloned();
            assert!(tile.is_some(), "a tile on Start");
            self.s.push(tile, self.now);
            self.run(1500.0);
            assert!(self.title(), "the title's page");
        }

        /// What "cmd.live_tv" does once the server offers Live TV.
        fn live(&mut self) {
            if self.s.back_to_downloads() {
                self.s.leave_page();
            }
            if !matches!(self.s.top, Some(Top::Settings(_) | Top::Login(_))) {
                self.s.parked[self.s.tab] = self.s.top.take();
            }
            self.s.drop_panels_below();
            self.s.slide = None;
            self.s.form = None;
            let page = crate::live_page::LivePage::new(
                self.s.env,
                self.s.cx.clone(),
                Arc::clone(&self.tv),
                crate::live_page::Mode::Guide,
            );
            self.s.show(Top::Live(Box::new(page)), self.now);
            self.run(1500.0);
            assert!(matches!(self.s.top, Some(Top::Live(_))));
        }

        fn command(&mut self, cmd: &str) {
            let _ = self.s.run_command(cmd, self.now);
            self.run(1500.0);
        }

        /// "Anfragen", as its row opens it over what is in front.
        fn requests(&mut self) {
            let kind = PageKind::Requests;
            let mut p =
                PageScreen::new(self.s.page_env(), self.s.cx.clone(), kind, Scenario::Ready);
            p.set_root(true);
            p.open(self.now);
            self.s.requests_at = self.s.trail[self.s.tab].len();
            if let Some(prev) = self.s.top.replace(Top::Page(Box::new(p))) {
                self.s.under.push(prev);
            }
            self.s.slide = None;
            self.s.form = None;
            self.run(1500.0);
        }

        /// Opens a section by its name, "" opens none.
        fn section(&mut self, name: &str) {
            match name {
                "Live TV" => self.live(),
                "Downloads" => self.command("cmd.downloads"),
                "Anfragen" => self.requests(),
                _ => {}
            }
        }

        fn start_is_clean(&self) -> bool {
            self.s.top.is_none()
                && self.s.under.is_empty()
                && self.s.parked[0].is_none()
                && self.s.parked_under[0].is_empty()
                && self.s.trail[0].is_empty()
                && self.s.selected() == Selected::Tab(0)
                && crate::desk::side().mark.is_none()
        }

        fn state(&self) -> String {
            format!(
                "page {}, under {}, kept {}, trail {}, mark {:?}",
                self.s.top.is_some(),
                self.s.under.len(),
                self.s.parked[0].is_some(),
                self.s.trail[0].len(),
                crate::desk::side().mark
            )
        }

        fn back(&mut self) {
            assert!(self.s.back(self.now));
            self.run(1500.0);
        }

        /// Whether a title's page is in front.
        fn title(&self) -> bool {
            matches!(self.s.top, Some(Top::Detail(_) | Top::Series(_)))
        }

        /// Start itself is in front, its row is the marked one and nothing waits behind it.
        fn on_start(&self, why: &str) {
            assert!(self.s.top.is_none(), "{why}: a page lies over Start");
            assert!(self.s.under.is_empty(), "{why}: a page waits under Start");
            assert!(self.s.parked[0].is_none(), "{why}: a page is kept in Start");
            assert_eq!(self.s.selected(), Selected::Tab(0), "{why}");
            assert_eq!(crate::desk::side().mark, None, "{why}");
        }
    }

    impl Drop for Clicks {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A film opened from the sidebar's Merkliste is over once a section and then a row is clicked: the section takes
    /// the mark, and Start is Start again, not the film.
    #[test]
    fn a_bookmark_does_not_come_back_after_a_section() {
        let mut c = Clicks::new("Merkliste");
        for section in ["Live TV", "Downloads", "Anfragen"] {
            for next in [None, Some("Serien"), Some("Merkliste"), Some("Downloads")] {
                for shortcut in [false, true] {
                    let why = format!("{section}, {next:?}, shortcut {shortcut}");
                    c.bookmark();
                    match section {
                        "Live TV" => c.live(),
                        "Downloads" => c.command("cmd.downloads"),
                        _ => c.requests(),
                    }
                    assert_eq!(crate::desk::side().mark, None, "{why}: still marked");
                    match next {
                        Some(row) if !shortcut && row != "Downloads" => c.row(row),
                        Some("Serien") => c.command("cmd.series"),
                        Some("Merkliste") => c.command("cmd.watchlist"),
                        Some(_) => c.command("cmd.downloads"),
                        None => {}
                    }
                    assert!(!c.title(), "{why}: the film after the second click");
                    if shortcut {
                        c.command("cmd.start");
                    } else {
                        c.row("Start");
                    }
                    c.on_start(&why);
                }
            }
        }
    }

    /// A film of the Merkliste opened over "Anfragen" leaves with it: the row clicked next is the marked one. Its mark stayed
    /// behind, and from then on no row was marked, on any page.
    #[test]
    fn no_mark_stays_behind_after_requests() {
        let mut c = Clicks::new("requests");
        for row in ["Start", "Filme", "Serien"] {
            c.requests();
            c.bookmark();
            c.row(row);
            assert_eq!(crate::desk::side().mark, None, "{row}");
            assert_eq!(c.marked_rows(), [row], "{row}");
        }
    }

    /// Clicks anywhere, thousands of them in an order nobody would write down: whenever a section stands in front with nothing
    /// over it, its row is the one that is marked.
    #[test]
    fn the_row_of_the_page_in_front_is_marked_whatever_was_clicked() {
        let steps = std::env::var("SWIFTLY_CLICKS").map_or(250, |n| n.parse().expect("a number"));
        let mut wrong = Vec::new();
        for seed in 1..=4_u64 {
            let mut c = Clicks::new("anywhere");
            let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut roll = move |n: usize| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice % n as u64) as usize
            };
            let mut way: Vec<String> = Vec::new();
            for _ in 0..steps {
                fn all(nodes: &[swiftly_ui::a11y::A11yNode], out: &mut Vec<(String, [f32; 4])>) {
                    for n in nodes {
                        if let Some(b) = n.bounds.filter(|b| b[2] > 0.0 && b[3] > 0.0) {
                            out.push((n.label.clone(), b));
                        }
                        all(&n.children, out);
                    }
                }
                let what = match roll(12) {
                    0 | 1 => {
                        let _ = c.s.back(c.now);
                        "Back".to_owned()
                    }
                    2 => {
                        let _ = c.s.open_settings(c.now);
                        "Settings".to_owned()
                    }
                    3 => {
                        if c.s.top.is_none() {
                            c.requests();
                        }
                        "Anfragen".to_owned()
                    }
                    _ => {
                        let mut nodes = Vec::new();
                        all(&c.s.a11y_nodes().1, &mut nodes);
                        // Half of the clicks go into the sidebar, where the marks are.
                        if roll(2) == 0 {
                            nodes.retain(|(_, b)| b[0] < 220.0 && b[2] < 240.0);
                        }
                        if nodes.is_empty() {
                            continue;
                        }
                        let (name, b) = nodes.swap_remove(roll(nodes.len()));
                        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
                        c.s.pointer_move(x, y, c.now);
                        c.s.touch_down(x, y, c.now);
                        c.s.touch_up(x, y, c.now + 40.0);
                        name
                    }
                };
                c.now += 60.0;
                c.run([120.0, 500.0, 1200.0][roll(3)]);
                way.push(what);
                if c.s.top.is_some() || c.s.player.is_some() || c.s.tab > 2 {
                    continue;
                }
                // A window over the app stands without the rows.
                let mut nodes = Vec::new();
                all(&c.s.a11y_nodes().1, &mut nodes);
                if !nodes.iter().any(|(n, b)| n == "Serien" && b[0] < 220.0) {
                    continue;
                }
                let want = ["Start", "Filme", "Serien"][c.s.tab];
                let got = c.marked_rows();
                if got != [want] {
                    let from = way.len().saturating_sub(12);
                    wrong.push(format!(
                        "seed {seed}: {want} in front, marked {got:?}, {} after {:?}",
                        c.state(),
                        &way[from..]
                    ));
                    break;
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Back is the one way that leads to the film again; there its row is marked again.
    #[test]
    fn back_leads_to_the_bookmark_under_a_section() {
        let mut c = Clicks::new("back");
        for section in ["Live TV", "Downloads", "Anfragen", "Profil"] {
            let id = c.bookmark();
            match section {
                "Live TV" => c.live(),
                "Downloads" => c.command("cmd.downloads"),
                "Anfragen" => c.requests(),
                _ => {
                    assert!(c.s.open_settings(c.now));
                    c.run(1500.0);
                }
            }
            assert!(!c.title(), "{section} is in front");
            c.back();
            assert!(c.title(), "{section}: Back leads to the film");
            assert_eq!(crate::desk::side().mark, Some(id), "{section}");
            c.row("Start");
            c.on_start(section);
        }
    }

    /// One table: from a film (the Merkliste in the sidebar, a row on Start) or from no film, straight or with the
    /// profile or Live TV over it, to each tab: that tab is in front, its row is the marked one, and no bookmark comes back.
    #[test]
    fn every_way_from_a_film_leads_to_the_tab_that_was_clicked() {
        const TABS: [(&str, &str); 4] = [
            ("Start", "cmd.start"),
            ("Filme", "cmd.movies"),
            ("Serien", "cmd.series"),
            ("Suche", "cmd.search"),
        ];
        let mut wrong = Vec::new();
        for film in ["no film", "Merkliste", "Start"] {
            for over in ["nothing", "profile", "Live TV"] {
                for (i, (row, cmd)) in TABS.into_iter().enumerate() {
                    let mut c = Clicks::new("table");
                    match film {
                        "Merkliste" => drop(c.bookmark()),
                        "Start" => c.rail(),
                        _ => {}
                    }
                    match over {
                        "profile" => {
                            assert!(c.s.open_settings(c.now));
                            c.run(1500.0);
                        }
                        "Live TV" => c.live(),
                        _ => {}
                    }
                    // The profile covers the rows and the search is a field: there the shortcut is the way.
                    if over == "profile" || i == 3 {
                        c.command(cmd);
                    } else {
                        c.row(row);
                    }
                    // A film of Start waits in Start under a section (`a_title_of_start_waits_in_start`).
                    let waits = film == "Start" && over == "Live TV" && i == 0;
                    let tab = u8::try_from(i).expect("a tab");
                    let got = (
                        c.s.top.is_some(),
                        c.s.selected(),
                        crate::desk::side().mark.is_some(),
                    );
                    if got != (waits, Selected::Tab(tab), false) {
                        wrong.push(format!("{film}, {over}, {row}: {got:?}"));
                    }
                    if film == "Merkliste" {
                        c.command("cmd.start");
                        if c.s.top.is_some() || crate::desk::side().mark.is_some() {
                            wrong.push(format!("{film}, {over}, {row}, Start: the film again"));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Several films of the sidebar's Merkliste one after the other (the same one twice, too), also with a section
    /// between them, are all over once another row is clicked.
    #[test]
    fn several_bookmarks_do_not_come_back() {
        let mut wrong = Vec::new();
        for films in [&[0, 1, 2][..], &[0, 0]] {
            for between in ["", "Live TV", "Downloads", "Anfragen"] {
                for next in [
                    "",
                    "Serien",
                    "Merkliste",
                    "Live TV",
                    "Downloads",
                    "Anfragen",
                ] {
                    let mut c = Clicks::new("several");
                    for (n, film) in films.iter().enumerate() {
                        if n == 1 {
                            c.section(between);
                        }
                        c.bookmark_at(*film);
                    }
                    match next {
                        "Serien" | "Merkliste" => c.row(next),
                        _ => c.section(next),
                    }
                    let why = format!("{films:?}, between {between:?}, then {next:?}");
                    if !next.is_empty() && c.title() {
                        wrong.push(format!("{why}: a film is in front"));
                    }
                    c.row("Start");
                    if !c.start_is_clean() {
                        wrong.push(format!("{why}, Start: {}", c.state()));
                    }
                    c.command("cmd.movies");
                    c.command("cmd.start");
                    if !c.start_is_clean() {
                        wrong.push(format!("{why}, Start, Filme, Start: {}", c.state()));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// A film of Start under the profile, then a section, then Start: the film is in front as without the profile, or
    /// gone, but never kept unseen, where Back from the next title would lead to it.
    #[test]
    fn a_title_under_the_profile_is_not_kept_unseen() {
        let mut wrong = Vec::new();
        // "Anfragen" has no way in from the profile: only its row opens it, and the profile covers that.
        for film in ["Start", "Merkliste"] {
            for section in ["Live TV", "Downloads"] {
                for next in ["", "Serien", "Merkliste"] {
                    let mut c = Clicks::new("unseen");
                    if film == "Start" {
                        c.rail();
                    } else {
                        c.bookmark();
                    }
                    assert!(c.s.open_settings(c.now));
                    c.run(1500.0);
                    c.section(section);
                    let why = format!("{film}, profile, {section}, {next:?}");
                    if !next.is_empty() {
                        c.row(next);
                        if c.s.top.is_some() || !c.s.under.is_empty() {
                            wrong.push(format!("{why}: {}", c.state()));
                        }
                    }
                    c.command("cmd.start");
                    if film == "Merkliste" && c.title() {
                        wrong.push(format!("{why}, Start: {}", c.state()));
                    }
                    if c.s.top.is_none() && !c.s.under.is_empty() {
                        wrong.push(format!("{why}, Start, unseen: {}", c.state()));
                    }
                    if c.title() {
                        c.command("cmd.start");
                    }
                    // The next title and Back: Start again.
                    c.rail();
                    c.back();
                    if !c.start_is_clean() {
                        wrong.push(format!("{why}, Start, a title, Back: {}", c.state()));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }

    /// A film opened from a row on Start is a page of Start: it waits there under Live TV and Downloads and beside another tab
    /// ("Downloads is a section of its own: the pushed titles of this area wait behind it"). A second click closes it.
    #[test]
    fn a_title_of_start_waits_in_start() {
        let mut c = Clicks::new("rail");
        for next in [None, Some("Serien"), Some("Merkliste")] {
            c.rail();
            c.live();
            if let Some(row) = next {
                c.row(row);
                assert!(c.s.top.is_none(), "{next:?}");
                c.command("cmd.start");
            } else {
                c.row("Start");
            }
            assert!(c.title(), "{next:?}: the film waits in Start");
            c.row("Start");
            c.on_start("the second click");
        }
        for section in ["Live TV", "Downloads"] {
            c.rail();
            if section == "Live TV" {
                c.live();
            } else {
                c.command("cmd.downloads");
            }
            c.back();
            assert!(c.title(), "{section}: Back leads to the film");
            c.row("Start");
            c.on_start(section);
        }
    }

    /// F-478: a click on a row of the sidebar brings the title back that was left open in that section, as its key does.
    /// The click that follows, on the open section, closes it.
    #[test]
    fn a_click_brings_the_title_left_in_a_section_back() {
        let mut c = Clicks::new("click-back");
        for next in ["Filme", "Serien", "Merkliste"] {
            for shortcut in [false, true] {
                let why = format!("{next}, shortcut {shortcut}");
                c.rail();
                c.row(next);
                assert!(c.s.top.is_none(), "{why}: its own pages, none");
                if shortcut {
                    c.command("cmd.start");
                } else {
                    c.row("Start");
                }
                assert!(c.title(), "{why}: the film waits in Start");
                assert_eq!(c.s.selected(), Selected::Tab(0), "{why}");
                assert_eq!(c.s.trail[0].len(), 1, "{why}");
                c.row("Start");
                c.on_start(&why);
                assert!(c.start_is_clean(), "{why}: {}", c.state());
            }
        }
    }

    /// F-637: a title opened from Downloads belongs to Downloads. Its row leads back to the list, every other row leaves both
    /// behind, and Start is Start with the first click. A title left open in Start before that waits there as ever.
    #[test]
    fn a_title_opened_from_downloads_does_not_come_back_on_start() {
        let mut c = Clicks::new("from-downloads");
        for before in [false, true] {
            for next in [
                "Start",
                "Downloads",
                "Filme",
                "Merkliste",
                "Live TV",
                "Anfragen",
            ] {
                for shortcut in [false, true] {
                    let why = format!("before {before}, {next}, shortcut {shortcut}");
                    if before {
                        c.rail();
                    }
                    c.row("Downloads");
                    let tile = (c.s.home.vm().rails().rails.iter())
                        .flat_map(|r| r.tiles.iter())
                        .nth(1)
                        .cloned();
                    c.s.open_from_downloads(tile, c.now);
                    c.run(1500.0);
                    assert!(c.title(), "{why}: the title's page");
                    match (next, shortcut) {
                        ("Live TV", _) => c.live(),
                        ("Anfragen", _) => c.requests(),
                        ("Start", true) => c.command("cmd.start"),
                        ("Downloads", true) => c.command("cmd.downloads"),
                        ("Filme", true) => c.command("cmd.movies"),
                        ("Merkliste", true) => c.command("cmd.watchlist"),
                        (row, _) => c.row(row),
                    }
                    assert!(next == "Start" || !c.title(), "{why}: still the title");
                    if next == "Downloads" {
                        assert!(matches!(c.s.top, Some(Top::Downloads(_))), "{why}");
                    }
                    if next != "Start" {
                        c.row("Start");
                    }
                    if before {
                        assert!(c.title(), "{why}: the film left open in Start");
                        assert_eq!(c.s.trail[0].len(), 1, "{why}");
                        c.row("Start");
                    }
                    c.on_start(&why);
                    assert!(c.start_is_clean(), "{why}: {}", c.state());
                }
            }
        }
        // Back leads to the list, and from there to Start.
        c.row("Downloads");
        let tile = (c.s.home.vm().rails().rails.iter())
            .flat_map(|r| r.tiles.iter())
            .next()
            .cloned();
        c.s.open_from_downloads(tile, c.now);
        c.run(1500.0);
        assert_eq!(c.s.selected(), Selected::Downloads, "its row stays marked");
        c.back();
        assert!(
            matches!(c.s.top, Some(Top::Downloads(_))),
            "back to the list"
        );
        c.back();
        c.on_start("back twice");
    }

    /// The heading of a row on Start opens its library at the root, also with a title left open in that library.
    #[test]
    fn the_heading_of_a_row_opens_the_library_at_its_root() {
        let mut c = Clicks::new("heading");
        for (cmd, tab) in [("cmd.movies", 1), ("cmd.series", 2)] {
            c.command(cmd);
            c.s.open_page(PageKind::Genre, c.now);
            c.run(1500.0);
            assert!(c.s.top.is_some(), "{cmd}: a page in the library");
            c.row("Start");
            assert!(c.s.top.is_none() && c.s.parked[tab].is_some(), "{cmd}");
            c.s.home.tap_heading(tab == 2);
            c.run(1500.0);
            assert_eq!(c.s.tab, tab, "{cmd}");
            assert!(c.s.top.is_none(), "{cmd}: the library's root");
            assert!(
                c.s.parked[tab].is_none() && c.s.trail[tab].is_empty(),
                "{cmd}: nothing is kept unseen"
            );
        }
    }

    /// The sign-in of the first start is the whole window, also once its page is asked for again.
    #[test]
    fn the_first_sign_in_has_the_whole_window() {
        let dir = std::env::temp_dir().join(format!("swiftly-first-width-{}", std::process::id()));
        let core = crate::store::open_in_config_dir(&dir, || {
            crate::live::Core::open_with(Some(swiftly_net::MockTransport::new()))
        })
        .expect("the scripted core");
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut s = Suite::new_live(env, Cx::deterministic(), std::sync::Arc::new(core));
        for round in 0..3 {
            assert!(matches!(&s.top, Some(Top::Login(_))), "{round}");
            let mine = s.env_of(s.top.as_ref().unwrap());
            assert_eq!((mine.size.w, mine.window_nav), (1280.0, false), "{round}");
            let _ = s.frame(1000.0 * f64::from(round + 1));
            let page = LoginScreen::new(s.env, s.cx.clone(), Start::Kind);
            // With the old page still there, and without one.
            if round == 1 {
                s.top = None;
            }
            s.show(Top::Login(Box::new(page)), 1000.0 * f64::from(round + 1));
            let f = s.top_frame_of("kind:0").expect("the first kind");
            let row = s.top_frame_of("kind:1").unwrap_or(f);
            assert!(f[0] > 0.0 && row[0] + row[2] < 1280.0, "{round}: {f:?}");
            assert!(!s.sidebar_shown(), "{round}");
        }
        // One of its pages under another follows the window in full.
        let under = LoginScreen::new(s.env, s.cx.clone(), Start::Kind);
        s.under.push(Top::Login(Box::new(under)));
        s.set_env(Env::new(Size::new(1000.0, 700.0), 1.0, Idiom::Desktop));
        let front = s.top_frame_of("kind:0").expect("the page in front");
        s.top = s.under.pop();
        assert_eq!(s.top_frame_of("kind:0"), Some(front), "the page under it");
        crate::live::install(None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod add_account_tests {
    use super::*;
    use swiftly_jellyfin::ServerKind;
    use swiftly_uniffi::LoginFlowEntry;

    /// F-270: an Emby account asked for a sign-in without a name instead of who joins.
    #[test]
    fn a_second_account_opens_on_the_server_in_use_for_every_kind() {
        for kind in [
            ServerKind::Jellyfin,
            ServerKind::Emby,
            ServerKind::Swiftly,
            ServerKind::Plex,
        ] {
            let used = swiftly_vm::AccountRef {
                base_url: "http://one.example:8096".into(),
                user_id: "u1".into(),
                token: String::new(),
                server_kind: kind,
                device_id: "d".into(),
                plex_machine_id: None,
                plex_account_token: None,
                plex_is_local: None,
            };
            assert_eq!(
                add_account_entry(Some(used)),
                LoginFlowEntry::AddAccount {
                    server: "http://one.example:8096".into(),
                    kind,
                }
            );
        }
        assert_eq!(add_account_entry(None), LoginFlowEntry::AddServer);
    }
}
