//! One program at a time on a channel. Servers send programs that overlap (a match that starts ten minutes before the last one
//! ends); the grid, the channel list and "now / next" all ask here, so they never speak about two different programs.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::model::{Program, UtcMs};
use crate::time::MINUTE_MS;

/// A stretch of time that belongs to one program: its own times, or less where another one takes over.
#[derive(Debug, Clone, Copy)]
pub struct Slot<'a> {
    pub program: &'a Program,
    pub start: UtcMs,
    pub end: UtcMs,
}

impl Slot<'_> {
    fn cut(&self) -> bool {
        self.start != self.program.start || self.end != self.program.end
    }

    /// The program with the times of this slot.
    pub fn to_program(&self) -> Program {
        let mut p = self.program.clone();
        p.start = self.start;
        p.end = self.end;
        p
    }
}

/// The slots of one channel's programs in order, never overlapping. Invalid programs are ignored.
///
/// A program ends where the next one starts. One that lies inside a longer one interrupts it, and the longer one goes on
/// afterwards. Of programs with the same start the shorter one comes first; the same time twice shows one of them, the same
/// one whatever order they arrive in. What an overlap leaves of a program for under a minute goes to its neighbour.
pub fn slots<'a>(programs: impl IntoIterator<Item = &'a Program>) -> Vec<Slot<'a>> {
    let mut valid: Vec<&Program> = programs.into_iter().filter(|p| p.is_valid()).collect();
    // The later in this order, the stronger where two overlap.
    valid.sort_by(|a, b| {
        (a.start, Reverse(a.end), Reverse(&a.id)).cmp(&(b.start, Reverse(b.end), Reverse(&b.id)))
    });
    let whole = |&program: &&'a Program| Slot {
        program,
        start: program.start,
        end: program.end,
    };
    if valid.windows(2).all(|w| w[0].end <= w[1].start) {
        return valid.iter().map(whole).collect();
    }

    let mut bounds: Vec<UtcMs> = valid.iter().flat_map(|p| [p.start, p.end]).collect();
    bounds.sort_unstable();
    bounds.dedup();
    let mut running: BinaryHeap<usize> = BinaryHeap::new();
    let mut coming = 0;
    let mut shares: Vec<(usize, Slot<'a>)> = Vec::new();
    for w in bounds.windows(2) {
        let (start, end) = (w[0], w[1]);
        while valid.get(coming).is_some_and(|p| p.start <= start) {
            running.push(coming);
            coming += 1;
        }
        while running.peek().is_some_and(|i| valid[*i].end <= start) {
            running.pop();
        }
        let Some(&i) = running.peek() else { continue };
        match shares.last_mut() {
            Some((last, slot)) if *last == i && slot.end == start => slot.end = end,
            _ => shares.push((
                i,
                Slot {
                    program: valid[i],
                    start,
                    end,
                },
            )),
        }
    }

    let mut out: Vec<(usize, Slot<'a>)> = Vec::with_capacity(shares.len());
    // A sliver with nothing before it: the next slot takes it.
    let mut lead: Option<(usize, Slot<'a>)> = None;
    for (i, mut slot) in shares {
        let cut = slot.cut();
        if let Some((_, l)) = lead.take() {
            slot.start = l.start;
        }
        match out.last_mut().filter(|(_, last)| last.end == slot.start) {
            Some((last_i, last)) if *last_i == i || (cut && slot.end - slot.start < MINUTE_MS) => {
                last.end = slot.end;
            }
            None if cut && slot.end - slot.start < MINUTE_MS => lead = Some((i, slot)),
            _ => out.push((i, slot)),
        }
    }
    out.extend(lead);
    out.into_iter().map(|(_, slot)| slot).collect()
}
