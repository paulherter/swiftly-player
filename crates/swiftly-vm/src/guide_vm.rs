//! The Live TV guide as a view model: the window, 75-channel pages with a 37-channel overlap,
//! one grid fetch per window on a lineup-wide server, the 15-minute refresh, the 60-second tick,
//! day switching and a generation that drops answers of a refresh that has been replaced.
//!
//! * **State.** Every change of what the guide shows goes through
//!   [`swiftly_livetv::guide_state::reduce`]; this file only turns intents, answers and ticks into
//!   its events and runs its [`GuideEffect::Fetch`]. What is paged in is plain bookkeeping
//!   (`loaded`, `requested`) that belongs to one generation and is cleared with it.
//! * **Generations.** Every refresh and every new window takes a ticket from
//!   [`EpgCache::begin_refresh`]; an answer carries it back and is dropped when a newer ticket
//!   exists, before it can touch the state, the paging record or the cache.
//! * **Paging.** [`pages_for`] maps the rows the shell shows to the pages to fetch. A
//!   [`GuideScope::PerChannel`] server is asked one page of 75 channels per call, only for pages
//!   whose 30-minute slots are not fresh in the cache. A [`GuideScope::Global`] server is asked
//!   once for the whole lineup and every page counts as loaded.
//! * **Offline.** Rows are always read from the [`EpgCache`]; a failed fetch with no connection
//!   moves the state to `Offline` and the cache keeps serving.
//! * **Ticks.** While the guide is visible a 60 s sleeper moves the now line, rebases the window
//!   at its end or at local midnight (G-4) and starts the refresh when the data is 15 minutes old.
//!
//! * **One row source.** With a channel list attached ([`GuideVm::attach_channel_list`]) the rows
//!   are the list's ordered, hidden-free, group-filtered channels, never the server's page order.
//!   The group, favourites-first and the search live in the list; the guide only forwards them.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::bell::{Bell, Changed};
use crate::channels_vm::{ChannelList, ChannelsIntent, ListView};
use crate::host::{Host, Sleeper};
use futures_util::future::{Either, select};
use swiftly_cache::{EpgCache, EpgTicket, PutOutcome, Scope};
use swiftly_l10n::{Arg, Translator};
use swiftly_livetv::CellKind;
use swiftly_livetv::guide_state::{GuideEffect, GuideEvent, GuideState, STALE_AFTER_MS, reduce};
use swiftly_livetv::provider::PAGE_SIZE;
use swiftly_livetv::time::{DAY_MS, MINUTE_MS, day_start_in, next_day_start_in};
use swiftly_livetv::window::RulerTick;
use swiftly_livetv::{
    Channel, ChannelId, GuideFailure, GuideRow, GuideScope, GuideWindow, LiveTvProvider, Program,
    UtcMs, geometry,
};

/// Channels per page of the guide.
pub const PAGE_ROWS: u32 = PAGE_SIZE;
/// Rows fetched beyond the shown rows on each side.
pub const PAGE_OVERLAP: u32 = 37;
/// How far the shown rows may move before the guide looks for pages again. Less than
/// [`PAGE_OVERLAP`], so the rows in view are always inside what was asked for.
const SCROLL_SLACK: u32 = 18;
/// Seconds until the clock shows its next minute: what the live clock sleeps between two ticks. A fixed minute
/// counted from the opening left the shown time up to a minute behind. The margin puts the wake inside the new minute.
pub(crate) fn seconds_to_next_minute(now: UtcMs) -> f64 {
    const MARGIN_MS: i64 = 20;
    (60_000 - now.rem_euclid(60_000) + MARGIN_MS) as f64 / 1000.0
}
/// Channels per cache write of a fetched answer.
const WRITE_STEP_CHANNELS: usize = 4;
/// Most days the day picker lists.
const MAX_DAYS: usize = 31;

/// Bits of [`crate::Change::parts`] for this view model.
pub mod guide_part {
    /// The window: origin, end, now, channel count.
    pub const WINDOW: u32 = 1;
    /// The rows (cells, loaded flags).
    pub const ROWS: u32 = 2;
    /// The load state.
    pub const STATE: u32 = 4;
    /// The day picker.
    pub const DAYS: u32 = 8;
}

// Indices of the parts in the bell (bit = 1 << index).
const W: usize = 0;
const R: usize = 1;
const S: usize = 2;
const D: usize = 3;

/// The cell of `cells` that holds `t`; the first or last one when `t` is outside; `None` for an
/// empty row.
fn cell_for(cells: &[swiftly_livetv::GuideCell], t: UtcMs) -> Option<u32> {
    let i = geometry::cell_at(cells, t).or_else(|| {
        if cells.is_empty() {
            None
        } else if t < cells[0].start {
            Some(0)
        } else {
            Some(cells.len() - 1)
        }
    })?;
    u32::try_from(i).ok()
}

/// The pages (of [`PAGE_ROWS`] channels) that cover `first_row..first_row + count` plus
/// [`PAGE_OVERLAP`] rows on each side, for a list of `total` channels. Ascending, without
/// repeats; a first row past the end counts as the last row.
#[must_use]
pub fn pages_for(first_row: u32, count: u32, total: u32) -> Vec<u32> {
    if total == 0 {
        return Vec::new();
    }
    let first = first_row.min(total - 1);
    let lo = first.saturating_sub(PAGE_OVERLAP);
    let hi = first
        .saturating_add(count.max(1))
        .saturating_add(PAGE_OVERLAP)
        .min(total);
    (lo / PAGE_ROWS..=(hi - 1) / PAGE_ROWS).collect()
}

/// What the shell asks of the guide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideIntent {
    /// The guide screen opens: paint from the cache, fetch what is missing or old.
    Open,
    /// The screen is on (or off) the screen; the minute tick only runs while it is.
    Visible(bool),
    /// Fetch again (also the retry after a failure or the way back from offline).
    Refresh,
    /// The shell shows these rows now (`count` rows from `first_row`).
    ScrollTo {
        /// First row shown.
        first_row: u32,
        /// Rows shown.
        count: u32,
    },
    /// Show the local day that contains this instant.
    Day(UtcMs),
    /// Back to the rolling window that starts now.
    JumpToNow,
    /// The shortest program the shell can draw as a cell, in minutes (G-3).
    SetMinCellMinutes(u32),
    /// The row the focus rests on now (the shell sends it when the focus moves). Counts as a shown
    /// row: its programs are fetched like after [`Self::ScrollTo`].
    Focused(u32),
    /// The channel that is playing, if any; the reopened guide starts on its row.
    Playing(Option<ChannelId>),
    /// Show this group of the channel list (the chip). One state with the list.
    Group(String),
    /// Favourites first or by number, as in the channel list.
    FavouritesFirst(bool),
    /// The channel list's search text (the guide has no search state of its own).
    Search(String),
    /// The channel list changed (a channel hidden or made a favourite, a reload): rebuild the rows.
    ListChanged,
}

/// A direction on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// The row above.
    Up,
    /// The row below.
    Down,
    /// The previous program of the row.
    Left,
    /// The next program of the row.
    Right,
}

/// A cell of the grid: row index in the shown rows, cell index in that row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    /// Row.
    pub row: u32,
    /// Cell in the row.
    pub cell: u32,
}

/// Where a step on the grid lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbour {
    /// Another cell of the current window.
    Cell(Focus),
    /// The step crossed the window edge and the guide switched to the neighbouring day. Focus
    /// `cell_at(row, at)` once the rows of the new window are there.
    Paged {
        /// The row stays.
        row: u32,
        /// The instant the focus continues at.
        at: UtcMs,
    },
    /// Nothing there (first or last row, first or last day).
    Edge,
}

/// A row of the grid with what the texts of its cells are made of.
struct ReadRow {
    row: GuideRow,
    name: String,
    programs: Vec<Program>,
}

/// What a cell says when it is selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellDetail {
    /// The channel of the row.
    pub channel: ChannelId,
    /// The program's title (the joined titles for a block of short programs).
    pub title: String,
    /// The episode title, when the server sent one.
    pub episode_title: Option<String>,
    /// "Noch 55 Min." for a running program, "ab 15:00" for a later one, "15:00 bis 16:00" for one
    /// that has ended; resolved in the host's language and zone.
    pub time_text: String,
    /// The airing span as "20:15–21:45" (local clock, en dash), for every program.
    pub time_range: String,
    /// "noch 55 Min." in lower case for the middle of a line (the capitalised form is `time_text`);
    /// `None` unless the program airs now.
    pub remaining_inline: Option<String>,
    /// The first genre.
    pub genre: Option<String>,
    /// The program's description, when the server sent one.
    pub overview: Option<String>,
    /// Whether it airs now.
    pub airing: bool,
    /// The meta line, ready: "Sport \u{b7} 45 Min. \u{b7} in 1 Std. 5 Min." (genre, length, time until it starts or left).
    pub meta_text: String,
    /// The button that tunes the channel, ready: "Das Erste einschalten".
    pub tune_label: String,
}

/// What OK or a tap on a cell does.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // one short-lived value per tap, boxing the detail would only add noise
pub enum Activation {
    /// The program airs now: the channel is tuned (also queued as [`GuideOut::Tune`]).
    Tune(ChannelId),
    /// A program that has not started or has ended: its detail only.
    Detail(CellDetail),
    /// A gap or a cell that does not exist.
    Nothing,
}

/// What the guide hands to the live session; take it with [`GuideVm::take_events`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideOut {
    /// Tune this channel: the session VM opens it, as for a channel list row.
    Tune(ChannelId),
}

/// What the grid area shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideBody {
    /// The rows.
    Grid,
    /// The chosen group has no visible channel: show this text, not an empty grid.
    EmptyGroup {
        /// The group's id.
        group: String,
        /// German key of the text; `%@` is the group's title (resolve its `title_key`).
        text_key: &'static str,
    },
}

/// How a chip of the day picker is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayLabel {
    /// The local day of now ("Heute").
    Today,
    /// The day after ("Morgen").
    Tomorrow,
    /// Any later day; 0 = Monday ... 6 = Sunday.
    Weekday(u8),
}

/// One day the guide has data for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayChip {
    /// Local midnight of the day, as UTC milliseconds; pass it to [`GuideIntent::Day`].
    pub day_start_utc_ms: UtcMs,
    /// The name.
    pub label: DayLabel,
    /// The day of now.
    pub is_today: bool,
}

/// The window part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideWindowPart {
    /// Version of the view model when this part last changed.
    pub version: u64,
    /// The window.
    pub window: GuideWindow,
    /// How many channels (rows) the guide has.
    pub channels: u32,
    /// The minimum cell length the rows are built with.
    pub min_cell_minutes: u32,
}

/// The state part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideStatePart {
    /// Version of the view model when this part last changed.
    pub version: u64,
    /// What the guide shows.
    pub state: GuideState,
}

/// Work for a task, planned under the lock.
enum Job {
    /// Channel list, then the pages of the shown rows.
    Full { ticket: EpgTicket },
    /// Pages of the current channel list.
    Pages {
        ticket: EpgTicket,
        window: GuideWindow,
        pages: Vec<u32>,
    },
}

struct Live {
    state: GuideState,
    window: GuideWindow,
    opened: bool,
    channels: Arc<Vec<Channel>>,
    guide_days: Option<(UtcMs, UtcMs)>,
    days: Arc<Vec<DayChip>>,
    /// The generation that may still write: replaced by every refresh and every new window.
    ticket: Option<EpgTicket>,
    /// Pages of this generation that are in the cache.
    loaded: BTreeSet<u32>,
    /// Pages of this generation that are on their way.
    requested: BTreeSet<u32>,
    /// Programs fetched for this generation's window that the cache did not take (offline, or a
    /// newer refresh began): shown, but not counted as cached.
    unstored: HashMap<ChannelId, Vec<Program>>,
    first_row: u32,
    count: u32,
    /// The row the focus last rested on.
    focused_row: u32,
    /// Empty channel lists in a row while the cache held channels.
    empty_channel_answers: u32,
    /// The newest full load got its channel list: only programs can still be missing.
    list_answered: bool,
    /// The channel that is playing.
    playing: Option<ChannelId>,
    /// The instant the focus keeps while it moves up and down.
    focus_time: Option<UtcMs>,
    /// The person moved the focus since the guide opened: it keeps its time instead of following the clock.
    focus_moved: bool,
    /// Hand-offs for the live session, each taken once.
    out: Vec<GuideOut>,
    /// The ids the shown rows had when the paging record was last reset.
    order: Vec<ChannelId>,
    min_cell_minutes: u32,
    visible: bool,
    tick_loop: u64,
    window_version: u64,
    state_version: u64,
}

struct Inner<P: LiveTvProvider + 'static> {
    provider: Arc<P>,
    host: Host,
    cache: EpgCache,
    scope: Scope,
    sleeper: Arc<dyn Sleeper>,
    bell: Arc<Bell>,
    list: Mutex<Option<Arc<dyn ChannelList>>>,
    live: Mutex<Live>,
    /// The state part as last published. Its own small lock, never held across work, so `state()`
    /// answers at once even while a load holds `live`.
    state_snap: Mutex<Arc<GuideStatePart>>,
}

/// The guide view model. Cheap to clone (a handle).
pub struct GuideVm<P: LiveTvProvider + 'static> {
    inner: Arc<Inner<P>>,
}

impl<P: LiveTvProvider + 'static> Clone for GuideVm<P> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

/// Whether an answer of the network is on its way.
fn pending(state: &GuideState) -> bool {
    matches!(
        state,
        GuideState::Loading
            | GuideState::Cached {
                refreshing: true,
                ..
            }
    )
}

impl<P: LiveTvProvider + 'static> GuideVm<P> {
    /// A guide for one account (`scope`) over `provider`, stored in `cache`. The time zone comes
    /// from `host.zone`, the time from `host.clock`; `sleeper` drives the minute tick.
    pub fn new(
        provider: Arc<P>,
        host: Host,
        cache: EpgCache,
        scope: Scope,
        sleeper: Arc<dyn Sleeper>,
    ) -> Self {
        let now = now_ms(&host);
        let window = GuideWindow::at(now, &*host.zone);
        let live = Live {
            state: GuideState::Idle,
            window,
            opened: false,
            channels: Arc::new(Vec::new()),
            guide_days: None,
            days: Arc::new(Vec::new()),
            ticket: None,
            loaded: BTreeSet::new(),
            requested: BTreeSet::new(),
            unstored: HashMap::new(),
            first_row: 0,
            focused_row: 0,
            empty_channel_answers: 0,
            list_answered: false,
            playing: None,
            order: Vec::new(),
            focus_time: None,
            focus_moved: false,
            out: Vec::new(),
            count: 1,
            min_cell_minutes: 0,
            visible: false,
            tick_loop: 0,
            window_version: 1,
            state_version: 1,
        };
        Self {
            inner: Arc::new(Inner {
                provider,
                host,
                cache,
                scope,
                sleeper,
                bell: Bell::new(),
                list: Mutex::new(None),
                state_snap: Mutex::new(Arc::new(GuideStatePart {
                    version: live.state_version,
                    state: live.state.clone(),
                })),
                live: Mutex::new(live),
            }),
        }
    }

    /// The version of the view model; moves whenever a part changes.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.inner.bell.version()
    }

    /// Waits until the view model is newer than `seen`; names the parts that changed after it
    /// ([`guide_part`]).
    pub fn changed(&self, seen: u64) -> Changed {
        self.inner.bell.changed(seen)
    }

    /// The window part.
    #[must_use]
    pub fn window(&self) -> Arc<GuideWindowPart> {
        let live = self.inner.live();
        Arc::new(GuideWindowPart {
            version: live.window_version,
            window: live.window,
            channels: u32::try_from(self.inner.row_channels(&live).len()).unwrap_or(u32::MAX),
            min_cell_minutes: live.min_cell_minutes,
        })
    }

    /// The state part.
    #[must_use]
    pub fn state(&self) -> Arc<GuideStatePart> {
        Arc::clone(
            &self
                .inner
                .state_snap
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// The days the guide has data for, from today on.
    #[must_use]
    pub fn days(&self) -> Arc<Vec<DayChip>> {
        Arc::clone(&self.inner.live().days)
    }

    /// The ruler ticks of the window (every 30 minutes).
    #[must_use]
    pub fn ruler(&self) -> Vec<RulerTick> {
        // The zone is the host's (a foreign call): never ask it while the guide's lock is held.
        let window = self.inner.live().window;
        window.ruler(&*self.inner.host.zone)
    }

    /// The minute of the now line, clamped into the window.
    #[must_use]
    pub fn now_line_min(&self) -> u32 {
        self.inner.live().window.initial_scroll_minute()
    }

    /// The text of the now tag on the ruler: the local clock as `14:32` (host zone, 24 hours, the
    /// same on every locale like the ruler labels). Moves with the minute tick.
    #[must_use]
    pub fn now_label(&self) -> String {
        local_clock(&self.inner.host, self.inner.now())
    }

    /// "Aktualisiert vor 2 Min." while the guide is stale (or offline with a stored copy) and its fetch time is known,
    /// else `None`. Reads the host clock, so it moves with the minute tick like [`Self::now_label`].
    #[must_use]
    pub fn updated_text(&self) -> Option<String> {
        let tr = Translator::new(self.inner.host.locale.clone());
        crate::live_texts::guide_updated_text(&tr, &self.state().state, self.inner.now())
    }

    /// The row the focus starts on when the guide opens: the playing channel's row, else the row
    /// the focus last rested on (kept inside the list), else the first.
    #[must_use]
    pub fn initial_focus_row(&self) -> u32 {
        let live = self.inner.live();
        let rows = self.inner.row_channels(&live);
        let last = u32::try_from(rows.len().saturating_sub(1)).unwrap_or(u32::MAX);
        let position = |id: &ChannelId| {
            rows.iter()
                .position(|c| c.id == *id)
                .and_then(|i| u32::try_from(i).ok())
        };
        if let Some(id) = &live.playing {
            return position(id).unwrap_or_else(|| live.focused_row.min(last));
        }
        match self.inner.list() {
            // The channel that played last; hidden or gone: the first row.
            Some(list) => list
                .snapshot()
                .last_channel()
                .and_then(|c| position(&c.id))
                .unwrap_or(0),
            None => live.focused_row.min(last),
        }
    }

    /// The index of the cell of `row` that holds instant `t`; the first or last cell when `t` lies
    /// outside a row that has cells.
    #[must_use]
    pub fn cell_at(&self, row: u32, t: UtcMs) -> Option<u32> {
        let cells = self.rows(row, 1).into_iter().next()?.cells;
        cell_for(&cells, t)
    }

    /// Where the focus starts when the guide opens: the row of the channel that played last, the
    /// cell that airs now. A hidden or unknown last channel gives row 0. Remembers the time.
    #[must_use]
    pub fn initial_focus(&self) -> Focus {
        let row = self.initial_focus_row();
        let now = self.inner.now();
        {
            let mut live = self.inner.live();
            live.focus_time = Some(now);
            live.focus_moved = false;
        }
        Focus {
            row,
            cell: self.cell_at(row, now).unwrap_or(0),
        }
    }

    /// The focus after the rows changed. A cell index only holds for the cells it was taken from: a row has one
    /// placeholder cell until its programs arrive, and index 0 is then a program that ended long ago. Until the person
    /// moves, the focus follows what airs now; after that it keeps the time it stands on. A time outside the window
    /// (another day was chosen) leaves `shown` as it is.
    #[must_use]
    pub fn refocus(&self, shown: Focus) -> Focus {
        let now = self.inner.now();
        let time = {
            let mut live = self.inner.live();
            if !live.focus_moved {
                live.focus_time = Some(now);
            }
            live.focus_time
                .filter(|t| live.window.origin <= *t && *t < live.window.end)
        };
        time.and_then(|t| self.cell_at(shown.row, t))
            .map_or(shown, |cell| Focus {
                row: shown.row,
                cell,
            })
    }

    /// The person's focus goes to what `row` shows at `t` (the page turned, a search hit, "now" on a channel).
    /// `None` when the row has no cells.
    pub fn focus_at(&self, row: u32, t: UtcMs) -> Option<Focus> {
        let cell = self.cell_at(row, t)?;
        let mut live = self.inner.live();
        live.focus_time = Some(t);
        live.focus_moved = true;
        Some(Focus { row, cell })
    }

    /// The cell a step from (`row`, `cell`) lands on. Up and down keep the time position (the
    /// cell under the same instant on the next row); left and right step one program, and past
    /// the window edge the window pages to the neighbouring day.
    pub fn neighbour(&self, row: u32, cell: u32, dir: Dir) -> Neighbour {
        let rows = self.inner.row_channels(&self.inner.live());
        let count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let here = self.rows(row, 1).into_iter().next();
        let Some(here) = here else {
            return Neighbour::Edge;
        };
        let current = here.cells.get(cell as usize);
        match dir {
            Dir::Up | Dir::Down => {
                let target = if dir == Dir::Up {
                    row.checked_sub(1)
                } else {
                    row.checked_add(1).filter(|r| *r < count)
                };
                let Some(target) = target else {
                    return Neighbour::Edge;
                };
                let t = {
                    let mut live = self.inner.live();
                    let held = live
                        .focus_time
                        .filter(|t| current.is_some_and(|c| c.start <= *t && *t < c.end));
                    let t = held
                        .or_else(|| current.map(|c| c.start.max(live.window.origin)))
                        .unwrap_or(live.window.now);
                    live.focus_time = Some(t);
                    live.focus_moved = true;
                    t
                };
                Neighbour::Cell(Focus {
                    row: target,
                    cell: self.cell_at(target, t).unwrap_or(0),
                })
            }
            Dir::Left | Dir::Right => {
                let next = if dir == Dir::Left {
                    cell.checked_sub(1)
                } else {
                    Some(cell + 1).filter(|c| (*c as usize) < here.cells.len())
                };
                if let Some(next) = next {
                    let mut live = self.inner.live();
                    live.focus_time = here
                        .cells
                        .get(next as usize)
                        .map(|c| c.start.max(live.window.origin));
                    live.focus_moved = true;
                    return Neighbour::Cell(Focus { row, cell: next });
                }
                self.page_window(row, dir == Dir::Right)
            }
        }
    }

    /// The title of the guide's day sheet in the host's language ("Tag").
    #[must_use]
    pub fn day_sheet_title(&self) -> String {
        Translator::new(self.inner.host.locale.clone()).t("Tag")
    }

    /// The footnote of the guide's day sheet: how many days the server has programme for ("Dein Server hat
    /// Programm für 7 Tage."), counted from the listed day chips.
    #[must_use]
    pub fn day_sheet_footnote(&self) -> String {
        let count = i64::try_from(self.inner.live().days.len()).unwrap_or(i64::MAX);
        Translator::new(self.inner.host.locale.clone()).plural(
            "Dein Server hat Programm für %lld Tage.",
            count,
            &[],
        )
    }

    /// The name of a day chip for the guide's day menu in the host's language: "Heute", "Morgen", then the
    /// weekday and date ("Mi 2.12." / "Wed, Dec 2" / "Ср 2.12.").
    #[must_use]
    pub fn day_title(&self, chip: &DayChip) -> String {
        let tr = Translator::new(self.inner.host.locale.clone());
        let offset = i64::from(self.inner.host.zone.offset_minutes(chip.day_start_utc_ms));
        let local_days = (chip.day_start_utc_ms + offset * MINUTE_MS).div_euclid(DAY_MS);
        day_chip_title(
            &tr,
            self.inner.host.locale.language(),
            chip.label,
            local_days,
        )
    }

    /// When the program of `cell` really ends: a cell is cut at the end of the window, its program may run on.
    #[must_use]
    pub fn program_end(&self, channel: &ChannelId, cell: &swiftly_livetv::GuideCell) -> UtcMs {
        let CellKind::Program(id) = &cell.kind else {
            return cell.end;
        };
        if !cell.clipped_end {
            return cell.end;
        }
        let held = self.inner.live().unstored.get(channel).cloned();
        self.inner
            .cache
            .programs(
                &self.inner.scope,
                std::slice::from_ref(channel),
                cell.start,
                cell.end,
            )
            .into_iter()
            .chain(held.unwrap_or_default())
            .find(|p| p.id == *id)
            .map_or(cell.end, |p| p.end)
    }

    /// The cell `row`/`cell` as text: title, episode, time left or start, genre. `None` for a gap
    /// or a cell that does not exist. For the cells of many rows see [`Self::detailed_rows`].
    #[must_use]
    pub fn cell_detail(&self, row: u32, cell: u32) -> Option<CellDetail> {
        let row = self.read_rows(row, 1).into_iter().next()?;
        let c = row.row.cells.get(cell as usize)?;
        let tr = Translator::new(self.inner.host.locale.clone());
        self.detail_of(&tr, self.inner.now(), &row, c)
    }

    /// [`Self::rows`] with the texts of every cell ([`Self::cell_detail`]), in one read: the order of the whole channel
    /// list and the programs are fetched once, not once per cell. A page that draws forty rows of a list of 500 asks this.
    #[must_use]
    pub fn detailed_rows(
        &self,
        start: u32,
        count: u32,
    ) -> Vec<(GuideRow, Vec<Option<CellDetail>>)> {
        let tr = Translator::new(self.inner.host.locale.clone());
        let now = self.inner.now();
        self.read_rows(start, count)
            .into_iter()
            .map(|r| {
                let cells = r.row.cells.iter();
                let details = cells.map(|c| self.detail_of(&tr, now, &r, c)).collect();
                (r.row, details)
            })
            .collect()
    }

    fn detail_of(
        &self,
        tr: &Translator,
        now: UtcMs,
        row: &ReadRow,
        c: &swiftly_livetv::GuideCell,
    ) -> Option<CellDetail> {
        let program = match &c.kind {
            CellKind::Gap => return None,
            CellKind::Program(id) => row
                .programs
                .iter()
                .find(|p| p.id == *id && p.start < c.end && p.end > c.start),
            CellKind::Block(_) => None,
        };
        let clock = |t: UtcMs| local_clock(&self.inner.host, t);
        let airing = c.start <= now && now < c.end;
        let left = (c.end - now + MINUTE_MS - 1) / MINUTE_MS;
        let remaining_inline = airing.then(|| crate::live_texts::remaining_words(tr, left, false));
        let time_range = format!("{}\u{2013}{}", clock(c.start), clock(c.end));
        let time_text = if airing {
            crate::live_texts::remaining_words(tr, left, true)
        } else if c.start > now {
            tr.t_args("ab %@", &[Arg::Str(clock(c.start))])
        } else {
            tr.t_args(
                "%@ bis %@",
                &[Arg::Str(clock(c.start)), Arg::Str(clock(c.end))],
            )
        };
        let genre = program.and_then(|p| p.genres.first().cloned());
        let meta_text =
            crate::live_texts::detail_meta_text(tr, genre.as_deref(), c.start, c.end, now);
        Some(CellDetail {
            channel: row.row.channel.clone(),
            title: program.map_or_else(|| c.title.clone(), |p| p.title.clone()),
            episode_title: program.and_then(|p| p.episode_title.clone()),
            time_text,
            time_range,
            remaining_inline,
            genre,
            overview: program
                .and_then(|p| p.overview.clone())
                .filter(|o| !o.trim().is_empty()),
            airing,
            meta_text,
            tune_label: crate::live_texts::tune_label(tr, &row.name),
        })
    }

    /// The ready lines of row `row` as a channel row shows them: `at` is `None` for the airing row ("Jetzt"), or the
    /// chosen time (UTC ms) of a time chip. Read from the cache, in the host's language and zone. `None` when the
    /// row does not exist; empty texts when no program airs then.
    #[must_use]
    pub fn row_texts(&self, row: u32, at: Option<UtcMs>) -> Option<crate::live_texts::RowTexts> {
        let channel = self
            .inner
            .row_channels(&self.inner.live())
            .get(row as usize)?
            .id
            .clone();
        let t = at.unwrap_or_else(|| self.inner.now());
        let mut programs = self.inner.cache.programs(
            &self.inner.scope,
            std::slice::from_ref(&channel),
            t - 12 * 60 * MINUTE_MS,
            t + 24 * 60 * MINUTE_MS,
        );
        // The rows show programs the cache refused (offline, a newer generation) from memory; the texts read the same
        // source, or a row that shows its title would have no range and no "Danach" line.
        if programs.is_empty()
            && let Some(extra) = self.inner.live().unstored.get(&channel)
        {
            programs.clone_from(extra);
        }
        let nn = swiftly_livetv::now_next::now_next(&channel, &programs, t);
        let tr = Translator::new(self.inner.host.locale.clone());
        Some(crate::live_texts::row_texts(
            &tr,
            &*self.inner.host.zone,
            &nn,
            at,
        ))
    }

    /// OK or a tap on a cell: a program that airs now tunes its channel (an event for the live
    /// session, see [`take_events`](Self::take_events)); any other program shows its detail.
    pub fn activate(&self, row: u32, cell: u32) -> Activation {
        let Some(detail) = self.cell_detail(row, cell) else {
            return Activation::Nothing;
        };
        if !detail.airing {
            return Activation::Detail(detail);
        }
        let channel = detail.channel;
        self.inner.live().out.push(GuideOut::Tune(channel.clone()));
        Activation::Tune(channel)
    }

    /// The hand-offs for the live session since the last call: feed each [`GuideOut::Tune`] to the
    /// session as a tune of that channel.
    pub fn take_events(&self) -> Vec<GuideOut> {
        std::mem::take(&mut self.inner.live().out)
    }

    /// Switches to the day next to the window; `None` when the guide has no such day.
    fn page_window(&self, row: u32, forward: bool) -> Neighbour {
        let (window, days) = {
            let live = self.inner.live();
            (live.window, Arc::clone(&live.days))
        };
        let (edge, at) = if forward {
            (window.end, window.end)
        } else {
            (window.origin - 1, window.origin - 1)
        };
        let Some(day) = days.iter().rev().find(|d| d.day_start_utc_ms <= edge) else {
            return Neighbour::Edge;
        };
        let next = GuideWindow::for_day(day.day_start_utc_ms, window.now, &*self.inner.host.zone);
        if next.origin == window.origin || next.end <= at || next.origin > at {
            return Neighbour::Edge;
        }
        self.send(GuideIntent::Day(day.day_start_utc_ms));
        self.inner.live().focus_time = Some(at);
        Neighbour::Paged { row, at }
    }

    /// Joins the guide to the channel list: from now on the rows, their order, the group and the
    /// search come from it. Call before the first intent.
    pub fn attach_channel_list(&self, list: Arc<dyn ChannelList>) {
        *self
            .inner
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(list);
    }

    /// What the grid area shows: the rows, or the empty group.
    #[must_use]
    pub fn body(&self) -> GuideBody {
        let Some(list) = self.inner.list() else {
            return GuideBody::Grid;
        };
        let state = list.snapshot();
        if state.view() == ListView::EmptyGroup {
            let group = state.active_group().to_owned();
            // l10n:keep (key: the host translates `GuideBody::EmptyGroup.text_key`)
            let text_key = if group == swiftly_livetv::groups::FAVOURITES {
                "Noch keine Favoriten."
            } else {
                // l10n:keep (key: the host translates `GuideBody::EmptyGroup.text_key`)
                "In „%@“ läuft gerade kein Sender."
            };
            return GuideBody::EmptyGroup { group, text_key };
        }
        GuideBody::Grid
    }

    /// Row indices (in the shown rows) that match the channel list's search text, best first.
    #[must_use]
    pub fn search_hits(&self) -> Vec<u32> {
        self.inner
            .list()
            .map(|l| l.snapshot().search_hits().channels)
            .unwrap_or_default()
    }

    /// `count` rows from row `start`, read from the cache: cells of the window, and whether every
    /// slot of the row has been fetched (`loaded`, else it is a skeleton).
    #[must_use]
    pub fn rows(&self, start: u32, count: u32) -> Vec<GuideRow> {
        let rows = self.read_rows(start, count).into_iter();
        rows.map(|r| r.row).collect()
    }

    fn read_rows(&self, start: u32, count: u32) -> Vec<ReadRow> {
        let (channels, window, min, unstored) = {
            let live = self.inner.live();
            (
                self.inner.row_channels(&live),
                live.window,
                live.min_cell_minutes,
                live.unstored.clone(),
            )
        };
        let from = (start as usize).min(channels.len());
        let to = from.saturating_add(count as usize).min(channels.len());
        let shown = &channels[from..to];
        if shown.is_empty() {
            return Vec::new();
        }
        let ids: Vec<ChannelId> = shown.iter().map(|c| c.id.clone()).collect();
        let cache = &self.inner.cache;
        let scope = &self.inner.scope;
        let mut by_channel: HashMap<ChannelId, Vec<_>> = HashMap::new();
        for p in cache.programs(scope, &ids, window.origin, window.end) {
            by_channel.entry(p.channel.clone()).or_default().push(p);
        }
        let mut unloaded: HashMap<ChannelId, bool> = HashMap::new();
        for slot in cache.slot_state(scope, &ids, window.origin, window.end) {
            let missing = slot.fetched.is_none();
            *unloaded.entry(slot.channel).or_default() |= missing;
        }
        shown
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut programs = by_channel.remove(&c.id).unwrap_or_default();
                let held = unstored.get(&c.id);
                if let Some(extra) = held
                    && programs.is_empty()
                {
                    programs.clone_from(extra);
                }
                ReadRow {
                    row: GuideRow {
                        channel: c.id.clone(),
                        index: u32::try_from(from + i).unwrap_or(u32::MAX),
                        cells: geometry::cells(&programs, &window, min),
                        loaded: held.is_some() || unloaded.get(&c.id) == Some(&false),
                    },
                    name: c.name.clone(),
                    programs,
                }
            })
            .collect()
    }

    /// An intent from the shell. Never blocks; what needs the network runs on the host's spawner.
    pub fn send(&self, intent: GuideIntent) {
        let inner = &self.inner;
        let (sync_job, job) = {
            let mut live = inner.live();
            let sync_job = inner.sync_order(&mut live);
            let job = match intent {
                GuideIntent::Open => inner.open(&mut live),
                GuideIntent::Visible(on) => Inner::visible(inner, &mut live, on),
                GuideIntent::Refresh => inner.refresh(&mut live),
                GuideIntent::ScrollTo { first_row, count } => {
                    inner.show_rows(&mut live, first_row, count)
                }
                GuideIntent::Day(day) => {
                    let w = GuideWindow::for_day(day, now_ms(&inner.host), &*inner.host.zone);
                    inner.set_window(&mut live, w)
                }
                GuideIntent::JumpToNow => {
                    let w = GuideWindow::at(now_ms(&inner.host), &*inner.host.zone);
                    inner.set_window(&mut live, w)
                }
                GuideIntent::Focused(row) => {
                    live.focused_row = row;
                    // A grid that only reports its focus shows that row: its programs are needed.
                    inner.show_rows(&mut live, row, 1)
                }
                GuideIntent::Playing(id) => {
                    live.playing = id;
                    None
                }
                GuideIntent::SetMinCellMinutes(m) => {
                    if live.min_cell_minutes != m {
                        live.min_cell_minutes = m;
                        inner.publish(&mut live, &[W, R]);
                    }
                    None
                }
                GuideIntent::Group(id) => inner.forward(&mut live, ChannelsIntent::Group(id)),
                GuideIntent::FavouritesFirst(on) => {
                    inner.forward(&mut live, ChannelsIntent::FavouritesFirst(on))
                }
                GuideIntent::Search(q) => {
                    if let Some(list) = inner.list() {
                        list.send_intent(ChannelsIntent::Search(q));
                    }
                    inner.publish(&mut live, &[R]);
                    None
                }
                GuideIntent::ListChanged => inner.forward_nothing(&mut live),
            };
            (sync_job, job)
        };
        for job in [sync_job, job].into_iter().flatten() {
            Inner::spawn(inner, job);
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
/// A moment as the local clock `HH:mm` in the host's zone.
fn local_clock(host: &Host, t: UtcMs) -> String {
    let offset = i64::from(host.zone.offset_minutes(t));
    let m = (t + offset * MINUTE_MS).rem_euclid(DAY_MS) / MINUTE_MS;
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn now_ms(host: &Host) -> UtcMs {
    (host.clock.now() * 1000.0) as UtcMs
}

impl<P: LiveTvProvider + 'static> Inner<P> {
    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn list(&self) -> Option<Arc<dyn ChannelList>> {
        self.list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The channels the grid shows, row by row: the channel list's order of the channels the
    /// guide knows, or all of them in server order without a list.
    fn row_channels(&self, live: &Live) -> Arc<Vec<Channel>> {
        let Some(list) = self.list() else {
            return Arc::clone(&live.channels);
        };
        let known: HashMap<&ChannelId, &Channel> =
            live.channels.iter().map(|c| (&c.id, c)).collect();
        Arc::new(
            list.zap_order()
                .iter()
                .filter_map(|id| known.get(id).map(|c| (*c).clone()))
                .collect(),
        )
    }

    /// Remembers the rows the paging record belongs to; when the rows changed (a group chip, a
    /// hidden channel) the record is void: a new generation starts and the shown pages are asked.
    fn sync_order(&self, live: &mut Live) -> Option<Job> {
        let list = self.list()?;
        if !live.opened {
            return None;
        }
        // A guide that opened from a fresh cache asks for no channels of its own: when the list has got newer ones from the
        // server they are the guide's too, or the grid keeps the few of the last start. A running load brings its own.
        if !pending(&live.state) && !live.channels.is_empty() {
            let known: HashSet<&ChannelId> = live.channels.iter().map(|c| &c.id).collect();
            if list.zap_order().iter().any(|id| !known.contains(id)) {
                live.channels = Arc::new(list.snapshot().lineup().to_vec());
            }
        }
        let ids: Vec<ChannelId> = self
            .row_channels(live)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        if ids == live.order {
            return None;
        }
        live.order = ids;
        self.publish(live, &[W, R]);
        self.plan(live, true, false)
    }

    /// Sends an intent to the channel list; the rows follow at once.
    fn forward(&self, live: &mut Live, intent: ChannelsIntent) -> Option<Job> {
        if let Some(list) = self.list() {
            list.send_intent(intent);
        }
        self.sync_order(live)
    }

    /// The list may have changed on its own: look again.
    fn forward_nothing(&self, live: &mut Live) -> Option<Job> {
        self.sync_order(live)
    }

    fn publish(&self, live: &mut Live, parts: &[usize]) {
        let version = self.bell.bump(parts);
        if parts.contains(&W) {
            live.window_version = version;
        }
        if parts.contains(&S) {
            live.state_version = version;
            *self
                .state_snap
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Arc::new(GuideStatePart {
                version,
                state: live.state.clone(),
            });
        }
    }

    /// The one way the state changes.
    fn apply(&self, live: &mut Live, event: GuideEvent) -> Vec<GuideEffect> {
        let (next, effects) = reduce(&live.state, event);
        if next != live.state {
            live.state = next;
            self.publish(live, &[S]);
        }
        effects
    }

    fn current(&self, ticket: &EpgTicket) -> bool {
        self.live()
            .ticket
            .as_ref()
            .is_some_and(|t| t.generation() == ticket.generation())
    }

    fn now(&self) -> UtcMs {
        now_ms(&self.host)
    }

    /// Plans the work after `full` (a refresh that must answer) or a new window.
    fn plan(&self, live: &mut Live, window_changed: bool, full: bool) -> Option<Job> {
        let full = full || (window_changed && pending(&live.state));
        if !(full || window_changed) {
            return self.pages_job(live);
        }
        let ticket = self.cache.begin_refresh(&self.scope);
        live.ticket = Some(ticket.clone());
        live.loaded.clear();
        live.requested.clear();
        live.unstored.clear();
        if full {
            Some(Job::Full { ticket })
        } else {
            self.pages_job(live)
        }
    }

    fn open(&self, live: &mut Live) -> Option<Job> {
        if live.opened {
            // Opened again after a failed load: ask again, as the channel list does. Without this a guide
            // whose first load failed (server asleep, network not up yet) stayed empty until a restart.
            return if matches!(
                live.state,
                GuideState::Stale { .. } | GuideState::Offline { .. }
            ) {
                self.refresh(live)
            } else {
                None
            };
        }
        live.opened = true;
        let now = self.now();
        live.window = GuideWindow::at(now, &*self.host.zone);
        let cached = self.cache.channels(&self.scope);
        let fetched = self
            .cache
            .channels_fetched(&self.scope)
            .map(|s| (s * 1000.0) as UtcMs);
        let rows = cached.len();
        live.channels = Arc::new(cached);
        live.order = self
            .row_channels(live)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        if live.guide_days.is_none() {
            // No answer of the server yet (fresh start or offline): the guide reaches as far as
            // the cache does.
            live.guide_days = self
                .cache
                .programs_end(&self.scope)
                .map(|end| (now, end.saturating_sub(1)));
        }
        self.refresh_days(live, now);
        let mut fetch = !self
            .apply(
                live,
                GuideEvent::Open {
                    cache_rows: rows,
                    fetched,
                },
            )
            .is_empty();
        if let GuideState::Cached {
            refreshing: false,
            fetched,
        } = live.state
            && now - fetched > STALE_AFTER_MS
        {
            fetch |= !self.apply(live, GuideEvent::Begin).is_empty();
        }
        self.publish(live, &[W, R]);
        self.plan(live, false, fetch)
    }

    fn refresh(&self, live: &mut Live) -> Option<Job> {
        if !live.opened {
            return None;
        }
        let event = if matches!(live.state, GuideState::Offline { .. }) {
            self.cache.set_offline(false);
            GuideEvent::CameBack
        } else {
            GuideEvent::Begin
        };
        let fetch = !self.apply(live, event).is_empty();
        self.plan(live, false, fetch)
    }

    fn visible(this: &Arc<Self>, live: &mut Live, on: bool) -> Option<Job> {
        if !on {
            live.visible = false;
            return None;
        }
        if live.visible {
            return None;
        }
        live.visible = true;
        live.tick_loop += 1;
        this.start_ticks(live.tick_loop);
        // Back on screen (or after the app slept): catch up at once.
        this.tick(live)
    }

    fn start_ticks(self: &Arc<Self>, id: u64) {
        let weak: Weak<Self> = Arc::downgrade(self);
        let sleeper = Arc::clone(&self.sleeper);
        self.host.spawner.spawn(Box::pin(async move {
            loop {
                let Some(wait) = weak
                    .upgrade()
                    .map(|inner| seconds_to_next_minute(inner.now()))
                else {
                    return;
                };
                sleeper.sleep(wait).await;
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let job = {
                    let mut live = inner.live();
                    if !live.visible || live.tick_loop != id {
                        return;
                    }
                    inner.tick(&mut live)
                };
                if let Some(job) = job {
                    Self::spawn(&inner, job);
                }
            }
        }));
    }

    /// The now line moves; the window rebases at its end or at local midnight; the guide
    /// refreshes when it is 15 minutes old.
    fn tick(&self, live: &mut Live) -> Option<Job> {
        if !live.opened {
            return None;
        }
        let now = self.now();
        live.window = live.window.with_now(now);
        let rebased = live.window.rebase(now, &*self.host.zone);
        if let Some(w) = rebased {
            live.window = w;
        }
        // Local midnight moves "Today", also while the window shows another day and so never
        // rebases.
        let today = day_start_in(&*self.host.zone, now);
        if live.days.first().map(|d| d.day_start_utc_ms) != Some(today) {
            self.refresh_days(live, now);
        }
        self.publish(live, &[W, R]);
        // Nothing was ever loaded: a failed first load is tried again while the guide is on screen.
        if live.channels.is_empty()
            && matches!(
                live.state,
                GuideState::Stale { .. } | GuideState::Offline { .. }
            )
        {
            return self.refresh(live);
        }
        let mut fetch = !self.apply(live, GuideEvent::Tick(now)).is_empty();
        if let GuideState::Cached {
            refreshing: false,
            fetched,
        } = live.state
            && now - fetched > STALE_AFTER_MS
        {
            fetch |= !self.apply(live, GuideEvent::Begin).is_empty();
        }
        self.plan(live, rebased.is_some(), fetch)
    }

    /// Shows another window: nothing happens when it is the same one.
    fn set_window(&self, live: &mut Live, window: GuideWindow) -> Option<Job> {
        if !live.opened {
            live.window = window;
            return None;
        }
        let same = window.origin == live.window.origin && window.end == live.window.end;
        live.window = window;
        self.publish(live, &[W, R]);
        if same {
            return None;
        }
        self.refresh_days(live, window.now);
        self.plan(live, true, false)
    }

    fn refresh_days(&self, live: &mut Live, now: UtcMs) {
        let last = live.guide_days.map_or(now, |(_, to)| to.max(now));
        let zone = &*self.host.zone;
        let mut days = Vec::new();
        let mut day = day_start_in(zone, now);
        let today = day;
        while days.len() < MAX_DAYS {
            let label = match days.len() {
                0 => DayLabel::Today,
                1 => DayLabel::Tomorrow,
                _ => {
                    let local = day + i64::from(zone.offset_minutes(day)) * MINUTE_MS;
                    DayLabel::Weekday(
                        u8::try_from((local.div_euclid(DAY_MS) + 3).rem_euclid(7)).unwrap_or(0),
                    )
                }
            };
            days.push(DayChip {
                day_start_utc_ms: day,
                label,
                is_today: day == today,
            });
            day = next_day_start_in(zone, day);
            if day > last {
                break;
            }
        }
        let days = Arc::new(days);
        if *days != *live.days {
            live.days = days;
            self.publish(live, &[D]);
        }
    }

    /// Whether the cache holds every slot of the channels of `page` fresh over the window.
    fn page_fresh(&self, live: &Live, page: u32) -> bool {
        let channels = self.row_channels(live);
        let rows = page_rows(page, channels.len());
        let ids: Vec<ChannelId> = channels[rows].iter().map(|c| c.id.clone()).collect();
        let slots = self
            .cache
            .slot_state(&self.scope, &ids, live.window.origin, live.window.end);
        !slots.is_empty() && slots.iter().all(|s| s.fresh)
    }

    /// Takes the pages of the shown rows that still have to be fetched and marks them requested.
    /// A lineup-wide server takes every page at once. `force` skips the freshness check (a refresh
    /// the user or the 15-minute rule asked for).
    fn claim(&self, live: &mut Live, force: bool) -> Vec<u32> {
        let total = u32::try_from(self.row_channels(live).len()).unwrap_or(u32::MAX);
        let mut need: Vec<u32> = pages_for(live.first_row, live.count, total)
            .into_iter()
            .filter(|p| !live.loaded.contains(p) && !live.requested.contains(p))
            .collect();
        if !force {
            need.retain(|p| {
                if self.page_fresh(live, *p) {
                    live.loaded.insert(*p);
                    false
                } else {
                    true
                }
            });
        }
        if need.is_empty() {
            return need;
        }
        if self.provider.guide_scope() == GuideScope::Global {
            need = (0..total.div_ceil(PAGE_ROWS))
                .filter(|p| !live.loaded.contains(p) && !live.requested.contains(p))
                .collect();
        }
        live.requested.extend(need.iter().copied());
        need
    }

    /// The shell shows `count` rows from `first_row`. A step that stays within [`SCROLL_SLACK`] of the
    /// rows last looked at changes nothing: their pages were asked for with the overlap around them
    /// (and after a failure the next tick asks again, not every step).
    fn show_rows(&self, live: &mut Live, first_row: u32, count: u32) -> Option<Job> {
        let end = first_row.saturating_add(count.max(1));
        let known_end = live.first_row.saturating_add(live.count.max(1));
        if first_row.saturating_add(SCROLL_SLACK) >= live.first_row
            && end <= known_end.saturating_add(SCROLL_SLACK)
        {
            return None;
        }
        live.first_row = first_row;
        live.count = count;
        self.pages_job(live)
    }

    /// Pages for the shown rows, while no refresh is in front and the network is reachable.
    fn pages_job(&self, live: &mut Live) -> Option<Job> {
        if !live.opened
            || self.row_channels(live).is_empty()
            || pending(&live.state)
            || matches!(live.state, GuideState::Offline { .. })
        {
            return None;
        }
        let pages = self.claim(live, false);
        if pages.is_empty() {
            return None;
        }
        let ticket = match &live.ticket {
            Some(t) => t.clone(),
            None => {
                let t = self.cache.begin_refresh(&self.scope);
                live.ticket = Some(t.clone());
                t
            }
        };
        Some(Job::Pages {
            ticket,
            window: live.window,
            pages,
        })
    }

    fn spawn(this: &Arc<Self>, job: Job) {
        let ticket = match &job {
            Job::Full { ticket } | Job::Pages { ticket, .. } => ticket.clone(),
        };
        let task = Arc::clone(this);
        let lost = Arc::clone(this);
        this.host.spawn_guarded(
            Box::pin(async move {
                match job {
                    Job::Full { ticket } => task.run_full(&ticket).await,
                    Job::Pages {
                        ticket,
                        window,
                        pages,
                    } => match task.fetch_pages(&ticket, window, &pages).await {
                        Ok(()) => task.caught_up(&ticket),
                        Err(f) => task.fail(&ticket, f),
                    },
                }
            }),
            move || lost.fail(&ticket, GuideFailure::Server),
        );
    }

    /// The programs a failed load left out came with a later try (F-249): with the list of that load and every shown
    /// page there, the guide is no longer stale.
    fn caught_up(&self, ticket: &EpgTicket) {
        if !self.current(ticket) {
            return;
        }
        let mut live = self.live();
        let total = u32::try_from(self.row_channels(&live).len()).unwrap_or(u32::MAX);
        if !matches!(live.state, GuideState::Stale { .. })
            || !live.list_answered
            || total == 0
            || !pages_for(live.first_row, live.count, total)
                .iter()
                .all(|p| live.loaded.contains(p))
        {
            return;
        }
        let at = self.now();
        self.apply(&mut live, GuideEvent::CaughtUp { at });
    }

    async fn run_full(&self, ticket: &EpgTicket) {
        match self.full(ticket).await {
            Ok(()) => {}
            Err(f) => self.fail(ticket, f),
        }
    }

    /// Availability, the whole channel list, then the pages of the shown rows.
    async fn full(&self, ticket: &EpgTicket) -> Result<(), GuideFailure> {
        self.live().list_answered = false;
        // Both at once: on a slow server the list would start seconds late, and miss the one the channel rows are
        // already fetching. The answer of the availability still goes first.
        let availability = pin!(self.provider.availability());
        let list = pin!(self.provider.all_channels());
        let (availability, list) = match select(availability, list).await {
            Either::Left((availability, list)) => (availability?, Either::Left(list)),
            Either::Right((list, availability)) => (availability.await?, Either::Right(list)),
        };
        if !self.current(ticket) {
            return Ok(());
        }
        if !availability.enabled {
            return Err(GuideFailure::NoLiveTv);
        }
        let list = match list {
            Either::Left(coming) => coming.await?,
            Either::Right(list) => list?,
        };
        // The cache is written without the guide's lock: a getter must never wait for a write.
        let had_channels = {
            let live = self.live();
            if !live
                .ticket
                .as_ref()
                .is_some_and(|t| t.generation() == ticket.generation())
            {
                return Ok(());
            }
            self.cache.set_offline(false);
            !live.channels.is_empty()
        };
        // The first empty list while the cache holds channels is no update (the server may be
        // refreshing its own guide): keep what is stored and shown. A second one in a row
        // means the channels are really gone: clear them.
        if list.is_empty() && had_channels {
            let mut live = self.live();
            if !live
                .ticket
                .as_ref()
                .is_some_and(|t| t.generation() == ticket.generation())
            {
                return Ok(());
            }
            let at = self.now();
            live.empty_channel_answers += 1;
            if live.empty_channel_answers == 1 {
                self.apply(&mut live, GuideEvent::Answered { rows: 0, at });
                return Ok(());
            }
            live.empty_channel_answers = 0;
            let _ = self.cache.put_channels(ticket, &list);
            live.channels = Arc::new(Vec::new());
            live.unstored.clear();
            self.apply(&mut live, GuideEvent::Cleared);
            self.publish(&mut live, &[W, R]);
            return Ok(());
        }
        let written = self.cache.put_channels(ticket, &list);
        // The stored order wins only when this very list was stored; otherwise the cache
        // still holds an older list and the fetched one is what the view shows.
        let channels = if matches!(written, Ok(PutOutcome::Stored)) {
            let stored = self.cache.channels(&self.scope);
            if stored.is_empty() { list } else { stored }
        } else {
            list
        };
        let (pages, window) = {
            let mut live = self.live();
            if !live
                .ticket
                .as_ref()
                .is_some_and(|t| t.generation() == ticket.generation())
            {
                return Ok(());
            }
            live.empty_channel_answers = 0;
            live.guide_days = Some(availability.guide_days);
            let now = self.now();
            self.refresh_days(&mut live, now);
            live.channels = Arc::new(channels);
            live.list_answered = true;
            live.order = self
                .row_channels(&live)
                .iter()
                .map(|c| c.id.clone())
                .collect();
            self.publish(&mut live, &[W, R]);
            (self.claim(&mut live, true), live.window)
        };
        self.fetch_pages(ticket, window, &pages).await?;
        let (pages, window) = {
            let mut live = self.live();
            if !live
                .ticket
                .as_ref()
                .is_some_and(|t| t.generation() == ticket.generation())
            {
                return Ok(());
            }
            let rows = live.channels.len();
            let at = self.now();
            self.apply(&mut live, GuideEvent::Answered { rows, at });
            // Rows the shell scrolled to while the refresh was on its way.
            (self.claim(&mut live, false), live.window)
        };
        self.fetch_pages(ticket, window, &pages).await
    }

    /// Fetches `pages` (a lineup-wide server: everything in one call) and stores them. Stops
    /// quietly when the generation has been replaced.
    async fn fetch_pages(
        &self,
        ticket: &EpgTicket,
        window: GuideWindow,
        pages: &[u32],
    ) -> Result<(), GuideFailure> {
        if pages.is_empty() {
            return Ok(());
        }
        let channels = {
            let live = self.live();
            self.row_channels(&live)
        };
        let all = u32::try_from(channels.len())
            .unwrap_or(u32::MAX)
            .div_ceil(PAGE_ROWS);
        let groups: Vec<Vec<u32>> = if self.provider.guide_scope() == GuideScope::Global {
            vec![(0..all).collect()]
        } else {
            pages.iter().map(|p| vec![*p]).collect()
        };
        for group in groups {
            let ids: Vec<ChannelId> = group
                .iter()
                .flat_map(|p| {
                    channels[page_rows(*p, channels.len())]
                        .iter()
                        .map(|c| c.id.clone())
                })
                .collect();
            let programs = self
                .provider
                .programs(&ids, window.origin, window.end, ticket.generation())
                .await?;
            if !self.current(ticket) {
                return Ok(());
            }
            // Written in small steps and without the guide's lock: a getter waits for at most one
            // step, never for the whole answer.
            let mut by_channel: HashMap<ChannelId, Vec<Program>> = HashMap::new();
            for p in programs {
                by_channel.entry(p.channel.clone()).or_default().push(p);
            }
            let mut refused: HashMap<ChannelId, Vec<Program>> = HashMap::new();
            let steps: Vec<&[ChannelId]> = ids.chunks(WRITE_STEP_CHANNELS).collect();
            let last = steps.len().saturating_sub(1);
            for (i, step) in steps.into_iter().enumerate() {
                let mut part: Vec<Program> = step
                    .iter()
                    .flat_map(|id| by_channel.remove(id).unwrap_or_default())
                    .collect();
                if i == last {
                    // Programs of channels that were not asked for ride with the last step.
                    part.extend(by_channel.drain().flat_map(|(_, v)| v));
                }
                let stored =
                    self.cache
                        .put_programs(ticket, step, window.origin, window.end, &part);
                if !matches!(stored, Ok(PutOutcome::Stored)) {
                    // Never lose fetched data: show it, but the cache does not count it.
                    for id in step {
                        refused.entry(id.clone()).or_default();
                    }
                    for p in part {
                        refused.entry(p.channel.clone()).or_default().push(p);
                    }
                }
                // Let a waiting reader in between two steps.
                std::thread::yield_now();
            }
            let mut live = self.live();
            if !live
                .ticket
                .as_ref()
                .is_some_and(|t| t.generation() == ticket.generation())
            {
                return Ok(());
            }
            live.unstored.extend(refused);
            for p in &group {
                live.requested.remove(p);
                live.loaded.insert(*p);
            }
            self.publish(&mut live, &[R]);
        }
        Ok(())
    }

    /// A fetch of this generation failed: no connection is its own state, anything else is a
    /// failure; both go through the reducer.
    fn fail(&self, ticket: &EpgTicket, failure: GuideFailure) {
        let mut live = self.live();
        if !live
            .ticket
            .as_ref()
            .is_some_and(|t| t.generation() == ticket.generation())
        {
            return;
        }
        live.requested.clear();
        let event = if failure == GuideFailure::Offline {
            self.cache.set_offline(true);
            GuideEvent::WentOffline
        } else {
            GuideEvent::Failed(failure)
        };
        self.apply(&mut live, event);
    }
}

/// The row range of `page` in a list of `total` channels.
fn page_rows(page: u32, total: usize) -> std::ops::Range<usize> {
    let from = (page as usize * PAGE_ROWS as usize).min(total);
    from..(from + PAGE_ROWS as usize).min(total)
}

/// Civil (year, month, day) of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The text of a day chip. `local_days` = local calendar days since 1970-01-01; `weekday` 0 = Monday.
fn day_chip_title(tr: &Translator, language: &str, label: DayLabel, local_days: i64) -> String {
    match label {
        DayLabel::Today => tr.t("Heute"),
        DayLabel::Tomorrow => tr.t("Morgen"),
        DayLabel::Weekday(weekday) => {
            let (_, month, day) = civil_from_days(local_days);
            let i = usize::from(weekday.min(6));
            match language {
                "de" => {
                    const W: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
                    format!("{} {day}.{month}.", W[i])
                }
                "ru" => {
                    const W: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
                    format!("{} {day}.{month}.", W[i])
                }
                _ => {
                    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                    const M: [&str; 12] = [
                        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
                        "Nov", "Dec",
                    ];
                    format!("{}, {} {day}", W[i], M[(month as usize - 1) % 12])
                }
            }
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::{DayLabel, cell_for, civil_from_days, day_chip_title, page_rows};
    use swiftly_l10n::{Locale, Translator};
    use swiftly_livetv::{CellKind, GuideCell};

    fn cell(start: i64, end: i64) -> GuideCell {
        GuideCell {
            start,
            end,
            start_min: 0,
            end_min: 0,
            kind: CellKind::Gap,
            title: String::new(),
            clipped_start: false,
            clipped_end: false,
            airing: false,
            label: String::new(),
        }
    }

    #[test]
    fn cell_for_clamps_outside_instants_to_the_first_or_last_cell() {
        assert_eq!(cell_for(&[], 5), None, "an empty row has no cell");
        let row = [cell(100, 200), cell(200, 300)];
        assert_eq!(cell_for(&row, 50), Some(0), "before the row");
        assert_eq!(cell_for(&row, 100), Some(0));
        assert_eq!(cell_for(&row, 199), Some(0));
        assert_eq!(
            cell_for(&row, 200),
            Some(1),
            "a shared boundary belongs to the later cell"
        );
        assert_eq!(
            cell_for(&row, 300),
            Some(1),
            "the window end belongs to the last cell"
        );
        assert_eq!(cell_for(&row, 9_999), Some(1), "after the row");
    }

    #[test]
    fn page_rows_cover_the_list_and_never_overrun() {
        assert_eq!(page_rows(0, 160), 0..75);
        assert_eq!(page_rows(1, 160), 75..150);
        assert_eq!(page_rows(2, 160), 150..160);
        assert_eq!(page_rows(3, 160), 160..160, "a page past the end is empty");
        assert_eq!(page_rows(0, 0), 0..0);
        assert_eq!(page_rows(0, 75), 0..75);
        assert_eq!(page_rows(1, 75), 75..75);
        assert_eq!(
            page_rows(u32::MAX, 10),
            10..10,
            "a huge page number stays inside the list"
        );
    }

    #[test]
    fn civil_dates_around_epoch_leap_days_and_century_rules() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(
            civil_from_days(11_016),
            (2000, 2, 29),
            "2000 is a leap year"
        );
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(19_783), (2024, 3, 1));
        assert_eq!(
            civil_from_days(19_723 + 365),
            (2024, 12, 31),
            "2024 has 366 days"
        );
        assert_eq!(
            civil_from_days(-25_508),
            (1900, 3, 1),
            "1900 is no leap year"
        );
    }

    #[test]
    fn day_chip_titles_per_language_and_weekday_bounds() {
        let de = Translator::new(Locale::parse("de"));
        let en = Translator::new(Locale::parse("en"));
        let ru = Translator::new(Locale::parse("ru"));
        // 2020-12-02 was a Wednesday (index 2); days since epoch 18_598.
        assert_eq!(
            day_chip_title(&de, "de", DayLabel::Weekday(2), 18_598),
            "Mi 2.12."
        );
        assert_eq!(
            day_chip_title(&ru, "ru", DayLabel::Weekday(2), 18_598),
            "Ср 2.12."
        );
        assert_eq!(
            day_chip_title(&en, "en", DayLabel::Weekday(2), 18_598),
            "Wed, Dec 2"
        );
        assert_eq!(
            day_chip_title(&en, "fr", DayLabel::Weekday(6), 18_598),
            "Sun, Dec 2",
            "other languages use English"
        );
        assert_eq!(
            day_chip_title(&de, "de", DayLabel::Weekday(200), 18_598),
            "So 2.12.",
            "weekday is clamped"
        );
        assert_eq!(day_chip_title(&de, "de", DayLabel::Today, 0), "Heute");
        assert_eq!(day_chip_title(&de, "de", DayLabel::Tomorrow, 0), "Morgen");
        assert_eq!(day_chip_title(&en, "en", DayLabel::Today, 0), "Today");
        assert_eq!(day_chip_title(&en, "en", DayLabel::Tomorrow, 0), "Tomorrow");
    }
}
