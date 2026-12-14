//! Property test of the live session machine: over random event sequences (user input, late and
//! failing opens, closes arriving in any order) a handle is never closed twice, an `Open` is never
//! sent while a known older stream is not `Closed`, and after `Stop` and a drain every handle that
//! was opened got exactly one close. Opens that timed out or failed can still land late, and an
//! already delivered or settled `Opened` can arrive again: neither may ever cause a second close.
use proptest::prelude::*;
use std::collections::{HashMap, HashSet};
use swiftly_livetv::live_session::{Ctx, LiveSession, Phase, SessionEffect, SessionEvent};
use swiftly_livetv::{
    ChannelId, CloseRef, LiveLostCause, LiveStreamHandle, SecretUrl, SeekInfo, TuneFailure,
};

#[derive(Debug, Clone)]
enum Op {
    Select(u8),
    Debounce(usize),
    Opened(usize),
    /// A late answer of an open that already failed or timed out.
    Late(usize),
    /// An `Opened` that was already delivered (and maybe closed) arrives again.
    Dup(usize),
    /// The second field picks the failure: `TunerBusy` or a server 500.
    Failed(usize, bool),
    Timeout(usize),
    Closed(usize),
    StartAcked(usize),
    Lost,
    Stop,
    Previous,
    Retry,
    Visible,
    Dt(u16),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0u8..4).prop_map(Op::Select),
        4 => any::<usize>().prop_map(Op::Debounce),
        4 => any::<usize>().prop_map(Op::Opened),
        2 => (any::<usize>(), any::<bool>()).prop_map(|(i, b)| Op::Failed(i, b)),
        2 => any::<usize>().prop_map(Op::Late),
        3 => any::<usize>().prop_map(Op::Dup),
        1 => any::<usize>().prop_map(Op::Timeout),
        5 => any::<usize>().prop_map(Op::Closed),
        2 => any::<usize>().prop_map(Op::StartAcked),
        2 => Just(Op::Lost),
        1 => Just(Op::Stop),
        1 => Just(Op::Previous),
        1 => Just(Op::Retry),
        1 => Just(Op::Visible),
        3 => (0u16..4_000).prop_map(Op::Dt),
    ]
}

/// Duplicates of a settled generation are only generated for the most recent ones: the machine
/// keeps a bounded record (32), so this stays well inside it.
/// Upper bound of the drain loop; hitting it is a bug, not a pass.
const DRAIN_LIMIT: usize = 500;

const DUP_WINDOW: usize = 16;

struct Sim {
    state: LiveSession,
    now: i64,
    next_gen: u64,
    pending_opens: Vec<(u64, ChannelId)>,
    /// Opens that failed or timed out; the server may still answer them later.
    late: Vec<(u64, ChannelId)>,
    handles: HashMap<u64, LiveStreamHandle>,
    closed_order: Vec<u64>,
    pending_closes: Vec<u64>,
    debounces: Vec<ChannelId>,
    delivered: HashSet<u64>,
    closed: HashSet<u64>,
    close_count: HashMap<u64, u32>,
}

fn pick<T: Clone>(v: &[T], i: usize) -> Option<usize> {
    if v.is_empty() {
        None
    } else {
        Some(i % v.len())
    }
}

impl Sim {
    fn new() -> Self {
        Self {
            state: LiveSession::idle(),
            now: 1_000,
            next_gen: 1,
            pending_opens: vec![],
            late: vec![],
            handles: HashMap::new(),
            closed_order: vec![],
            pending_closes: vec![],
            debounces: vec![],
            delivered: HashSet::new(),
            closed: HashSet::new(),
            close_count: HashMap::new(),
        }
    }

    fn feed(&mut self, event: SessionEvent) {
        let fresh = self.next_gen;
        self.next_gen += 1;
        let (to, fx) = self.state.reduce(
            event.clone(),
            Ctx {
                now: self.now,
                fresh,
            },
        );
        for e in fx {
            match e {
                SessionEffect::Open {
                    channel,
                    generation,
                    ..
                } => {
                    let open: Vec<_> = self.delivered.difference(&self.closed).collect();
                    assert!(
                        open.is_empty(),
                        "Open while {open:?} not closed ({event:?}, {:?})",
                        self.state
                    );
                    self.pending_opens.push((generation, channel));
                }
                SessionEffect::Close { generation, .. } => {
                    let n = self.close_count.entry(generation).or_insert(0);
                    *n += 1;
                    assert!(*n <= 1, "two closes for {generation} ({event:?})");
                    self.pending_closes.push(generation);
                }
                SessionEffect::StartDebounce { channel, .. } => self.debounces.push(channel),
                _ => {}
            }
        }
        self.state = to;
    }

    /// The adapter's answer for open `g`: Jellyfin and Plex handles alternate.
    fn deliver(&mut self, g: u64, channel: ChannelId) {
        self.delivered.insert(g);
        let close = if g.is_multiple_of(2) {
            CloseRef::Jellyfin {
                item_id: "i".into(),
                live_stream_id: format!("ls{g}"),
                play_session_id: "p".into(),
                media_source_id: "m".into(),
            }
        } else {
            CloseRef::Plex {
                transcode_uuid: format!("u{g}"),
                session_id: "s".into(),
            }
        };
        let h = LiveStreamHandle {
            channel,
            generation: g,
            close,
            url: SecretUrl::new("http://x"),
            container: None,
            seekable: SeekInfo::None,
            tracks: vec![],
            method: swiftly_livetv::PlayMethod::DirectPlay,
        };
        self.handles.insert(g, h.clone());
        self.feed(SessionEvent::Opened(h));
    }

    fn apply(&mut self, op: Op) {
        match op {
            Op::Select(n) => self.feed(SessionEvent::Select(ChannelId(format!("c{n}")))),
            Op::Debounce(i) => {
                if let Some(i) = pick(&self.debounces, i) {
                    let c = self.debounces.remove(i);
                    self.feed(SessionEvent::DebounceElapsed(c));
                }
            }
            Op::Opened(i) => {
                if let Some(i) = pick(&self.pending_opens, i) {
                    let (g, ch) = self.pending_opens.remove(i);
                    self.deliver(g, ch);
                }
            }
            Op::Late(i) => {
                if let Some(i) = pick(&self.late, i) {
                    let (g, ch) = self.late.remove(i);
                    self.deliver(g, ch);
                }
            }
            Op::Dup(i) => {
                let mut c: Vec<u64> = self.delivered.difference(&self.closed).copied().collect();
                c.sort_unstable();
                let from = self.closed_order.len().saturating_sub(DUP_WINDOW);
                c.extend_from_slice(&self.closed_order[from..]);
                if let Some(i) = pick(&c, i) {
                    let h = self.handles[&c[i]].clone();
                    self.feed(SessionEvent::Opened(h));
                }
            }
            Op::Failed(i, server) => {
                if let Some(i) = pick(&self.pending_opens, i) {
                    let (g, ch) = self.pending_opens.remove(i);
                    self.late.push((g, ch));
                    let cause = if server {
                        TuneFailure::Server(500)
                    } else {
                        TuneFailure::TunerBusy {
                            holder: None,
                            can_end: false,
                        }
                    };
                    self.feed(SessionEvent::OpenFailed {
                        generation: g,
                        cause,
                    });
                }
            }
            Op::Timeout(i) => {
                if let Some(i) = pick(&self.pending_opens, i) {
                    let (g, ch) = self.pending_opens.remove(i);
                    self.late.push((g, ch));
                    self.feed(SessionEvent::Timeout { generation: g });
                }
            }
            Op::Closed(i) => {
                if let Some(i) = pick(&self.pending_closes, i) {
                    let g = self.pending_closes.remove(i);
                    if self.closed.insert(g) {
                        self.closed_order.push(g);
                    }
                    self.feed(SessionEvent::Closed { generation: g });
                }
            }
            Op::StartAcked(i) => {
                let mut d: Vec<u64> = self.delivered.iter().copied().collect();
                d.sort_unstable();
                if let Some(i) = pick(&d, i) {
                    self.feed(SessionEvent::StartAcked { generation: d[i] });
                }
            }
            Op::Lost => self.feed(SessionEvent::EngineLost(LiveLostCause::Network)),
            Op::Stop => self.feed(SessionEvent::Stop),
            Op::Previous => self.feed(SessionEvent::Previous),
            Op::Retry => self.feed(SessionEvent::Retry),
            Op::Visible => {
                let before = self.close_count.values().sum::<u32>();
                self.feed(SessionEvent::Visible(false));
                self.feed(SessionEvent::Background(true));
                assert_eq!(before, self.close_count.values().sum::<u32>());
            }
            Op::Dt(ms) => self.now += i64::from(ms),
        }
    }

    fn drain(&mut self) {
        self.apply(Op::Stop);
        for _ in 0..DRAIN_LIMIT {
            if !self.pending_opens.is_empty() {
                self.apply(Op::Opened(0));
            } else if !self.pending_closes.is_empty() {
                self.apply(Op::Closed(0));
            } else {
                return;
            }
        }
        panic!(
            "drain did not settle after {DRAIN_LIMIT} steps: opens {:?}, closes {:?}, state {:?}",
            self.pending_opens, self.pending_closes, self.state
        );
    }
}

proptest! {
    #[test]
    fn no_double_close_and_no_open_before_closed(ops in proptest::collection::vec(op(), 0..160)) {
        let mut sim = Sim::new();
        for o in ops {
            sim.apply(o);
        }
        sim.drain();
        prop_assert_eq!(sim.state.phase(), &Phase::Idle);
        for g in &sim.delivered {
            prop_assert_eq!(sim.close_count.get(g).copied(), Some(1), "handle {}", g);
        }
        prop_assert!(sim.delivered.is_subset(&sim.closed));
    }
}
