//! G-3: turns one channel's programs into the cells of a guide row. UI-free: minutes, never points.

use crate::model::{CellKind, GuideCell, GuideWindow, Program, ProgramId, UtcMs};
use crate::time::MINUTE_MS;

/// A hole shorter than this is absorbed by its neighbour instead of becoming a `Gap`.
const MIN_GAP_MS: i64 = MINUTE_MS;

/// Minute offset of `t` from the origin, rounded to the nearest minute; monotone, so neighbouring
/// cells tile exactly.
fn minute_of(t: UtcMs, origin: UtcMs) -> u32 {
    u32::try_from((t - origin + MINUTE_MS / 2).div_euclid(MINUTE_MS)).unwrap_or(0)
}

/// One program clipped into the window, still a single program.
struct Piece<'a> {
    program: &'a Program,
    start: UtcMs,
    end: UtcMs,
    clipped_start: bool,
    clipped_end: bool,
}

/// Cells that cover `[origin, end]` of the window exactly, in order.
///
/// Programs outside the window or with `end <= start` are dropped, a program that starts before
/// the previous one ends is skipped, holes become `Gap` cells, and runs of two or more programs
/// shorter than `min_minutes` become one `Block`.
pub fn cells(programs: &[Program], window: &GuideWindow, min_minutes: u32) -> Vec<GuideCell> {
    let pieces = pieces(programs, window);
    let min_ms = i64::from(min_minutes) * MINUTE_MS;

    // Spans in order, holes included (a hole of at least a minute is a gap).
    let mut spans: Vec<Span> = Vec::new();
    let mut cursor = window.origin;
    for p in pieces {
        if p.start - cursor >= MIN_GAP_MS {
            spans.push(Span::gap(cursor, p.start));
        } else if p.start > cursor {
            // Sub-minute hole: the previous span grows; before the first program it is absorbed
            // by the program itself (it starts at the origin).
            match spans.last_mut() {
                Some(last) => last.end = p.start,
                None => {
                    let mut lead = Span::piece(&p, min_ms);
                    lead.start = window.origin;
                    cursor = lead.end;
                    spans.push(lead);
                    continue;
                }
            }
        }
        spans.push(Span::piece(&p, min_ms));
        cursor = p.end;
    }
    if window.end - cursor >= MIN_GAP_MS || spans.is_empty() {
        spans.push(Span::gap(cursor, window.end));
    } else if let Some(last) = spans.last_mut() {
        last.end = window.end;
    }

    merge_short_runs(spans)
        .into_iter()
        .map(|s| s.into_cell(window))
        .collect()
}

fn pieces<'a>(programs: &'a [Program], window: &GuideWindow) -> Vec<Piece<'a>> {
    let mut valid: Vec<&Program> = programs
        .iter()
        .filter(|p| p.is_valid() && p.end > window.origin && p.start < window.end)
        .collect();
    // Stable: equal starts keep the server's order.
    valid.sort_by_key(|p| p.start);
    let mut out: Vec<Piece<'_>> = Vec::with_capacity(valid.len());
    let mut prev_end = window.origin;
    for p in valid {
        let start = p.start.max(window.origin);
        let end = p.end.min(window.end);
        if start < prev_end || end <= start {
            continue;
        }
        prev_end = end;
        out.push(Piece {
            program: p,
            start,
            end,
            clipped_start: p.start < window.origin,
            clipped_end: p.end > window.end,
        });
    }
    out
}

/// A cell under construction.
struct Span {
    start: UtcMs,
    end: UtcMs,
    ids: Vec<ProgramId>,
    titles: Vec<String>,
    /// Gap when `ids` is empty.
    short: bool,
    clipped_start: bool,
    clipped_end: bool,
}

impl Span {
    fn gap(start: UtcMs, end: UtcMs) -> Self {
        Self {
            start,
            end,
            ids: Vec::new(),
            titles: Vec::new(),
            short: false,
            clipped_start: false,
            clipped_end: false,
        }
    }

    fn piece(p: &Piece<'_>, min_ms: i64) -> Self {
        Self {
            start: p.start,
            end: p.end,
            ids: vec![p.program.id.clone()],
            titles: vec![p.program.title.clone()],
            short: p.end - p.start < min_ms,
            clipped_start: p.clipped_start,
            clipped_end: p.clipped_end,
        }
    }

    fn is_gap(&self) -> bool {
        self.ids.is_empty()
    }

    fn into_cell(self, window: &GuideWindow) -> GuideCell {
        let start_min = minute_of(self.start, window.origin);
        let end_min = minute_of(self.end, window.origin);
        let airing = self.start <= window.now && window.now < self.end;
        let (kind, title) = match self.ids.len() {
            0 => (CellKind::Gap, String::new()),
            1 => (
                CellKind::Program(self.ids[0].clone()),
                self.titles[0].clone(),
            ),
            _ => (CellKind::Block(self.ids.clone()), self.titles.join(" / ")),
        };
        let label = format!(
            "{}{}{}",
            title,
            if title.is_empty() { "" } else { ", " },
            time_range(self.start, self.end, window.tz_offset_min)
        );
        GuideCell {
            start: self.start,
            end: self.end,
            start_min,
            end_min,
            kind,
            title,
            clipped_start: self.clipped_start,
            clipped_end: self.clipped_end,
            airing,
            label,
        }
    }
}

/// Runs of at least two adjacent short program spans become one block span.
fn merge_short_runs(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    let mut run: Vec<Span> = Vec::new();
    let flush = |run: &mut Vec<Span>, out: &mut Vec<Span>| {
        if run.len() >= 2 {
            let mut it = run.drain(..);
            if let Some(mut first) = it.next() {
                for s in it {
                    first.end = s.end;
                    first.ids.extend(s.ids);
                    first.titles.extend(s.titles);
                    first.clipped_end = s.clipped_end;
                }
                out.push(first);
            }
        } else {
            out.append(run);
        }
    };
    for s in spans {
        if !s.is_gap() && s.short {
            run.push(s);
        } else {
            flush(&mut run, &mut out);
            out.push(s);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Local `HH:MM-HH:MM` for labels.
fn time_range(start: UtcMs, end: UtcMs, offset_min: i32) -> String {
    let clock = |t: UtcMs| {
        let m = (t + i64::from(offset_min) * MINUTE_MS).rem_euclid(24 * 60 * MINUTE_MS) / MINUTE_MS;
        format!("{:02}:{:02}", m / 60, m % 60)
    };
    format!("{}-{}", clock(start), clock(end))
}

/// Recomputes the `airing` flags for a new clock value (the 60 s tick); no other cell field moves.
pub fn update_airing(cells: &mut [GuideCell], now: UtcMs) {
    for c in cells {
        c.airing = c.start <= now && now < c.end;
    }
}

/// Index of the cell that contains `t` (the last cell also owns the window end).
pub fn cell_at(cells: &[GuideCell], t: UtcMs) -> Option<usize> {
    let i = cells.partition_point(|c| c.end <= t);
    match cells.get(i) {
        Some(c) if c.start <= t => Some(i),
        _ if i > 0 && cells.last().is_some_and(|c| c.end == t) => Some(cells.len() - 1),
        _ => None,
    }
}

/// Horizontal direction in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Earlier,
    Later,
}

/// The cell next to `index` in the given direction; `None` at the row's ends.
pub fn neighbour(cells: &[GuideCell], index: usize, step: Step) -> Option<usize> {
    match step {
        Step::Earlier => index.checked_sub(1),
        Step::Later => (index + 1 < cells.len()).then_some(index + 1),
    }
}
