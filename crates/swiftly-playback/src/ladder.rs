//! The version ladder of Engine phase C: which version of a file to play (`versions[]` of the play
//! plan) from the measured line speed, and when to switch down or back up while it plays.
//!
//! One state machine, one transition function ([`step`]). Pure: no clock, no I/O; the host feeds
//! [`LadderInput`]s (bandwidth samples, buffer level, stalls, time) and carries out the
//! [`LadderAction`] that comes back. All times are milliseconds on the host's own monotonic clock.
//!
//! ```text
//! Fixed                      (zero or one version: nothing to choose, never switches)
//! Measuring -> Playing <-> Switching(down|up)
//! ```
//!
//! Rules (see [`LadderConfig`] for the numbers):
//! - A version is *sustainable* when its declared rate is at most `fit_pct` of the estimate.
//! - The estimate falls fast and rises slowly (a drop is believed at once, a recovery is not).
//! - Down: the playing version is not sustainable for `down_confirm_ms`, or not sustainable with a
//!   low buffer (at once), or the buffer is critical / the player stalled (emergency, at once).
//! - Up: a higher version fits within the stricter `up_pct` (hysteresis) for `up_hold_ms` without
//!   a break, the buffer is comfortable, and the last switch is at least `up_hold_ms` ago.
//! - No two switches closer than `min_gap_ms`; a failed switch blocks going up for `fail_cooldown_ms`.

/// A version of the file as the play plan lists it (`PlanVersion`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderVersion {
    /// `original` or the level folder (`720p`).
    pub id: String,
    /// The untouched file (`kind == "original"`).
    pub original: bool,
    pub height: Option<u32>,
    /// Declared rate in kbit/s.
    pub bitrate_kbps: Option<u32>,
}

/// The tunable numbers; [`Default`] is the shipped rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderConfig {
    /// A version fits when its rate is at most this share of the estimate (down side).
    pub fit_pct: u32,
    /// A higher version may be tried only when its rate is at most this share (up side, `< fit_pct`).
    pub up_pct: u32,
    /// Without a first sample after this long the original (or the top version) plays.
    pub measure_timeout_ms: u64,
    /// The playing version must stay unsustainable this long before a normal switch down.
    pub down_confirm_ms: u64,
    /// After a switch no normal (non-emergency) switch down for this long.
    pub settle_ms: u64,
    /// Headroom must last this long, and the last switch must be this old, before going up.
    pub up_hold_ms: u64,
    /// Hard floor between any two switches.
    pub min_gap_ms: u64,
    /// Below this buffer an unsustainable version is left at once.
    pub low_buffer_ms: u64,
    /// Below this buffer the version is left at once whatever the estimate says.
    pub critical_buffer_ms: u64,
    /// Going up needs at least this much buffer (when the buffer is known).
    pub up_min_buffer_ms: u64,
    /// The host has this long to finish a switch before it counts as failed.
    pub switch_timeout_ms: u64,
    /// After a failed switch no going up for this long.
    pub fail_cooldown_ms: u64,
}

impl Default for LadderConfig {
    fn default() -> Self {
        Self {
            fit_pct: 80,
            up_pct: 60,
            measure_timeout_ms: 4_000,
            down_confirm_ms: 3_000,
            settle_ms: 6_000,
            up_hold_ms: 30_000,
            min_gap_ms: 2_000,
            low_buffer_ms: 8_000,
            critical_buffer_ms: 2_000,
            up_min_buffer_ms: 20_000,
            switch_timeout_ms: 10_000,
            fail_cooldown_ms: 60_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchDirection {
    Down,
    Up,
}

/// Why a switch was ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchReason {
    /// The line cannot carry the playing version.
    Slow,
    /// The line cannot carry it and the buffer is running low.
    BufferLow,
    /// The player stalled or the buffer is critical.
    Stalled,
    /// Stable headroom for a better version.
    Headroom,
}

/// The one state. A state is a plain value: keep it, hand it back with the next input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LadderState {
    /// Zero versions (`version_id: None`, plain play) or one: nothing to choose.
    Fixed { version_id: Option<String> },
    /// Waiting for the first bandwidth sample.
    Measuring { started_ms: u64 },
    Playing {
        version_id: String,
        estimate_kbps: Option<u32>,
        buffer_ms: Option<u32>,
        /// Since when the version is continuously not sustainable.
        slow_since_ms: Option<u64>,
        /// Since when a higher version continuously fits within `up_pct`.
        headroom_since_ms: Option<u64>,
        last_switch_ms: Option<u64>,
        block_up_until_ms: u64,
    },
    /// The host is moving the player from one version to another.
    Switching {
        from_id: String,
        to_id: String,
        direction: SwitchDirection,
        started_ms: u64,
        estimate_kbps: Option<u32>,
        buffer_ms: Option<u32>,
        block_up_until_ms: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderInput {
    /// A measured line speed (test download or the speed of the segments that came in).
    Bandwidth { now_ms: u64, kbps: u32 },
    /// Seconds of video buffered ahead.
    Buffer { now_ms: u64, buffer_ms: u32 },
    /// The player ran dry.
    Stall { now_ms: u64 },
    /// Time passes; send at least once per second.
    Tick { now_ms: u64 },
    /// The host finished the switch it was told to make.
    SwitchCompleted { now_ms: u64 },
    /// The host could not make the switch; the old version still plays.
    SwitchFailed { now_ms: u64 },
}

impl LadderInput {
    pub fn now_ms(&self) -> u64 {
        match *self {
            Self::Bandwidth { now_ms, .. }
            | Self::Buffer { now_ms, .. }
            | Self::Stall { now_ms }
            | Self::Tick { now_ms }
            | Self::SwitchCompleted { now_ms }
            | Self::SwitchFailed { now_ms } => now_ms,
        }
    }
}

/// What the host does now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LadderAction {
    None,
    /// Run the bandwidth test and send the result as `Bandwidth`.
    MeasureBandwidth,
    /// Start playing this version (`None`: plain play, the plan decides).
    Play {
        version_id: Option<String>,
    },
    /// Switch the running player to this version, then send `SwitchCompleted` or `SwitchFailed`.
    SwitchTo {
        version_id: String,
        direction: SwitchDirection,
        reason: SwitchReason,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderStep {
    pub state: LadderState,
    pub action: LadderAction,
}

/// One rung of the sorted ladder.
struct Rung<'a> {
    id: &'a str,
    original: bool,
    rate: u64,
}

/// Rate guess for a version that declares none, from its height.
fn rate_from_height(h: u32) -> u64 {
    match h {
        0..=480 => 1_500,
        481..=720 => 3_000,
        721..=1080 => 8_000,
        _ => 20_000,
    }
}

/// The ladder by rate, lowest first, without duplicate ids. A version with neither rate nor height
/// counts as the top (1.5 x the highest known rate), so it is not chosen on a thin line.
fn rungs(versions: &[LadderVersion]) -> Vec<Rung<'_>> {
    let mut seen: Vec<&str> = Vec::new();
    let mut known: Vec<(&LadderVersion, Option<u64>)> = Vec::new();
    for v in versions {
        if seen.contains(&v.id.as_str()) {
            continue;
        }
        seen.push(&v.id);
        let r = v
            .bitrate_kbps
            .filter(|b| *b > 0)
            .map(u64::from)
            .or(v.height.map(rate_from_height));
        known.push((v, r));
    }
    let top = known.iter().filter_map(|(_, r)| *r).max().unwrap_or(10_000);
    let mut out: Vec<Rung<'_>> = known
        .into_iter()
        .map(|(v, r)| Rung {
            id: &v.id,
            original: v.original,
            rate: r.unwrap_or(top * 3 / 2),
        })
        .collect();
    // Stable: equal rates keep plan order, the original last (it is the better picture).
    out.sort_by_key(|r| (r.rate, r.original));
    out
}

fn fits(rate: u64, est: u32, pct: u32) -> bool {
    rate * 100 <= u64::from(est) * u64::from(pct)
}

/// Highest rung that fits `est`; the lowest rung when none does.
fn pick_fit<'a>(r: &'a [Rung<'a>], est: u32, cfg: &LadderConfig) -> &'a Rung<'a> {
    r.iter()
        .rev()
        .find(|x| fits(x.rate, est, cfg.fit_pct))
        .unwrap_or(&r[0])
}

/// The version that plays when nothing is known: the original, else the top.
fn pick_unknown<'a>(r: &'a [Rung<'a>]) -> &'a Rung<'a> {
    r.iter()
        .rev()
        .find(|x| x.original)
        .unwrap_or_else(|| &r[r.len() - 1])
}

fn playing(id: &str, est: Option<u32>, buf: Option<u32>, last: Option<u64>) -> LadderState {
    LadderState::Playing {
        version_id: id.to_owned(),
        estimate_kbps: est,
        buffer_ms: buf,
        slow_since_ms: None,
        headroom_since_ms: None,
        last_switch_ms: last,
        block_up_until_ms: 0,
    }
}

fn idle(state: LadderState) -> LadderStep {
    LadderStep {
        state,
        action: LadderAction::None,
    }
}

/// Starts a play. `seed_kbps` is a known speed (`bandwidth_last`): with it the version is chosen at
/// once, without it the host measures first.
pub fn start(
    versions: &[LadderVersion],
    cfg: &LadderConfig,
    now_ms: u64,
    seed_kbps: Option<u32>,
) -> LadderStep {
    let r = rungs(versions);
    match r.len() {
        0 => {
            return LadderStep {
                state: LadderState::Fixed { version_id: None },
                action: LadderAction::Play { version_id: None },
            };
        }
        1 => {
            let id = r[0].id.to_owned();
            return LadderStep {
                state: LadderState::Fixed {
                    version_id: Some(id.clone()),
                },
                action: LadderAction::Play {
                    version_id: Some(id),
                },
            };
        }
        _ => {}
    }
    match seed_kbps {
        Some(k) => {
            let id = pick_fit(&r, k, cfg).id;
            LadderStep {
                state: playing(id, Some(k), None, None),
                action: LadderAction::Play {
                    version_id: Some(id.to_owned()),
                },
            }
        }
        None => LadderStep {
            state: LadderState::Measuring { started_ms: now_ms },
            action: LadderAction::MeasureBandwidth,
        },
    }
}

/// Fast down, slow up: a drop is believed at once.
fn blend(est: Option<u32>, sample: u32) -> u32 {
    match est {
        None => sample,
        Some(e) if sample < e => ((u64::from(e) * 30 + u64::from(sample) * 70) / 100) as u32,
        Some(e) => ((u64::from(e) * 80 + u64::from(sample) * 20) / 100) as u32,
    }
}

/// The transition function. Time must not run backwards.
pub fn step(
    versions: &[LadderVersion],
    cfg: &LadderConfig,
    state: LadderState,
    input: LadderInput,
) -> LadderStep {
    let r = rungs(versions);
    let now = input.now_ms();
    match state {
        LadderState::Fixed { .. } => idle(state),
        _ if r.len() < 2 => idle(state),
        LadderState::Measuring { started_ms } => match input {
            LadderInput::Bandwidth { kbps, .. } => {
                let id = pick_fit(&r, kbps, cfg).id;
                LadderStep {
                    state: playing(id, Some(kbps), None, None),
                    action: LadderAction::Play {
                        version_id: Some(id.to_owned()),
                    },
                }
            }
            _ if now.saturating_sub(started_ms) >= cfg.measure_timeout_ms => {
                let id = pick_unknown(&r).id;
                LadderStep {
                    state: playing(id, None, None, None),
                    action: LadderAction::Play {
                        version_id: Some(id.to_owned()),
                    },
                }
            }
            _ => idle(state),
        },
        LadderState::Switching {
            from_id,
            to_id,
            direction,
            started_ms,
            mut estimate_kbps,
            mut buffer_ms,
            block_up_until_ms,
        } => {
            let failed = |est, buf| LadderState::Playing {
                version_id: from_id.clone(),
                estimate_kbps: est,
                buffer_ms: buf,
                slow_since_ms: None,
                headroom_since_ms: None,
                last_switch_ms: Some(now),
                block_up_until_ms: block_up_until_ms.max(now + cfg.fail_cooldown_ms),
            };
            match input {
                LadderInput::Bandwidth { kbps, .. } => {
                    estimate_kbps = Some(blend(estimate_kbps, kbps))
                }
                LadderInput::Buffer { buffer_ms: b, .. } => buffer_ms = Some(b),
                LadderInput::SwitchCompleted { .. } => {
                    return idle(LadderState::Playing {
                        version_id: to_id,
                        estimate_kbps,
                        buffer_ms,
                        slow_since_ms: None,
                        headroom_since_ms: None,
                        last_switch_ms: Some(now),
                        block_up_until_ms,
                    });
                }
                LadderInput::SwitchFailed { .. } => return idle(failed(estimate_kbps, buffer_ms)),
                LadderInput::Stall { .. } | LadderInput::Tick { .. } => {}
            }
            if now.saturating_sub(started_ms) >= cfg.switch_timeout_ms {
                return idle(failed(estimate_kbps, buffer_ms));
            }
            idle(LadderState::Switching {
                from_id,
                to_id,
                direction,
                started_ms,
                estimate_kbps,
                buffer_ms,
                block_up_until_ms,
            })
        }
        LadderState::Playing {
            version_id,
            mut estimate_kbps,
            mut buffer_ms,
            mut slow_since_ms,
            mut headroom_since_ms,
            last_switch_ms,
            block_up_until_ms,
        } => {
            let mut stalled = false;
            match input {
                LadderInput::Bandwidth { kbps, .. } => {
                    estimate_kbps = Some(blend(estimate_kbps, kbps))
                }
                LadderInput::Buffer { buffer_ms: b, .. } => buffer_ms = Some(b),
                LadderInput::Stall { .. } => {
                    stalled = true;
                    buffer_ms = Some(0);
                }
                LadderInput::Tick { .. }
                | LadderInput::SwitchCompleted { .. }
                | LadderInput::SwitchFailed { .. } => {}
            }
            let Some(cur_pos) = r.iter().position(|x| x.id == version_id) else {
                return idle(playing(
                    &version_id,
                    estimate_kbps,
                    buffer_ms,
                    last_switch_ms,
                ));
            };
            let cur_rate = r[cur_pos].rate;
            let gap_ok = last_switch_ms.is_none_or(|l| now.saturating_sub(l) >= cfg.min_gap_ms);
            let settled = last_switch_ms.is_none_or(|l| now.saturating_sub(l) >= cfg.settle_ms);

            // Down.
            let unsustainable = estimate_kbps.is_some_and(|e| !fits(cur_rate, e, cfg.fit_pct));
            slow_since_ms = if unsustainable {
                slow_since_ms.or(Some(now))
            } else {
                None
            };
            let critical =
                stalled || buffer_ms.is_some_and(|b| u64::from(b) < cfg.critical_buffer_ms);
            let low = buffer_ms.is_some_and(|b| u64::from(b) < cfg.low_buffer_ms);
            let confirmed =
                slow_since_ms.is_some_and(|s| now.saturating_sub(s) >= cfg.down_confirm_ms);
            let down = if cur_pos == 0 || !gap_ok {
                None
            } else if critical {
                Some(SwitchReason::Stalled)
            } else if unsustainable && settled && low {
                Some(SwitchReason::BufferLow)
            } else if unsustainable && settled && confirmed {
                Some(SwitchReason::Slow)
            } else {
                None
            };
            if let Some(reason) = down {
                let below = &r[..cur_pos];
                let target = match estimate_kbps {
                    Some(e) if unsustainable => below
                        .iter()
                        .rev()
                        .find(|x| fits(x.rate, e, cfg.fit_pct))
                        .unwrap_or(&below[0]),
                    _ => &below[below.len() - 1],
                };
                return LadderStep {
                    state: LadderState::Switching {
                        from_id: version_id,
                        to_id: target.id.to_owned(),
                        direction: SwitchDirection::Down,
                        started_ms: now,
                        estimate_kbps,
                        buffer_ms,
                        block_up_until_ms,
                    },
                    action: LadderAction::SwitchTo {
                        version_id: target.id.to_owned(),
                        direction: SwitchDirection::Down,
                        reason,
                    },
                };
            }

            // Up.
            let candidate = estimate_kbps.and_then(|e| {
                r.iter()
                    .rev()
                    .find(|x| x.rate > cur_rate && fits(x.rate, e, cfg.up_pct))
            });
            headroom_since_ms = if candidate.is_some() {
                headroom_since_ms.or(Some(now))
            } else {
                None
            };
            if let (Some(c), Some(h)) = (candidate, headroom_since_ms) {
                let held = now.saturating_sub(h) >= cfg.up_hold_ms;
                let aged = last_switch_ms.is_none_or(|l| now.saturating_sub(l) >= cfg.up_hold_ms);
                let roomy = buffer_ms.is_none_or(|b| u64::from(b) >= cfg.up_min_buffer_ms);
                if held && aged && roomy && !stalled && now >= block_up_until_ms {
                    return LadderStep {
                        state: LadderState::Switching {
                            from_id: version_id,
                            to_id: c.id.to_owned(),
                            direction: SwitchDirection::Up,
                            started_ms: now,
                            estimate_kbps,
                            buffer_ms,
                            block_up_until_ms,
                        },
                        action: LadderAction::SwitchTo {
                            version_id: c.id.to_owned(),
                            direction: SwitchDirection::Up,
                            reason: SwitchReason::Headroom,
                        },
                    };
                }
            }
            idle(LadderState::Playing {
                version_id,
                estimate_kbps,
                buffer_ms,
                slow_since_ms,
                headroom_since_ms,
                last_switch_ms,
                block_up_until_ms,
            })
        }
    }
}

#[cfg(test)]
mod tests;
