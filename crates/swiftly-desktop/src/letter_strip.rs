//! `AlphabetRail`: the index strip beside a grid in the order "By name". One component for the library's lists and the page
//! of a collection: what it draws ([`StripPart`], [`node`]) and what it remembers ([`Strip`]: the letter under the finger,
//! the last one jumped to and the jump that waits for its page). A press or a slide along it is one gesture; every new
//! letter under it jumps once.

use crate::home::ins;
use crate::net::AppTransport;
use std::rc::Rc;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment};
use swiftly_library::library_filter::Sorting;
use swiftly_rules::alphabet_index::{AlphabetIndex, Entry};
use swiftly_ui::components::color;
use swiftly_ui::{Cx, Node};
use swiftly_vm::{GridPart, LibraryIntent, LibraryVm};

/// Width of the strip (`AlphabetRail.width`).
pub(crate) const WIDTH: f32 = 22.0;
/// How far left of the strip a press still counts (a letter is small).
const HIT_SLOP: f32 = 8.0;
/// The smallest row a letter gets (`AlphabetRail.minimumRow`); below it the strip condenses.
const MINIMUM_ROW: f32 = 14.0;
/// The row of the strip in the library's lists of the Mac (`compactRow: 17`).
pub(crate) const COMPACT_ROW: f32 = 17.0;

/// Where a strip sits on its page: distance from the trailing edge, top and height of its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub inset: f32,
    pub top: f32,
    pub height: f32,
    /// A fixed row (`compactRow`): the strip stands centred in its box instead of spreading over all of it.
    pub compact: Option<f32>,
}

/// What the strip draws.
#[derive(Clone, PartialEq)]
pub(crate) struct StripPart {
    shown: Vec<Entry>,
    lit: Option<String>,
    row: f32,
    inset: f32,
    top: f32,
    height: f32,
}

/// Letters in 11/600, the lit one in the accent colour, a dot between the steps of a scale; placed from the top trailing
/// corner of the page.
/// Design name: AlphabetRail
pub(crate) fn node(cx: &Cx, r: &StripPart) -> Node {
    let mut col: Vec<Node> = Vec::new();
    for e in &r.shown {
        if e.gap {
            col.push(
                Node::rect(color(color::TEXT_TERTIARY), 1.5)
                    .frame(Some(3.0), Some(3.0), Alignment::CENTER)
                    .frame(
                        Some(WIDTH),
                        Some(r.row * AlphabetIndex::GAP_SHARE as f32),
                        Alignment::CENTER,
                    ),
            );
        }
        let c = if r.lit.as_deref() == Some(e.letter.as_str()) {
            crate::look_glow::accent()
        } else {
            color::TEXT_SECONDARY
        };
        col.push(
            crate::home::text(
                cx,
                &e.label,
                swiftly_design::TextStyle {
                    size: swiftly_design::tokens_generated::desktop::TEXT_OVERLINE_GROUP.size,
                    weight: 600,
                    tracking: 0.0,
                    uppercase: false,
                },
                c,
                Some(1),
                swiftly_text::Align::Center,
            )
            .frame(Some(WIDTH), Some(r.row), Alignment::CENTER),
        );
    }
    let strip = Node::vstack(Align::Center, Some(0.0), col).frame(
        Some(WIDTH),
        Some(r.height),
        Alignment::TOP,
    );
    strip.padding(ins(r.top, 0.0, 0.0, r.inset))
}

/// The state of the strip of one grid.
#[derive(Default)]
pub(crate) struct Strip {
    /// The entries, with the version and the order of the grid they were built for.
    index: Option<(u64, Sorting, Rc<AlphabetIndex>)>,
    /// The letter under the finger, the last one jumped to (until the grid is there) and the one waiting for its page.
    touched: Option<String>,
    held: Option<(String, f64)>,
    pending: Option<String>,
    /// The largest scroll offset seen while a jump waited for the picture to catch up with the loaded pages.
    jump_max: Option<f64>,
    top_key: Option<String>,
}

impl Strip {
    /// The entry lit now: the one touched, the one jumped to, else that of the topmost title.
    pub fn lit(&self) -> Option<String> {
        self.touched
            .clone()
            .or_else(|| self.held.as_ref().map(|h| h.0.clone()))
            .or_else(|| self.top_key.clone())
    }

    /// The strip at `place`; `None` when it is switched off, the order has none or there is no room.
    pub fn part(&self, place: Place) -> Option<StripPart> {
        let (_, _, index) = self.index.as_ref()?;
        if !index.is_shown() || !crate::live::alphabet_shown() || place.height < 2.0 * MINIMUM_ROW {
            return None;
        }
        let slots = (place.height / place.compact.unwrap_or(MINIMUM_ROW)) as i64;
        let shown = index.condensed(slots.max(2));
        let rows = AlphabetIndex::rows(&shown) as f32;
        let fitted = place.height / rows.max(1.0);
        let row = place.compact.map_or(fitted, |c| c.min(fitted));
        let height = row * rows;
        let top = if place.compact.is_some() {
            place.top + (place.height - height) / 2.0
        } else {
            place.top
        };
        Some(StripPart {
            shown,
            lit: self.lit(),
            row,
            inset: place.inset,
            top,
            height,
        })
    }

    /// Rebuilds the entries when the list or its order changed.
    pub fn follow(&mut self, vm: &LibraryVm<AppTransport>, version: u64, sorting: Sorting) {
        let known = self.index.as_ref();
        if known.is_none_or(|(v, so, _)| *v != version || *so != sorting) {
            self.index = Some((version, sorting, Rc::new(vm.alphabet())));
        }
    }

    /// Asks for the first title under an entry; [`Strip::target`] says where it is once it is loaded.
    pub fn jump_to(&mut self, key: &str) {
        self.pending = Some(key.to_owned());
        self.jump_max = None;
    }

    /// Whether a jump still waits.
    pub fn waits(&self) -> bool {
        self.pending.is_some()
    }

    /// The scroll offset a waiting jump leads to, or the next page is asked for and it waits on (`jumpTarget`). `place`
    /// gives the offset of the title at an index, `max` is the largest offset of the scroll view.
    ///
    /// The jump stays pending until the scroll view can reach the row: the content of the last picture may still be
    /// shorter than the pages loaded since (a clamped scroll would land on the wrong rows and never be repeated). A
    /// target the content really cannot reach (the last rows) is held at the end once the content stopped growing.
    pub fn target(
        &mut self,
        vm: &LibraryVm<AppTransport>,
        max: Option<f64>,
        place: impl Fn(usize) -> f64,
    ) -> Option<f64> {
        let key = self.pending.clone()?;
        let (_, _, index) = self.index.clone()?;
        let loaded = vm.grid().tiles.len();
        if let Some(i) = vm.jump_target(&key, &index).filter(|i| *i < loaded) {
            let y = place(i).max(0.0);
            let reachable = max.is_some_and(|mx| y <= mx + 0.5);
            let settled = max.is_some() && max == self.jump_max;
            if reachable || settled {
                self.pending = None;
                self.jump_max = None;
                return Some(y);
            }
            // The picture has to catch up with the loaded pages first; look again with the next frame.
            self.jump_max = max;
        } else if vm.status().more_available && !vm.status().loading_more {
            self.jump_max = None;
            vm.send(LibraryIntent::LoadMore);
        } else if !vm.status().more_available {
            self.pending = None;
            self.jump_max = None;
        }
        None
    }

    /// The topmost loaded title (at `first`) decides the lit entry; the last one jumped to stays lit until the grid is
    /// there, at most `HOLD_SECONDS`.
    pub fn settle(
        &mut self,
        vm: &LibraryVm<AppTransport>,
        grid: &GridPart,
        first: usize,
        now: f64,
    ) {
        if let Some((_, _, index)) = &self.index
            && let Some(t) = grid
                .tiles
                .get(first.min(grid.tiles.len().saturating_sub(1)))
        {
            self.top_key = vm.key_of(&t.id, index);
        }
        let over = |(k, since): &(String, f64)| {
            now - since > AlphabetIndex::HOLD_SECONDS as f64 * 1000.0
                || Some(k) == self.top_key.as_ref()
        };
        if self.held.as_ref().is_some_and(over) {
            self.held = None;
        }
    }

    /// The finger is on the strip.
    pub fn is_touched(&self) -> bool {
        self.touched.is_some()
    }

    /// A press at `(x, y)` or a slide to it in a page `width` wide: a new entry under it jumps once. True when the point
    /// is on the strip or the finger already slides along it.
    pub fn touch(&mut self, r: &StripPart, x: f32, y: f32, width: f32) -> bool {
        // The strip is drawn 22 wide; the hit target reaches from a little left of it to the window edge.
        let inside = x >= width - r.inset - WIDTH - HIT_SLOP
            && x <= width
            && y >= r.top
            && y <= r.top + r.height;
        if !inside && self.touched.is_none() {
            return false;
        }
        let local = f64::from((y - r.top).clamp(0.0, r.height));
        if let Some(e) = AlphabetIndex::entry_at(local, f64::from(r.height), &r.shown)
            && self.touched.as_ref() != Some(&e.letter)
        {
            let letter = e.letter.clone();
            self.touched = Some(letter.clone());
            self.jump_to(&letter);
        }
        true
    }

    /// The finger lifts; true when it was on the strip.
    pub fn release(&mut self, now: f64) -> bool {
        let Some(k) = self.touched.take() else {
            return false;
        };
        self.held = Some((k, now));
        true
    }
}
