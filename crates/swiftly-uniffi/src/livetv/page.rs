//! The Live TV page for a shell: one state enum with its words (`swiftly_vm::live_page`), the small selections a page
//! used to make in Swift (running programme, day, edit list, home shelf) and the proof entry that shows a given state.

use swiftly_l10n::Arg;
use swiftly_livetv as lt;
use swiftly_livetv::guide_state::GuideState;
use swiftly_vm::channels_vm as cvm;
use swiftly_vm::live_page as lp;
use swiftly_vm::live_texts::updated_text;

use super::{
    ChannelsCore, LiveCellDetail, LiveChannelCard, LiveChannelRow, LiveChannelsVm, LiveDayChip,
    LiveFailure, LiveGuideState, LiveGuideVm, LiveHandoffPart, LiveListView, LiveProgramHit,
    LiveTvVm,
};

// ---- the state ----------------------------------------------------------------------------------------

/// What the Live TV page shows: one answer for the portrait list and the landscape guide.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum LivePageState {
    /// Nothing to show yet: draw the loading shapes. Never a page with zero rows.
    Loading,
    /// The channel rows in blocks, with the quiet line under the chips and the time row.
    Rows { page: LivePageRows },
    /// The search has hits (`LiveChannelsVm::search` has the programmes).
    Search { page: LivePageSearch },
    /// The group or the server has no channel to show.
    Empty { notice: LivePageNotice },
    /// Channels exist but every one is hidden.
    AllHidden { notice: LivePageNotice },
    /// The search found nothing.
    NoSearchHits { notice: LivePageNotice },
    /// No network and nothing cached.
    Offline { trouble: LivePageTrouble },
    /// The load failed and nothing is cached.
    Error { trouble: LivePageTrouble },
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageRows {
    /// How many rows there are (always above 0): ask `LiveChannelsVm::rows(0, count)`.
    pub count: u32,
    /// One untitled block, or "Favoriten" and "Alle Sender".
    pub sections: Vec<LivePageSection>,
    /// The quiet line under the chips, when there is something to say.
    pub status: Option<LivePageStatus>,
    /// "Jetzt" and the next full hours.
    pub rail: Vec<LivePageRailStop>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageSection {
    /// The block title; `None` for the single untitled block.
    pub title: Option<String>,
    pub channel_ids: Vec<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageStatus {
    pub text: String,
    /// The label of the refresh button next to the text, when one belongs there.
    pub refresh_label: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageRailStop {
    /// The instant (UTC ms); `None` is "Jetzt".
    pub at: Option<i64>,
    pub title: String,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageSearch {
    /// The channels that matched, best match first.
    pub channel_ids: Vec<String>,
    /// "Sender".
    pub channels_title: String,
    /// "Sendungen".
    pub programmes_title: String,
    pub has_programmes: bool,
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePageNoticeKind {
    Group,
    NoChannels,
    AllHidden,
    NoSearchHits,
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePageNoticeAction {
    /// Switch to the group "all" (`group("all")`).
    ShowAllChannels,
    /// Open "Sender bearbeiten".
    EditChannels,
    /// Fetch the list again.
    Refresh,
    /// Empty the search field.
    ClearSearch,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageNotice {
    pub kind: LivePageNoticeKind,
    pub title: String,
    pub text: String,
    pub action: LivePageNoticeAction,
    pub action_label: String,
    /// The button is a quiet one.
    pub action_quiet: bool,
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePageTroubleKind {
    Unreachable,
    Unreadable,
    Server,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LivePageTrouble {
    pub kind: LivePageTroubleKind,
    /// One sentence for the cause, in the user's language.
    pub text: String,
}

impl From<lp::PageState> for LivePageState {
    fn from(s: lp::PageState) -> Self {
        match s {
            lp::PageState::Loading => Self::Loading,
            lp::PageState::Rows(p) => Self::Rows {
                page: LivePageRows {
                    count: p.count,
                    sections: p
                        .sections
                        .into_iter()
                        .map(|s| LivePageSection {
                            title: s.title,
                            channel_ids: s.channel_ids,
                        })
                        .collect(),
                    status: p.status.map(|s| LivePageStatus {
                        text: s.text,
                        refresh_label: s.refresh_label,
                    }),
                    rail: p
                        .rail
                        .into_iter()
                        .map(|r| LivePageRailStop {
                            at: r.at,
                            title: r.title,
                        })
                        .collect(),
                },
            },
            lp::PageState::Search(p) => Self::Search {
                page: LivePageSearch {
                    channel_ids: p.channel_ids,
                    channels_title: p.channels_title,
                    programmes_title: p.programmes_title,
                    has_programmes: p.has_programmes,
                },
            },
            lp::PageState::Empty(n) => Self::Empty { notice: n.into() },
            lp::PageState::AllHidden(n) => Self::AllHidden { notice: n.into() },
            lp::PageState::NoSearchHits(n) => Self::NoSearchHits { notice: n.into() },
            lp::PageState::Offline(t) => Self::Offline { trouble: t.into() },
            lp::PageState::Error(t) => Self::Error { trouble: t.into() },
        }
    }
}

impl From<lp::Notice> for LivePageNotice {
    fn from(n: lp::Notice) -> Self {
        Self {
            kind: match n.kind {
                lp::NoticeKind::Group => LivePageNoticeKind::Group,
                lp::NoticeKind::NoChannels => LivePageNoticeKind::NoChannels,
                lp::NoticeKind::AllHidden => LivePageNoticeKind::AllHidden,
                lp::NoticeKind::NoSearchHits => LivePageNoticeKind::NoSearchHits,
            },
            title: n.title,
            text: n.text,
            action: match n.action {
                lp::NoticeAction::ShowAllChannels => LivePageNoticeAction::ShowAllChannels,
                lp::NoticeAction::EditChannels => LivePageNoticeAction::EditChannels,
                lp::NoticeAction::Refresh => LivePageNoticeAction::Refresh,
                lp::NoticeAction::ClearSearch => LivePageNoticeAction::ClearSearch,
            },
            action_label: n.action_label,
            action_quiet: n.action_quiet,
        }
    }
}

impl From<lp::TroublePage> for LivePageTrouble {
    fn from(t: lp::TroublePage) -> Self {
        Self {
            kind: match t.trouble {
                lp::Trouble::Unreachable => LivePageTroubleKind::Unreachable,
                lp::Trouble::Unreadable => LivePageTroubleKind::Unreadable,
                lp::Trouble::Server => LivePageTroubleKind::Server,
            },
            text: t.text,
        }
    }
}

impl From<LiveFailure> for lt::GuideFailure {
    fn from(f: LiveFailure) -> Self {
        match f {
            LiveFailure::Offline => Self::Offline,
            LiveFailure::Server => Self::Server,
            LiveFailure::Unreadable => Self::Unreadable,
            LiveFailure::NoLiveTv => Self::NoLiveTv,
            LiveFailure::SessionExpired => Self::SessionExpired,
            LiveFailure::NeedsPremiere => Self::NeedsPremiere,
        }
    }
}

impl From<LiveListView> for cvm::ListView {
    fn from(v: LiveListView) -> Self {
        match v {
            LiveListView::Idle => Self::Idle,
            LiveListView::Loading => Self::Loading,
            LiveListView::Rows => Self::Rows,
            LiveListView::EmptyGroup => Self::EmptyGroup,
            LiveListView::NoChannels => Self::NoChannels,
            LiveListView::AllHidden => Self::AllHidden,
            LiveListView::Stale { failure } => Self::Stale(failure.into()),
            LiveListView::Offline { since } => Self::Offline { since },
            LiveListView::BackOnline => Self::BackOnline,
            LiveListView::Failed { failure } => Self::Failed(failure.into()),
        }
    }
}

impl From<LiveGuideState> for GuideState {
    fn from(s: LiveGuideState) -> Self {
        match s {
            LiveGuideState::Idle => Self::Idle,
            LiveGuideState::Loading => Self::Loading,
            LiveGuideState::Cached {
                refreshing,
                fetched,
            } => Self::Cached {
                refreshing,
                fetched,
            },
            LiveGuideState::Live { fetched } => Self::Live { fetched },
            LiveGuideState::Stale { fetched, failure } => Self::Stale {
                fetched,
                failure: failure.into(),
            },
            LiveGuideState::NeverUpdated { failure } => Self::Stale {
                fetched: 0,
                failure: failure.into(),
            },
            LiveGuideState::Offline { has_cache, fetched } => Self::Offline { has_cache, fetched },
            LiveGuideState::Empty => Self::Empty,
            LiveGuideState::NoLiveTv { failure } => Self::NoLiveTv(failure.into()),
        }
    }
}

// ---- the page of the facade ---------------------------------------------------------------------------

#[uniffi::export]
impl LiveTvVm {
    /// What the Live TV page shows now.
    pub fn page(&self) -> LivePageState {
        let list = self.channels.core.vm.state().view();
        let guide = self.guide.vm.state().state.clone();
        self.page_of(list, guide)
    }

    /// What the page shows for a given list and guide state, everything else as it is now. For proofs and gates that
    /// need a state the server does not produce on demand (an empty group, a failed load).
    pub fn page_for(&self, list: LiveListView, guide: LiveGuideState) -> LivePageState {
        self.page_of(list.into(), guide.into())
    }

    /// The information of the programme on air on a channel (the guide's cell, else what the channel list knows).
    pub fn now_info(&self, channel_id: String) -> Option<LiveCellDetail> {
        if let Some(detail) = self.guide.now_detail(channel_id.clone()) {
            return Some(detail);
        }
        let core = &self.channels.core;
        let row = core
            .vm
            .state()
            .rows(0, u32::MAX)
            .into_iter()
            .find(|r| r.channel.id.0 == channel_id)?;
        let now = row.now?;
        Some(LiveCellDetail {
            channel_id,
            title: now.title,
            episode_title: now.episode_title,
            time_text: row.label,
            time_range: String::new(),
            remaining_inline: None,
            genre: None,
            overview: None,
            airing: true,
            meta_text: String::new(),
            tune_label: String::new(),
        })
    }

    /// The two lines of a channel without guide data.
    pub fn no_data_texts(&self) -> LiveNoData {
        let tr = &self.channels.core.translator;
        LiveNoData {
            title: tr.t("Keine Programmdaten"),
            hint: tr.t("Umschalten geht trotzdem"),
        }
    }

    /// The detail of a programme that starts later, from a search hit.
    pub fn hit_detail(&self, hit: LiveProgramHit) -> LiveCellDetail {
        LiveCellDetail {
            channel_id: hit.channel_id,
            title: hit.title,
            episode_title: hit.episode_title,
            time_text: hit.meta_text,
            time_range: String::new(),
            remaining_inline: None,
            genre: None,
            overview: None,
            airing: false,
            meta_text: String::new(),
            tune_label: String::new(),
        }
    }
}

impl LiveTvVm {
    fn page_of(&self, list: cvm::ListView, guide: GuideState) -> LivePageState {
        let core = &self.channels.core;
        let state = core.vm.state();
        let tr = &core.translator;
        let active = state.active_group().to_owned();
        let group_title = state
            .groups()
            .into_iter()
            .find(|g| g.id == active)
            .map(|g| tr.t(&g.title_key))
            .unwrap_or_default();
        let updated = matches!(
            list,
            cvm::ListView::Stale(_) | cvm::ListView::Offline { .. }
        )
        .then(|| {
            state
                .cache_fetched()
                .map(|f| updated_text(tr, core.now_ms(), f))
        })
        .flatten();
        let query = state.query().to_owned();
        let hits = if query.trim().is_empty() {
            cvm::SearchHits::default()
        } else {
            state.search_hits()
        };
        let window = self.guide.vm.window();
        let input = lp::PageInput {
            list,
            guide,
            rows: state.row_refs(),
            in_all_group: active == "all",
            group_title,
            updated_text: updated,
            query,
            hits,
            found: state
                .search_rows()
                .into_iter()
                .map(|r| r.channel.id.0)
                .collect(),
            now: window.window.now,
            ticks: self
                .guide
                .vm
                .ruler()
                .into_iter()
                .map(|t| lp::TickRef {
                    at: t.at,
                    local_minute: t.local_minute,
                    label: t.label(),
                })
                .collect(),
        };
        lp::page_state(tr, &input).into()
    }

    /// After a hand-over was sent the live session is over on this device.
    pub(super) fn close_after_handoff(&self, result: &LiveHandoffPart) {
        if matches!(result, LiveHandoffPart::Sent { .. }) {
            self.facade
                .send_session(swiftly_vm::live_session_vm::LiveIntent::Stop);
        }
    }
}

// ---- the guide: running programme and day -------------------------------------------------------------

impl LiveGuideVm {
    /// The row of a channel and the position of the cell that airs now in it.
    fn airing_cell(&self, channel_id: &str) -> Option<(u32, u32, lt::CellKind)> {
        let rows = self.vm.rows(0, self.vm.window().channels);
        let (at, row) = rows
            .into_iter()
            .enumerate()
            .find(|(_, r)| r.channel.0 == channel_id)?;
        let cell = row.cells.iter().position(|c| c.airing)?;
        Some((
            u32::try_from(at).ok()?,
            u32::try_from(cell).ok()?,
            row.cells[cell].kind.clone(),
        ))
    }
}

#[uniffi::export]
impl LiveGuideVm {
    /// What airs now on a channel (genre, text), from the guide row the core serves for it.
    pub fn now_detail(&self, channel_id: String) -> Option<LiveCellDetail> {
        let (row, cell, _) = self.airing_cell(&channel_id)?;
        self.cell_detail(row, cell)
    }

    /// The id of the programme on air on a channel.
    pub fn airing_id(&self, channel_id: String) -> Option<String> {
        match self.airing_cell(&channel_id)?.2 {
            lt::CellKind::Program(id) => Some(id.0),
            _ => None,
        }
    }

    /// The day chip the window starts in: the last day that began at or before the window's origin, else the first.
    pub fn shown_day(&self) -> Option<LiveDayChip> {
        let days = self.days();
        let starts: Vec<i64> = days.iter().map(|d| d.day_start_utc_ms).collect();
        lp::shown_day(&starts, self.vm.window().window.origin).and_then(|i| days.into_iter().nth(i))
    }
}

// ---- the channel list: rows, edit page, home shelf ----------------------------------------------------

impl ChannelsCore {
    /// A row of the list with its ready texts.
    pub(super) fn row_of(&self, r: cvm::ChannelRow, now: i64) -> LiveChannelRow {
        use swiftly_vm::live_texts::{after_text, remaining_text};
        LiveChannelRow {
            remaining_text: r
                .now
                .as_ref()
                .and_then(|p| remaining_text(&self.translator, now, p.end)),
            after_text: r.now.as_ref().map(|_| {
                after_text(
                    &self.translator,
                    &*swiftly_vm::system_zone(),
                    r.next.as_ref().map(|p| (p.start, p.title.as_str())),
                )
            }),
            channel: self.card(r.channel),
            now: r.now.map(Into::into),
            next: r.next.map(Into::into),
            progress: r.progress,
            label: r.label,
        }
    }
}

/// What a channel without guide data says.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveNoData {
    /// "Keine Programmdaten".
    pub title: String,
    /// "Umschalten geht trotzdem".
    pub hint: String,
}

/// What an entry of a channel's menu does.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveChannelAction {
    /// Watch the channel.
    Tune,
    /// `LiveChannelsIntent::ToggleFavourite`.
    Favourite,
    /// The page of the programme on air.
    Info,
    /// The programme of the channel.
    Programme,
    /// `LiveChannelsIntent::Hide`.
    Hide,
    /// Open "Sender bearbeiten".
    Edit,
}

/// One entry of a channel's menu (long press, right click), ready to draw.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct LiveChannelMenuEntry {
    pub action: LiveChannelAction,
    pub label: String,
    /// The icon's name in the app's set ("eye.slash").
    pub symbol: String,
}

/// One channel of "Sender bearbeiten".
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveEditEntry {
    pub channel: LiveChannelCard,
    /// The channel is shown in the list (off = hidden).
    pub shown: bool,
}

/// One tile of the shelf on Home.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveHomeTile {
    pub channel: LiveChannelCard,
    /// "Weiter auf Das Erste" for the channel tuned last, else the programme's title.
    pub title: String,
    /// The line under it: "Tagesschau \u{b7} Noch 12 Min." / "Das Erste \u{b7} Noch 12 Min.".
    pub sub: String,
    pub progress: Option<f32>,
}

/// The shelf "Läuft gerade" on Home. Empty `tiles`: draw nothing.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct LiveHomeRail {
    pub title: String,
    pub tiles: Vec<LiveHomeTile>,
}

#[uniffi::export]
impl LiveChannelsVm {
    /// How many channels the list shows (the active group).
    pub fn row_count(&self) -> u32 {
        u32::try_from(self.core.vm.state().row_refs().len()).unwrap_or(u32::MAX)
    }

    /// The menu of a channel, the same on every system. `info`: there is a programme to tell about.
    pub fn channel_menu(
        &self,
        name: String,
        favourite: bool,
        info: bool,
        system: crate::player_menus::PlayerMenuSystem,
    ) -> Vec<LiveChannelMenuEntry> {
        lp::channel_menu(&self.core.translator, &name, favourite, info, system.into())
            .into_iter()
            .map(|e| LiveChannelMenuEntry {
                action: match e.action {
                    lp::ChannelAction::Tune => LiveChannelAction::Tune,
                    lp::ChannelAction::Favourite => LiveChannelAction::Favourite,
                    lp::ChannelAction::Info => LiveChannelAction::Info,
                    lp::ChannelAction::Programme => LiveChannelAction::Programme,
                    lp::ChannelAction::Hide => LiveChannelAction::Hide,
                    lp::ChannelAction::Edit => LiveChannelAction::Edit,
                },
                label: e.label,
                symbol: e.symbol.to_owned(),
            })
            .collect()
    }

    /// "Sender bearbeiten": the shown channels in list order, then the hidden ones.
    pub fn edit_list(&self) -> Vec<LiveEditEntry> {
        let state = self.core.vm.state();
        let shown = state.rows(0, u32::MAX).into_iter().map(|r| r.channel);
        let hidden = state.hidden_channels();
        shown
            .map(|c| (c, true))
            .chain(hidden.into_iter().map(|c| (c, false)))
            .map(|(c, shown)| LiveEditEntry {
                channel: self.core.card(c),
                shown,
            })
            .collect()
    }

    /// The shelf on Home: the channel tuned last first ("Weiter auf …"), then what airs on the others.
    pub fn home_rail(&self) -> LiveHomeRail {
        let core = &self.core;
        let tr = &core.translator;
        let state = core.vm.state();
        let now = core.now_ms();
        let rows: Vec<LiveChannelRow> = state
            .rows(0, u32::MAX)
            .into_iter()
            .map(|r| core.row_of(r, now))
            .collect();
        let row_of = |id: &str| rows.iter().find(|r| r.channel.id == id);
        let join = |parts: [Option<String>; 2]| {
            parts
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" \u{b7} ")
        };
        let last = state.last_channel();
        let mut tiles = Vec::new();
        if let Some(last) = last.clone() {
            let row = row_of(&last.id.0);
            tiles.push(LiveHomeTile {
                title: tr.t_args("Weiter auf %@", &[Arg::Str(last.name.clone())]),
                sub: join([
                    row.and_then(|r| r.now.as_ref().map(|n| n.title.clone())),
                    row.and_then(|r| r.remaining_text.clone()),
                ]),
                progress: row.and_then(|r| r.progress),
                channel: core.card(last),
            });
        }
        for card in state.on_now() {
            if last.as_ref().is_some_and(|l| l.id == card.channel.id) {
                continue;
            }
            let row = row_of(&card.channel.id.0);
            tiles.push(LiveHomeTile {
                title: card.program.title.clone(),
                sub: join([
                    Some(card.channel.name.clone()),
                    row.and_then(|r| r.remaining_text.clone()),
                ]),
                progress: row.and_then(|r| r.progress),
                channel: core.card(card.channel),
            });
        }
        LiveHomeRail {
            title: tr.t("Läuft gerade"),
            tiles,
        }
    }
}

// ---- free functions ----------------------------------------------------------------------------------

/// The rows a shell tells the core are on screen when it opens the page or switches the group.
#[uniffi::export]
pub fn live_window_rows() -> u32 {
    lp::WINDOW_ROWS
}

/// The line under the title of a programme sheet: the time ("20:15\u{2013}21:45"), then the core's meta text.
#[uniffi::export]
pub fn live_detail_meta(detail: LiveCellDetail) -> String {
    let time = if detail.time_range.is_empty() {
        detail.time_text
    } else {
        detail.time_range
    };
    [time, detail.meta_text]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forced_state_converts_back_to_the_core_state() {
        let failure = LiveFailure::Server;
        // "Never updated" is the core's stale state with nothing fetched.
        assert!(matches!(
            GuideState::from(LiveGuideState::NeverUpdated { failure }),
            GuideState::Stale {
                fetched: 0,
                failure: lt::GuideFailure::Server
            }
        ));
        assert!(matches!(
            cvm::ListView::from(LiveListView::Failed {
                failure: LiveFailure::Offline
            }),
            cvm::ListView::Failed(lt::GuideFailure::Offline)
        ));
        assert!(matches!(
            cvm::ListView::from(LiveListView::Offline { since: 7 }),
            cvm::ListView::Offline { since: 7 }
        ));
    }

    #[test]
    fn the_sheet_line_is_the_time_then_the_core_meta_text() {
        let mut detail = LiveCellDetail {
            channel_id: "c".into(),
            title: "t".into(),
            episode_title: None,
            time_text: "Heute".into(),
            time_range: "20:15\u{2013}21:45".into(),
            remaining_inline: None,
            genre: None,
            overview: None,
            airing: true,
            meta_text: "Sport \u{b7} 90 Min. \u{b7} noch 12 Min.".into(),
            tune_label: String::new(),
        };
        assert_eq!(
            live_detail_meta(detail.clone()),
            "20:15\u{2013}21:45 \u{b7} Sport \u{b7} 90 Min. \u{b7} noch 12 Min."
        );
        detail.time_range = String::new();
        detail.meta_text = String::new();
        assert_eq!(live_detail_meta(detail), "Heute");
    }

    #[test]
    fn the_window_is_forty_rows() {
        assert_eq!(live_window_rows(), 40);
    }
}
