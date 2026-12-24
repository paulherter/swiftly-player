//! **The page state of the Live TV tab.** One enum answers "what does the page show" for the portrait list and the
//! landscape guide alike, with every word already in the user's language. A shell switches over it and draws; it holds
//! no rule of its own (no "is the list empty", no "which line goes under the chips", no section titles).
//!
//! The channel count comes from the channel list itself (`PageInput::rows`), never from the guide window: the guide
//! window is empty until the programme answered, and a page that read it showed "0 channels" and an empty list for a
//! moment before the real rows arrived. A list that says `Rows` without a row to show is `Loading`.

use swiftly_l10n::{Arg, Translator};
use swiftly_livetv::GuideFailure;
use swiftly_livetv::guide_state::GuideState;

use crate::channels_vm::{ListView, SearchHits, failure_text};
use crate::player_menu::MenuSystem;

/// The channel rows a shell asks for and tells the core are on screen (the first screens' worth).
pub const WINDOW_ROWS: u32 = 40;
/// How many full hours the time row offers after "Jetzt".
pub const RAIL_HOURS: usize = 5;

/// One visible channel of the active group, in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRef {
    /// The channel id.
    pub id: String,
    /// Whether it is a favourite.
    pub favourite: bool,
}

/// One tick of the guide ruler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickRef {
    /// The instant (UTC ms).
    pub at: i64,
    /// Minute of the local hour (0 = a full hour).
    pub local_minute: u8,
    /// Ready text in the host zone (`21:00`).
    pub label: String,
}

/// Everything the page state is a function of.
#[derive(Debug, Clone)]
pub struct PageInput {
    /// The channel list's answer.
    pub list: ListView,
    /// The guide's answer.
    pub guide: GuideState,
    /// The visible channels of the active group, in display order.
    pub rows: Vec<RowRef>,
    /// The active group is "all".
    pub in_all_group: bool,
    /// The title of the active group.
    pub group_title: String,
    /// "Aktualisiert vor 2 Min." while the list is stale or offline.
    pub updated_text: Option<String>,
    /// What the search field holds.
    pub query: String,
    /// The programmes the search finds.
    pub hits: SearchHits,
    /// The channels the search finds in the whole list, best match first (`ChannelsState::search_rows`).
    pub found: Vec<String>,
    /// The guide's "now" (UTC ms).
    pub now: i64,
    /// The guide ruler.
    pub ticks: Vec<TickRef>,
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageState {
    /// Nothing to show yet: the shell draws its loading shapes. Never a page with zero rows.
    Loading,
    /// The channel rows, with the line under the chips and the time row.
    Rows(RowsPage),
    /// The search has hits.
    Search(SearchPage),
    /// The group (or the server) has no channel to show.
    Empty(Notice),
    /// Channels exist but every one is hidden.
    AllHidden(Notice),
    /// The search found nothing.
    NoSearchHits(Notice),
    /// No network and nothing cached.
    Offline(TroublePage),
    /// The load failed and nothing is cached.
    Error(TroublePage),
}

/// The rows of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowsPage {
    /// How many rows there are (always above 0).
    pub count: u32,
    /// The rows in blocks: one untitled block, or "Favoriten" and "Alle Sender".
    pub sections: Vec<Section>,
    /// The quiet line under the chips, when there is something to say.
    pub status: Option<Status>,
    /// "Jetzt" and the next full hours.
    pub rail: Vec<RailStop>,
}

/// A block of channel rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The block title; `None` for the single untitled block.
    pub title: Option<String>,
    /// The channels of the block, in order.
    pub channel_ids: Vec<String>,
}

/// The quiet line under the chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// What it says.
    pub text: String,
    /// The label of the refresh button next to it, when one belongs there.
    pub refresh_label: Option<String>,
}

/// One stop of the time row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailStop {
    /// The instant (UTC ms); `None` is "Jetzt".
    pub at: Option<i64>,
    /// The text: "Jetzt" or `21:00`.
    pub title: String,
}

/// The search result page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    /// The channels that matched, best match first.
    pub channel_ids: Vec<String>,
    /// "Sender".
    pub channels_title: String,
    /// "Sendungen".
    pub programmes_title: String,
    /// Programmes on air or later matched.
    pub has_programmes: bool,
}

/// Why a whole page is a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// The active group has no channel on air.
    Group,
    /// The server has no channel.
    NoChannels,
    /// Every channel is hidden.
    AllHidden,
    /// The search found nothing.
    NoSearchHits,
}

/// What the button of a notice does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeAction {
    /// Switch to the group "all".
    ShowAllChannels,
    /// Open "Sender bearbeiten".
    EditChannels,
    /// Fetch the list again.
    Refresh,
    /// Empty the search field.
    ClearSearch,
}

/// What an entry of a channel's menu (long press, right click) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelAction {
    /// Watch the channel.
    Tune,
    /// Add it to the favourites or take it out.
    Favourite,
    /// The page of the programme on air.
    Info,
    /// The programme of the channel.
    Programme,
    /// Hide the channel.
    Hide,
    /// Open "Sender bearbeiten", where a hidden channel is shown again.
    Edit,
}

/// One entry of a channel's menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelMenuEntry {
    /// What it does.
    pub action: ChannelAction,
    /// The words.
    pub label: String,
    /// The icon's name in the app's set, as Apple writes it.
    pub symbol: &'static str,
}

/// The menu of the channel `name`, the same on every system: `info` while there is a programme to tell about. The
/// televisions have "Sender bearbeiten" in the profile and nothing to open it from the guide, so it is left out there.
#[must_use]
pub fn channel_menu(
    tr: &Translator,
    name: &str,
    favourite: bool,
    info: bool,
    system: MenuSystem,
) -> Vec<ChannelMenuEntry> {
    let entry = |action, label, symbol| ChannelMenuEntry {
        action,
        label,
        symbol,
    };
    let mut menu = vec![
        entry(ChannelAction::Tune, tr.t("Einschalten"), "play.fill"),
        if favourite {
            entry(
                ChannelAction::Favourite,
                tr.t("Aus Favoriten"),
                "heart.slash",
            )
        } else {
            entry(ChannelAction::Favourite, tr.t("Zu Favoriten"), "heart")
        },
    ];
    if info {
        menu.push(entry(
            ChannelAction::Info,
            tr.t("Infos zur Sendung"),
            "info.circle",
        ));
    }
    menu.push(entry(
        ChannelAction::Programme,
        tr.t_args("Programm von %@", &[Arg::Str(name.to_owned())]),
        "list.bullet",
    ));
    menu.push(entry(
        ChannelAction::Hide,
        tr.t("Sender ausblenden"),
        "eye.slash",
    ));
    if !matches!(system, MenuSystem::AppleTv | MenuSystem::AndroidTv) {
        menu.push(entry(
            ChannelAction::Edit,
            tr.t("Sender bearbeiten"),
            "slider.horizontal.3",
        ));
    }
    menu
}

/// A whole-page notice with its way out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Which state it is.
    pub kind: NoticeKind,
    /// The headline.
    pub title: String,
    /// The sentence under it.
    pub text: String,
    /// What the button does.
    pub action: NoticeAction,
    /// The button's label.
    pub action_label: String,
    /// The button is a quiet one (the page has no better answer than trying again or clearing).
    pub action_quiet: bool,
}

/// The cause of a whole-page failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// No network.
    Unreachable,
    /// The answer could not be read.
    Unreadable,
    /// The server failed or refused.
    Server,
}

/// A whole-page failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TroublePage {
    /// The cause.
    pub trouble: Trouble,
    /// One sentence for it, in the user's language.
    pub text: String,
}

/// The page state for these inputs.
pub fn page_state(tr: &Translator, input: &PageInput) -> PageState {
    let count = u32::try_from(input.rows.len()).unwrap_or(u32::MAX);
    let cached = count > 0;
    match &input.list {
        // A search looks through every channel, so a chosen group without channels does not end it.
        ListView::EmptyGroup if !input.query.trim().is_empty() => rows_or_search(tr, input),
        ListView::Idle | ListView::Loading => PageState::Loading,
        // A list that says "rows" while there is no row to draw is still loading (no empty page, no "0 channels").
        ListView::Rows | ListView::BackOnline if !cached => PageState::Loading,
        ListView::Rows | ListView::BackOnline => rows_or_search(tr, input),
        ListView::Stale(_) | ListView::Offline { .. } if cached => rows_or_search(tr, input),
        ListView::Offline { .. } => PageState::Offline(trouble_page(tr, GuideFailure::Offline)),
        ListView::Stale(failure) | ListView::Failed(failure) => trouble_state(tr, *failure),
        ListView::EmptyGroup => PageState::Empty(Notice {
            kind: NoticeKind::Group,
            title: tr.t("Hier läuft gerade nichts"),
            text: tr.t_args(
                "In „%@“ läuft gerade kein Sender.",
                &[Arg::Str(input.group_title.clone())],
            ),
            action: NoticeAction::ShowAllChannels,
            action_label: tr.t("Alle Sender zeigen"),
            action_quiet: false,
        }),
        ListView::AllHidden => PageState::AllHidden(Notice {
            kind: NoticeKind::AllHidden,
            title: tr.t("Alle Sender ausgeblendet"),
            text: tr.t("Blende in „Sender bearbeiten“ wieder Sender ein."),
            action: NoticeAction::EditChannels,
            action_label: tr.t("Sender bearbeiten"),
            action_quiet: false,
        }),
        ListView::NoChannels => PageState::Empty(Notice {
            kind: NoticeKind::NoChannels,
            title: tr.t("Keine Sender"),
            text: tr.t("Dieser Server hat keine Sender. Richte im Server einen Tuner ein."),
            action: NoticeAction::Refresh,
            action_label: tr.t("Aktualisieren"),
            action_quiet: true,
        }),
    }
}

fn trouble_state(tr: &Translator, failure: GuideFailure) -> PageState {
    let page = trouble_page(tr, failure);
    if page.trouble == Trouble::Unreachable {
        PageState::Offline(page)
    } else {
        PageState::Error(page)
    }
}

fn trouble_page(tr: &Translator, failure: GuideFailure) -> TroublePage {
    TroublePage {
        trouble: match failure {
            GuideFailure::Offline => Trouble::Unreachable,
            GuideFailure::Unreadable => Trouble::Unreadable,
            _ => Trouble::Server,
        },
        text: failure_text(tr, failure),
    }
}

fn rows_or_search(tr: &Translator, input: &PageInput) -> PageState {
    if input.query.trim().is_empty() {
        return PageState::Rows(rows_page(tr, input));
    }
    let channel_ids = input.found.clone();
    let has_programmes = !input.hits.airing.is_empty() || !input.hits.later.is_empty();
    if channel_ids.is_empty() && !has_programmes && input.hits.waiting {
        return PageState::Loading;
    }
    if channel_ids.is_empty() && !has_programmes {
        return PageState::NoSearchHits(Notice {
            kind: NoticeKind::NoSearchHits,
            title: tr.t_args("Nichts gefunden zu „%@“", &[Arg::Str(input.query.clone())]),
            text: tr.t("Kein Sender und keine Sendung in den nächsten 12 Stunden."),
            action: NoticeAction::ClearSearch,
            action_label: tr.t("Suche löschen"),
            action_quiet: true,
        });
    }
    PageState::Search(SearchPage {
        channel_ids,
        channels_title: tr.t("Sender"),
        programmes_title: tr.t("Sendungen"),
        has_programmes,
    })
}

fn rows_page(tr: &Translator, input: &PageInput) -> RowsPage {
    RowsPage {
        count: u32::try_from(input.rows.len()).unwrap_or(u32::MAX),
        sections: sections(tr, &input.rows, input.in_all_group),
        status: status_line(tr, &input.list, &input.guide, input.updated_text.as_deref()),
        rail: rail(tr, input.now, &input.ticks),
    }
}

/// "Favoriten" and "Alle Sender" in the group "all" when it has favourites, else one untitled block.
pub fn sections(tr: &Translator, rows: &[RowRef], in_all_group: bool) -> Vec<Section> {
    let ids = |favourite: bool| -> Vec<String> {
        rows.iter()
            .filter(|r| r.favourite == favourite)
            .map(|r| r.id.clone())
            .collect()
    };
    if in_all_group && rows.iter().any(|r| r.favourite) {
        return vec![
            Section {
                title: Some(tr.t("Favoriten")),
                channel_ids: ids(true),
            },
            Section {
                title: Some(tr.t("Alle Sender")),
                channel_ids: ids(false),
            },
        ];
    }
    vec![Section {
        title: None,
        channel_ids: rows.iter().map(|r| r.id.clone()).collect(),
    }]
}

/// The quiet line beside rows: a stale or never fetched guide says so and offers a refresh, offline and a running
/// refresh say it, "Wieder online" shows for a moment after the network came back.
pub fn status_line(
    tr: &Translator,
    list: &ListView,
    guide: &GuideState,
    updated_text: Option<&str>,
) -> Option<Status> {
    let (text, refresh) = match guide {
        GuideState::Stale { fetched: 0, .. } => (tr.t("Noch nicht aktualisiert"), true),
        GuideState::Stale { .. } => (
            updated_text.map_or_else(|| tr.t("Noch nicht aktualisiert"), str::to_owned),
            true,
        ),
        GuideState::Offline { .. } => (tr.t("Kein Netz"), false),
        GuideState::Cached {
            refreshing: true, ..
        } => (tr.t("Wird aktualisiert"), false),
        _ if matches!(list, ListView::BackOnline) => (tr.t("Wieder online"), false),
        _ => return None,
    };
    Some(Status {
        text,
        refresh_label: refresh.then(|| tr.t("Aktualisieren")),
    })
}

/// "Jetzt" and the next [`RAIL_HOURS`] full hours after `now`.
pub fn rail(tr: &Translator, now: i64, ticks: &[TickRef]) -> Vec<RailStop> {
    let mut out = vec![RailStop {
        at: None,
        title: tr.t("Jetzt"),
    }];
    out.extend(
        ticks
            .iter()
            .filter(|t| t.at > now && t.local_minute == 0)
            .take(RAIL_HOURS)
            .map(|t| RailStop {
                at: Some(t.at),
                title: t.label.clone(),
            }),
    );
    out
}

/// The index of the day the window starts in: the last day that began at or before `origin`, else the first.
pub fn shown_day(day_starts: &[i64], origin: i64) -> Option<usize> {
    day_starts
        .iter()
        .rposition(|&d| d <= origin)
        .or(if day_starts.is_empty() { None } else { Some(0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_l10n::Locale;
    use swiftly_livetv::guide_state::GuideState as G;

    const NOW: i64 = 1_700_000_000_000;

    fn de() -> Translator {
        Translator::new(Locale::parse("de"))
    }

    fn row(id: &str, favourite: bool) -> RowRef {
        RowRef {
            id: id.into(),
            favourite,
        }
    }

    fn input(list: ListView, rows: Vec<RowRef>) -> PageInput {
        PageInput {
            list,
            guide: G::Live { fetched: NOW },
            rows,
            in_all_group: true,
            group_title: "Sport".into(),
            updated_text: None,
            query: String::new(),
            hits: SearchHits::default(),
            found: Vec::new(),
            now: NOW,
            ticks: Vec::new(),
        }
    }

    fn rows() -> Vec<RowRef> {
        vec![row("a", false), row("b", false)]
    }

    fn tick(at: i64, minute: u8, label: &str) -> TickRef {
        TickRef {
            at,
            local_minute: minute,
            label: label.into(),
        }
    }

    #[test]
    fn idle_and_loading_are_loading() {
        for list in [ListView::Idle, ListView::Loading] {
            assert_eq!(
                page_state(&de(), &input(list, Vec::new())),
                PageState::Loading
            );
        }
    }

    #[test]
    fn rows_say_how_many_they_are() {
        let PageState::Rows(page) = page_state(&de(), &input(ListView::Rows, rows())) else {
            panic!("rows expected");
        };
        assert_eq!(page.count, 2);
        assert_eq!(page.sections.len(), 1);
        assert_eq!(page.sections[0].title, None);
        assert_eq!(page.sections[0].channel_ids, ["a", "b"]);
        assert_eq!(page.status, None);
    }

    #[test]
    fn a_list_with_rows_but_no_row_to_show_is_loading_never_zero_channels() {
        // The guide window is empty until the programme answered; the page must not be read from it.
        for list in [ListView::Rows, ListView::BackOnline] {
            assert_eq!(
                page_state(&de(), &input(list, Vec::new())),
                PageState::Loading
            );
        }
        // And the other way: the guide has nothing yet, the list has its channels: the page has its rows.
        let mut i = input(ListView::Rows, rows());
        i.guide = G::Loading;
        assert!(matches!(page_state(&de(), &i), PageState::Rows(p) if p.count == 2));
    }

    #[test]
    fn favourites_and_all_channels_are_two_blocks_only_in_the_group_all() {
        let with_favourite = vec![row("a", false), row("b", true), row("c", false)];
        let PageState::Rows(page) =
            page_state(&de(), &input(ListView::Rows, with_favourite.clone()))
        else {
            panic!("rows expected");
        };
        let titles: Vec<_> = page.sections.iter().map(|s| s.title.as_deref()).collect();
        assert_eq!(titles, [Some("Favoriten"), Some("Alle Sender")]);
        assert_eq!(page.sections[0].channel_ids, ["b"]);
        assert_eq!(page.sections[1].channel_ids, ["a", "c"]);

        let mut other = input(ListView::Rows, with_favourite);
        other.in_all_group = false;
        let PageState::Rows(page) = page_state(&de(), &other) else {
            panic!("rows expected")
        };
        assert_eq!(page.sections.len(), 1);
        assert_eq!(page.sections[0].title, None);
        assert_eq!(page.sections[0].channel_ids, ["a", "b", "c"]);
    }

    #[test]
    fn empty_group_names_the_group_and_offers_all_channels() {
        let PageState::Empty(n) = page_state(&de(), &input(ListView::EmptyGroup, Vec::new()))
        else {
            panic!("empty expected");
        };
        assert_eq!(n.kind, NoticeKind::Group);
        assert_eq!(n.title, "Hier läuft gerade nichts");
        assert_eq!(n.text, "In „Sport“ läuft gerade kein Sender.");
        assert_eq!(
            (n.action, n.action_label.as_str(), n.action_quiet),
            (NoticeAction::ShowAllChannels, "Alle Sender zeigen", false)
        );
    }

    #[test]
    fn no_channels_offers_a_quiet_refresh() {
        let PageState::Empty(n) = page_state(&de(), &input(ListView::NoChannels, Vec::new()))
        else {
            panic!("empty expected");
        };
        assert_eq!(n.kind, NoticeKind::NoChannels);
        assert_eq!(n.title, "Keine Sender");
        assert_eq!(
            n.text,
            "Dieser Server hat keine Sender. Richte im Server einen Tuner ein."
        );
        assert_eq!(
            (n.action, n.action_label.as_str(), n.action_quiet),
            (NoticeAction::Refresh, "Aktualisieren", true)
        );
    }

    #[test]
    fn a_channels_menu_leads_to_the_edit_page_wherever_only_the_menu_can() {
        let menu = |favourite, info, system| {
            channel_menu(&de(), "Das Erste", favourite, info, system)
                .into_iter()
                .map(|e| (e.action, e.label, e.symbol))
                .collect::<Vec<_>>()
        };
        for system in [MenuSystem::Apple, MenuSystem::Android, MenuSystem::Desktop] {
            assert_eq!(
                menu(false, true, system),
                [
                    (ChannelAction::Tune, "Einschalten".into(), "play.fill"),
                    (ChannelAction::Favourite, "Zu Favoriten".into(), "heart"),
                    (
                        ChannelAction::Info,
                        "Infos zur Sendung".into(),
                        "info.circle"
                    ),
                    (
                        ChannelAction::Programme,
                        "Programm von Das Erste".into(),
                        "list.bullet"
                    ),
                    (ChannelAction::Hide, "Sender ausblenden".into(), "eye.slash"),
                    (
                        ChannelAction::Edit,
                        "Sender bearbeiten".into(),
                        "slider.horizontal.3"
                    ),
                ]
            );
        }
        // The televisions keep it in the profile.
        for system in [MenuSystem::AppleTv, MenuSystem::AndroidTv] {
            let actions: Vec<_> = menu(true, false, system).into_iter().map(|e| e.0).collect();
            assert_eq!(
                actions,
                [
                    ChannelAction::Tune,
                    ChannelAction::Favourite,
                    ChannelAction::Programme,
                    ChannelAction::Hide
                ]
            );
        }
        assert_eq!(
            menu(true, false, MenuSystem::Apple)[1],
            (
                ChannelAction::Favourite,
                "Aus Favoriten".into(),
                "heart.slash"
            )
        );
    }

    #[test]
    fn all_hidden_leads_to_the_edit_page() {
        let PageState::AllHidden(n) = page_state(&de(), &input(ListView::AllHidden, Vec::new()))
        else {
            panic!("all hidden expected");
        };
        assert_eq!(n.kind, NoticeKind::AllHidden);
        assert_eq!(n.title, "Alle Sender ausgeblendet");
        assert_eq!(n.text, "Blende in „Sender bearbeiten“ wieder Sender ein.");
        assert_eq!(
            (n.action, n.action_label.as_str()),
            (NoticeAction::EditChannels, "Sender bearbeiten")
        );
    }

    #[test]
    fn no_search_hits_names_the_query_and_clears_it() {
        let mut i = input(ListView::Rows, rows());
        i.query = "Tatort".into();
        let PageState::NoSearchHits(n) = page_state(&de(), &i) else {
            panic!("no hits expected")
        };
        assert_eq!(n.kind, NoticeKind::NoSearchHits);
        assert_eq!(n.title, "Nichts gefunden zu „Tatort“");
        assert_eq!(
            n.text,
            "Kein Sender und keine Sendung in den nächsten 12 Stunden."
        );
        assert_eq!(
            (n.action, n.action_label.as_str(), n.action_quiet),
            (NoticeAction::ClearSearch, "Suche löschen", true)
        );
    }

    #[test]
    fn a_search_without_hits_waits_while_the_channels_load() {
        let mut i = input(ListView::Rows, rows());
        i.query = "Tatort".into();
        i.hits.waiting = true;
        assert_eq!(page_state(&de(), &i), PageState::Loading);
    }

    #[test]
    fn a_search_shows_channels_outside_the_chosen_group() {
        for (list, group) in [(ListView::Rows, rows()), (ListView::EmptyGroup, Vec::new())] {
            let mut i = input(list, group);
            i.query = "z".into();
            i.found = vec!["z".into()];
            let PageState::Search(s) = page_state(&de(), &i) else {
                panic!("search expected")
            };
            assert_eq!(s.channel_ids, ["z"]);
        }
    }

    #[test]
    fn a_search_names_the_found_channels() {
        let mut i = input(ListView::Rows, rows());
        i.query = "b".into();
        i.found = vec!["b".into()];
        let PageState::Search(s) = page_state(&de(), &i) else {
            panic!("search expected")
        };
        assert_eq!(s.channel_ids, ["b"]);
        assert_eq!(
            (s.channels_title.as_str(), s.programmes_title.as_str()),
            ("Sender", "Sendungen")
        );
        assert!(!s.has_programmes);
    }

    #[test]
    fn a_blank_query_is_no_search() {
        let mut i = input(ListView::Rows, rows());
        i.query = "   ".into();
        assert!(matches!(page_state(&de(), &i), PageState::Rows(_)));
    }

    #[test]
    fn search_does_not_hide_a_whole_page_state() {
        let mut i = input(ListView::Loading, Vec::new());
        i.query = "x".into();
        assert_eq!(page_state(&de(), &i), PageState::Loading);
    }

    #[test]
    fn offline_without_rows_is_the_offline_page_with_rows_it_is_the_list() {
        let offline = ListView::Offline { since: NOW };
        let PageState::Offline(p) = page_state(&de(), &input(offline.clone(), Vec::new())) else {
            panic!("offline expected");
        };
        assert_eq!(p.trouble, Trouble::Unreachable);
        assert_eq!(p.text, "Live TV ist gerade nicht erreichbar.");
        assert!(matches!(
            page_state(&de(), &input(offline, rows())),
            PageState::Rows(_)
        ));
    }

    #[test]
    fn failures_without_rows_are_errors_by_cause() {
        let cases = [
            (
                GuideFailure::Server,
                Trouble::Server,
                "Der Server hat einen Fehler gemeldet.",
            ),
            (
                GuideFailure::Unreadable,
                Trouble::Unreadable,
                "Die Antwort des Servers war unverständlich.",
            ),
            (
                GuideFailure::NoLiveTv,
                Trouble::Server,
                "Dieser Server hat kein Live TV.",
            ),
        ];
        for (failure, trouble, text) in cases {
            for list in [ListView::Failed(failure), ListView::Stale(failure)] {
                let PageState::Error(p) = page_state(&de(), &input(list, Vec::new())) else {
                    panic!("error expected for {failure:?}");
                };
                assert_eq!((p.trouble, p.text.as_str()), (trouble, text));
            }
        }
        // A failure that says "no network" is the offline page, whichever way it arrived.
        let list = ListView::Failed(GuideFailure::Offline);
        assert!(matches!(
            page_state(&de(), &input(list, Vec::new())),
            PageState::Offline(_)
        ));
        // With cached rows a stale list stays a list.
        let list = ListView::Stale(GuideFailure::Server);
        assert!(matches!(
            page_state(&de(), &input(list, rows())),
            PageState::Rows(_)
        ));
    }

    #[test]
    fn status_line_follows_the_guide() {
        let list = ListView::Rows;
        let say = |guide: GuideState, updated: Option<&str>| {
            status_line(&de(), &list, &guide, updated).map(|s| (s.text, s.refresh_label))
        };
        let failure = GuideFailure::Server;
        assert_eq!(
            say(
                G::Stale {
                    fetched: NOW,
                    failure
                },
                Some("Aktualisiert vor 20 Min.")
            ),
            Some((
                "Aktualisiert vor 20 Min.".into(),
                Some("Aktualisieren".into())
            ))
        );
        assert_eq!(
            say(
                G::Stale {
                    fetched: NOW,
                    failure
                },
                None
            ),
            Some((
                "Noch nicht aktualisiert".into(),
                Some("Aktualisieren".into())
            ))
        );
        assert_eq!(
            say(
                G::Stale {
                    fetched: 0,
                    failure
                },
                Some("ignored")
            ),
            Some((
                "Noch nicht aktualisiert".into(),
                Some("Aktualisieren".into())
            ))
        );
        assert_eq!(
            say(
                G::Offline {
                    has_cache: true,
                    fetched: NOW
                },
                None
            ),
            Some(("Kein Netz".into(), None))
        );
        assert_eq!(
            say(
                G::Cached {
                    refreshing: true,
                    fetched: NOW
                },
                None
            ),
            Some(("Wird aktualisiert".into(), None))
        );
        assert_eq!(
            say(
                G::Cached {
                    refreshing: false,
                    fetched: NOW
                },
                None
            ),
            None
        );
        assert_eq!(say(G::Live { fetched: NOW }, None), None);
        assert_eq!(say(G::Loading, None), None);
    }

    #[test]
    fn back_online_says_so_unless_the_guide_has_something_to_say() {
        let back = ListView::BackOnline;
        let live = G::Live { fetched: NOW };
        assert_eq!(
            status_line(&de(), &back, &live, None).map(|s| s.text),
            Some("Wieder online".into())
        );
        let offline = G::Offline {
            has_cache: false,
            fetched: 0,
        };
        assert_eq!(
            status_line(&de(), &back, &offline, None).map(|s| s.text),
            Some("Kein Netz".into())
        );
    }

    #[test]
    fn the_status_line_only_sits_beside_rows() {
        let mut i = input(ListView::Rows, rows());
        i.guide = G::Offline {
            has_cache: true,
            fetched: NOW,
        };
        assert!(matches!(page_state(&de(), &i), PageState::Rows(p) if p.status.is_some()));
        // No row: the page itself says what is going on, there is no line to carry.
        let mut i = input(ListView::Failed(GuideFailure::Server), Vec::new());
        i.guide = G::Offline {
            has_cache: false,
            fetched: 0,
        };
        assert!(matches!(page_state(&de(), &i), PageState::Error(_)));
    }

    #[test]
    fn rail_is_now_and_the_next_full_hours_only() {
        let ticks = vec![
            tick(NOW - 1_800_000, 30, "20:30"),
            tick(NOW - 1, 0, "20:00"),
            tick(NOW + 1_800_000, 30, "21:30"),
            tick(NOW + 3_600_000, 0, "22:00"),
            tick(NOW + 7_200_000, 0, "23:00"),
            tick(NOW + 10_800_000, 0, "00:00"),
            tick(NOW + 14_400_000, 0, "01:00"),
            tick(NOW + 18_000_000, 0, "02:00"),
            tick(NOW + 21_600_000, 0, "03:00"),
        ];
        let stops = rail(&de(), NOW, &ticks);
        let titles: Vec<_> = stops.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Jetzt", "22:00", "23:00", "00:00", "01:00", "02:00"]
        );
        assert_eq!(stops[0].at, None);
        assert_eq!(stops[1].at, Some(NOW + 3_600_000));
    }

    #[test]
    fn rail_is_translated() {
        let en = Translator::new(Locale::parse("en"));
        assert_eq!(rail(&en, NOW, &[])[0].title, "Now");
    }

    #[test]
    fn shown_day_is_the_last_day_started_or_the_first() {
        let days = [100, 200, 300];
        assert_eq!(shown_day(&days, 250), Some(1));
        assert_eq!(shown_day(&days, 300), Some(2));
        assert_eq!(shown_day(&days, 50), Some(0));
        assert_eq!(shown_day(&[], 50), None);
    }

    #[test]
    fn every_state_has_its_words_in_english_too() {
        let en = Translator::new(Locale::parse("en"));
        let PageState::Empty(n) = page_state(&en, &input(ListView::EmptyGroup, Vec::new())) else {
            panic!("empty expected");
        };
        assert_eq!(n.action_label, "Show all channels");
        let mut i = input(ListView::Rows, rows());
        i.query = "x".into();
        let PageState::NoSearchHits(n) = page_state(&en, &i) else {
            panic!("no hits expected")
        };
        assert_eq!(n.text, "No channel or programme in the next 12 hours.");
    }
}
