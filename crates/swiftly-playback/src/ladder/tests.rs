use super::*;
use proptest::prelude::*;

fn v(id: &str, original: bool, h: u32, kbps: u32) -> LadderVersion {
    LadderVersion {
        id: id.into(),
        original,
        height: Some(h),
        bitrate_kbps: Some(kbps),
    }
}

fn ladder() -> Vec<LadderVersion> {
    vec![
        v("original", true, 2160, 18_000),
        v("1080p", false, 1080, 8_000),
        v("720p", false, 720, 2_000),
        v("480p", false, 480, 1_000),
    ]
}

/// A line whose speed is a function of time, a player that drains one second of video per second
/// and fills with line/rate, and a host that finishes a switch after `switch_ms`.
struct Sim {
    cfg: LadderConfig,
    vs: Vec<LadderVersion>,
    state: LadderState,
    now: u64,
    buffer_ms: f64,
    playing: Option<String>,
    pending: Option<(u64, String)>,
    stalls: u32,
    switches: Vec<(u64, SwitchDirection, String)>,
    switch_ms: u64,
}

impl Sim {
    fn new(vs: Vec<LadderVersion>, seed: Option<u32>) -> Sim {
        let cfg = LadderConfig::default();
        let s = start(&vs, &cfg, 0, seed);
        let mut sim = Sim {
            cfg,
            vs,
            state: s.state,
            now: 0,
            buffer_ms: 30_000.0,
            playing: None,
            pending: None,
            stalls: 0,
            switches: vec![],
            switch_ms: 1_500,
        };
        sim.act(s.action);
        sim
    }

    fn act(&mut self, a: LadderAction) {
        match a {
            LadderAction::Play { version_id } => self.playing = version_id,
            LadderAction::SwitchTo {
                version_id,
                direction,
                ..
            } => {
                self.switches
                    .push((self.now, direction, version_id.clone()));
                self.pending = Some((self.now + self.switch_ms, version_id));
            }
            LadderAction::None | LadderAction::MeasureBandwidth => {}
        }
    }

    fn feed(&mut self, input: LadderInput) {
        let s = step(&self.vs, &self.cfg, self.state.clone(), input);
        self.state = s.state;
        self.act(s.action);
    }

    fn rate(&self) -> f64 {
        let id = self.playing.as_deref().unwrap_or("original");
        self.vs
            .iter()
            .find(|x| x.id == id)
            .and_then(|x| x.bitrate_kbps)
            .unwrap_or(1) as f64
    }

    /// One second of the shaped line: `line` kbit/s.
    fn second(&mut self, line: u32) {
        self.now += 1_000;
        let now = self.now;
        if matches!(self.state, LadderState::Measuring { .. }) {
            self.feed(LadderInput::Bandwidth {
                now_ms: now,
                kbps: line,
            });
        }
        self.buffer_ms += 1_000.0 * (f64::from(line) / self.rate()) - 1_000.0;
        self.buffer_ms = self.buffer_ms.min(30_000.0);
        let mut stalled = false;
        if self.buffer_ms <= 0.0 {
            self.buffer_ms = 0.0;
            self.stalls += 1;
            stalled = true;
        }
        if let Some((due, id)) = self.pending.clone()
            && now >= due
        {
            self.pending = None;
            self.playing = Some(id);
            self.feed(LadderInput::SwitchCompleted { now_ms: now });
        }
        self.feed(LadderInput::Bandwidth {
            now_ms: now,
            kbps: line,
        });
        self.feed(LadderInput::Buffer {
            now_ms: now,
            buffer_ms: self.buffer_ms as u32,
        });
        if stalled {
            self.feed(LadderInput::Stall { now_ms: now });
        }
        self.feed(LadderInput::Tick { now_ms: now });
    }

    fn run(&mut self, secs: u32, line: impl Fn(u64) -> u32) {
        for _ in 0..secs {
            let l = line(self.now / 1_000);
            self.second(l);
        }
    }

    fn playing_id(&self) -> &str {
        match &self.state {
            LadderState::Playing { version_id, .. } => version_id,
            LadderState::Switching { from_id, .. } => from_id,
            LadderState::Fixed { version_id } => version_id.as_deref().unwrap_or(""),
            LadderState::Measuring { .. } => "",
        }
    }
}

#[test]
fn empty_versions_play_plain() {
    let s = start(&[], &LadderConfig::default(), 0, Some(5_000));
    assert_eq!(s.action, LadderAction::Play { version_id: None });
    let mut st = s.state;
    for t in 1..100 {
        let n = step(
            &[],
            &LadderConfig::default(),
            st,
            LadderInput::Bandwidth {
                now_ms: t * 1000,
                kbps: 100,
            },
        );
        assert_eq!(n.action, LadderAction::None);
        st = n.state;
    }
    assert_eq!(st, LadderState::Fixed { version_id: None });
}

#[test]
fn single_version_never_switches() {
    let vs = vec![v("original", true, 1080, 8_000)];
    let mut sim = Sim::new(vs, None);
    assert_eq!(sim.playing.as_deref(), Some("original"));
    sim.run(300, |t| if t < 100 { 20_000 } else { 500 });
    assert!(sim.switches.is_empty());
    assert!(matches!(sim.state, LadderState::Fixed { .. }));
}

#[test]
fn duplicate_ids_collapse_to_a_single_version() {
    let vs = vec![
        v("original", true, 1080, 8_000),
        v("original", true, 1080, 8_000),
    ];
    let s = start(&vs, &LadderConfig::default(), 0, None);
    assert!(matches!(s.state, LadderState::Fixed { .. }));
}

#[test]
fn measures_first_then_picks_highest_fitting() {
    let mut sim = Sim::new(ladder(), None);
    assert_eq!(sim.state, LadderState::Measuring { started_ms: 0 });
    sim.second(20_000);
    // 80 % of 20 Mbit = 16 Mbit: the 18 Mbit original does not fit, 1080p does.
    assert_eq!(sim.playing.as_deref(), Some("1080p"));
}

#[test]
fn seed_from_last_test_skips_measuring() {
    let s = start(&ladder(), &LadderConfig::default(), 0, Some(1_500));
    assert_eq!(
        s.action,
        LadderAction::Play {
            version_id: Some("480p".into())
        }
    );
    let s = start(&ladder(), &LadderConfig::default(), 0, Some(100));
    assert_eq!(
        s.action,
        LadderAction::Play {
            version_id: Some("480p".into())
        },
        "lowest when none fits"
    );
}

#[test]
fn no_sample_in_time_plays_the_original() {
    let cfg = LadderConfig::default();
    let s = start(&ladder(), &cfg, 0, None);
    assert_eq!(s.action, LadderAction::MeasureBandwidth);
    let s = step(
        &ladder(),
        &cfg,
        s.state,
        LadderInput::Tick { now_ms: 3_000 },
    );
    assert_eq!(s.action, LadderAction::None);
    let s = step(
        &ladder(),
        &cfg,
        s.state,
        LadderInput::Tick { now_ms: 4_000 },
    );
    assert_eq!(
        s.action,
        LadderAction::Play {
            version_id: Some("original".into())
        }
    );
}

#[test]
fn step_drop_20_to_3_switches_down_within_10s_without_stalling_then_back_up() {
    let mut sim = Sim::new(ladder(), None);
    sim.run(60, |_| 20_000);
    assert_eq!(sim.playing_id(), "1080p");
    let drop_at = sim.now;
    sim.run(60, |_| 3_000);
    let first = sim
        .switches
        .iter()
        .find(|s| s.0 > drop_at)
        .expect("switched down");
    assert_eq!(first.1, SwitchDirection::Down);
    assert_eq!(first.2, "720p");
    assert!(
        first.0 - drop_at <= 10_000,
        "ordered {} ms after the drop",
        first.0 - drop_at
    );
    assert!(sim.pending.is_none(), "switch finished");
    assert_eq!(sim.stalls, 0);
    assert_eq!(sim.playing.as_deref(), Some("720p"));

    // Line comes back: up only after the hold time, then to the best version within 60 %.
    let back_at = sim.now;
    sim.run(120, |_| 20_000);
    let up: Vec<_> = sim
        .switches
        .iter()
        .filter(|s| s.0 > back_at && s.1 == SwitchDirection::Up)
        .collect();
    assert!(!up.is_empty(), "went back up: {:?}", sim.switches);
    assert!(
        up[0].0 - back_at >= sim.cfg.up_hold_ms,
        "not before the hold time"
    );
    assert_eq!(sim.stalls, 0);
    assert_eq!(sim.playing.as_deref(), Some("1080p"));
}

#[test]
fn slow_ramp_only_goes_up_one_way() {
    let mut sim = Sim::new(ladder(), None);
    sim.run(900, |t| 1_000 + (t as u32) * 20); // 1 -> 19 Mbit over 15 min
    assert!(
        sim.switches.iter().all(|s| s.1 == SwitchDirection::Up),
        "{:?}",
        sim.switches
    );
    assert!(!sim.switches.is_empty());
    assert_eq!(sim.stalls, 0);
    assert!(
        matches!(sim.playing.as_deref(), Some("1080p")),
        "{:?}",
        sim.playing
    );
}

#[test]
fn flapping_line_does_not_flap_the_version() {
    let mut sim = Sim::new(ladder(), None);
    sim.run(600, |t| if (t / 5) % 2 == 0 { 20_000 } else { 3_000 });
    assert!(
        sim.switches.len() <= 3,
        "{} switches: {:?}",
        sim.switches.len(),
        sim.switches
    );
    assert_no_fast_reversal(&sim.switches, &sim.cfg);
}

#[test]
fn flapping_line_around_the_edge_keeps_one_version() {
    // Alternates just above/below what 1080p needs: hysteresis keeps the player on one version.
    let mut sim = Sim::new(ladder(), None);
    sim.run(900, |t| if t % 2 == 0 { 11_000 } else { 9_000 });
    assert!(sim.switches.len() <= 1, "{:?}", sim.switches);
    assert_eq!(sim.stalls, 0);
}

#[test]
fn stall_switches_down_at_once_even_without_estimate() {
    let cfg = LadderConfig::default();
    let st = LadderState::Playing {
        version_id: "1080p".into(),
        estimate_kbps: None,
        buffer_ms: None,
        slow_since_ms: None,
        headroom_since_ms: None,
        last_switch_ms: Some(1_000),
        block_up_until_ms: 0,
    };
    let s = step(&ladder(), &cfg, st, LadderInput::Stall { now_ms: 4_000 });
    assert_eq!(
        s.action,
        LadderAction::SwitchTo {
            version_id: "720p".into(),
            direction: SwitchDirection::Down,
            reason: SwitchReason::Stalled
        }
    );
}

#[test]
fn lowest_version_stays_put_when_the_line_is_worse() {
    let mut sim = Sim::new(ladder(), None);
    sim.run(30, |_| 20_000);
    sim.run(200, |_| 300);
    assert_eq!(sim.playing.as_deref(), Some("480p"));
    let n = sim.switches.len();
    sim.run(100, |_| 300);
    assert_eq!(sim.switches.len(), n);
}

#[test]
fn failed_switch_returns_and_blocks_going_up() {
    let cfg = LadderConfig::default();
    let vs = ladder();
    let st = LadderState::Switching {
        from_id: "720p".into(),
        to_id: "1080p".into(),
        direction: SwitchDirection::Up,
        started_ms: 100_000,
        estimate_kbps: Some(20_000),
        buffer_ms: Some(30_000),
        block_up_until_ms: 0,
    };
    let s = step(
        &vs,
        &cfg,
        st.clone(),
        LadderInput::SwitchFailed { now_ms: 101_000 },
    );
    let LadderState::Playing {
        version_id,
        block_up_until_ms,
        ..
    } = &s.state
    else {
        panic!()
    };
    assert_eq!(version_id, "720p");
    assert_eq!(*block_up_until_ms, 101_000 + cfg.fail_cooldown_ms);
    // A switch that never reports back times out the same way.
    let s = step(
        &vs,
        &cfg,
        st,
        LadderInput::Tick {
            now_ms: 100_000 + cfg.switch_timeout_ms,
        },
    );
    assert!(matches!(s.state, LadderState::Playing { .. }));
}

#[test]
fn versions_without_rate_or_height_rank_on_top() {
    let vs = vec![
        LadderVersion {
            id: "original".into(),
            original: true,
            height: None,
            bitrate_kbps: None,
        },
        v("720p", false, 720, 2_000),
    ];
    let s = start(&vs, &LadderConfig::default(), 0, Some(3_500));
    assert_eq!(
        s.action,
        LadderAction::Play {
            version_id: Some("720p".into())
        }
    );
}

fn assert_no_fast_reversal(sw: &[(u64, SwitchDirection, String)], cfg: &LadderConfig) {
    for w in sw.windows(2) {
        assert!(w[1].0 - w[0].0 >= cfg.min_gap_ms, "two switches {:?}", w);
        if w[1].1 == SwitchDirection::Up {
            assert!(
                w[1].0 - w[0].0 >= cfg.up_hold_ms,
                "up after a switch too early: {:?}",
                w
            );
        }
    }
}

proptest! {
    /// Whatever the inputs, a switch up comes at least `up_hold_ms` after the previous switch and no
    /// two switches come closer than `min_gap_ms`: the player cannot flap faster than the hold time.
    #[test]
    fn never_flaps_faster_than_the_hold_time(
        ops in proptest::collection::vec((0u8..5, 0u32..40_000, 1u64..4_000), 1..400),
        seed in proptest::option::of(0u32..40_000),
    ) {
        let cfg = LadderConfig::default();
        let vs = ladder();
        let mut st = start(&vs, &cfg, 0, seed);
        let mut state = st.state.clone();
        let mut now = 0u64;
        let mut switches: Vec<(u64, SwitchDirection, String)> = vec![];
        let mut pending: Option<String> = None;
        for (kind, val, dt) in ops {
            now += dt;
            let input = match kind {
                0 => LadderInput::Bandwidth { now_ms: now, kbps: val },
                1 => LadderInput::Buffer { now_ms: now, buffer_ms: val },
                2 => LadderInput::Stall { now_ms: now },
                3 => LadderInput::Tick { now_ms: now },
                _ => {
                    if pending.take().is_some() {
                        LadderInput::SwitchCompleted { now_ms: now }
                    } else {
                        LadderInput::Tick { now_ms: now }
                    }
                }
            };
            st = step(&vs, &cfg, state, input);
            state = st.state.clone();
            if let LadderAction::SwitchTo { direction, version_id, .. } = &st.action {
                if let LadderState::Switching { from_id, to_id, .. } = &st.state {
                    prop_assert!(from_id != to_id);
                }
                switches.push((now, *direction, version_id.clone()));
                pending = Some(version_id.clone());
            }
        }
        for w in switches.windows(2) {
            prop_assert!(w[1].0 - w[0].0 >= cfg.min_gap_ms);
            if w[1].1 == SwitchDirection::Up {
                prop_assert!(w[1].0 - w[0].0 >= cfg.up_hold_ms);
            }
        }
    }
}
