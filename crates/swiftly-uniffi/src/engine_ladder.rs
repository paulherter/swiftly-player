//! The version ladder of the Engine (`swiftly_playback::ladder`) for the hosts: pick the version to
//! play from the plan's `versions[]` and the measured speed, and decide during playback when to
//! switch down or back up. Two pure functions over plain values: the host keeps the
//! [`EngineLadderState`] between calls, feeds [`EngineLadderInput`]s and carries out the
//! [`EngineLadderAction`]. No clock and no I/O here; time is the host's monotonic milliseconds.

use swiftly_playback::ladder as core;

use crate::engine::EnginePlanVersion;

/// The tunable numbers of the rule; start from [`engine_ladder_default_config`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineLadderConfig {
    /// A version fits when its rate is at most this share of the estimate (down side).
    pub fit_pct: u32,
    /// A higher version may be tried only within this stricter share (up side).
    pub up_pct: u32,
    /// Without a first sample after this long the original plays.
    pub measure_timeout_ms: u64,
    /// The playing version must stay too heavy this long before a normal switch down.
    pub down_confirm_ms: u64,
    /// After a switch no normal switch down for this long.
    pub settle_ms: u64,
    /// Headroom must last this long, and the last switch be this old, before going up.
    pub up_hold_ms: u64,
    /// Hard floor between any two switches.
    pub min_gap_ms: u64,
    /// Below this buffer a too heavy version is left at once.
    pub low_buffer_ms: u64,
    /// Below this buffer the version is left at once.
    pub critical_buffer_ms: u64,
    /// Going up needs at least this much buffer.
    pub up_min_buffer_ms: u64,
    /// The host has this long to finish a switch.
    pub switch_timeout_ms: u64,
    /// After a failed switch no going up for this long.
    pub fail_cooldown_ms: u64,
}

/// Direction of a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineSwitchDirection {
    /// To a lighter version.
    Down,
    /// To a better version.
    Up,
}

/// Why a switch was ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineSwitchReason {
    /// The line cannot carry the playing version.
    Slow,
    /// The line cannot carry it and the buffer runs low.
    BufferLow,
    /// The player stalled or the buffer is critical.
    Stalled,
    /// Stable headroom for a better version.
    Headroom,
}

/// The state of the ladder; keep it and hand it back with the next input.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EngineLadderState {
    /// Zero versions (`version_id` empty: plain play) or one: nothing to choose.
    Fixed { version_id: Option<String> },
    /// Waiting for the first bandwidth sample.
    Measuring { started_ms: u64 },
    /// One version plays.
    Playing {
        version_id: String,
        estimate_kbps: Option<u32>,
        buffer_ms: Option<u32>,
        slow_since_ms: Option<u64>,
        headroom_since_ms: Option<u64>,
        last_switch_ms: Option<u64>,
        block_up_until_ms: u64,
    },
    /// The host is moving the player to another version.
    Switching {
        from_id: String,
        to_id: String,
        direction: EngineSwitchDirection,
        started_ms: u64,
        estimate_kbps: Option<u32>,
        buffer_ms: Option<u32>,
        block_up_until_ms: u64,
    },
}

/// What happened; every input carries the host's monotonic time in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EngineLadderInput {
    /// A measured line speed in kbit/s (test download or the speed of the segments).
    Bandwidth { now_ms: u64, kbps: u32 },
    /// Milliseconds of video buffered ahead.
    Buffer { now_ms: u64, buffer_ms: u32 },
    /// The player ran dry.
    Stall { now_ms: u64 },
    /// Time passes; send at least once a second.
    Tick { now_ms: u64 },
    /// The host finished the switch it was told to make.
    SwitchCompleted { now_ms: u64 },
    /// The host could not make the switch; the old version still plays.
    SwitchFailed { now_ms: u64 },
}

/// What the host does now.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EngineLadderAction {
    /// Nothing.
    None,
    /// Run the bandwidth test and send the result as `Bandwidth`.
    MeasureBandwidth,
    /// Start playing this version (`None`: plain play, the plan decides).
    Play { version_id: Option<String> },
    /// Switch the running player, then send `SwitchCompleted` or `SwitchFailed`.
    SwitchTo {
        version_id: String,
        direction: EngineSwitchDirection,
        reason: EngineSwitchReason,
    },
}

/// The new state and the action that goes with it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EngineLadderStep {
    pub state: EngineLadderState,
    pub action: EngineLadderAction,
}

fn versions_in(v: &[EnginePlanVersion]) -> Vec<core::LadderVersion> {
    v.iter()
        .map(|v| core::LadderVersion {
            id: v.id.clone(),
            original: v.kind == "original",
            height: v.height,
            bitrate_kbps: v.bitrate_kbps,
        })
        .collect()
}

impl From<core::LadderConfig> for EngineLadderConfig {
    fn from(c: core::LadderConfig) -> Self {
        Self {
            fit_pct: c.fit_pct,
            up_pct: c.up_pct,
            measure_timeout_ms: c.measure_timeout_ms,
            down_confirm_ms: c.down_confirm_ms,
            settle_ms: c.settle_ms,
            up_hold_ms: c.up_hold_ms,
            min_gap_ms: c.min_gap_ms,
            low_buffer_ms: c.low_buffer_ms,
            critical_buffer_ms: c.critical_buffer_ms,
            up_min_buffer_ms: c.up_min_buffer_ms,
            switch_timeout_ms: c.switch_timeout_ms,
            fail_cooldown_ms: c.fail_cooldown_ms,
        }
    }
}

impl From<EngineLadderConfig> for core::LadderConfig {
    fn from(c: EngineLadderConfig) -> Self {
        Self {
            fit_pct: c.fit_pct,
            up_pct: c.up_pct,
            measure_timeout_ms: c.measure_timeout_ms,
            down_confirm_ms: c.down_confirm_ms,
            settle_ms: c.settle_ms,
            up_hold_ms: c.up_hold_ms,
            min_gap_ms: c.min_gap_ms,
            low_buffer_ms: c.low_buffer_ms,
            critical_buffer_ms: c.critical_buffer_ms,
            up_min_buffer_ms: c.up_min_buffer_ms,
            switch_timeout_ms: c.switch_timeout_ms,
            fail_cooldown_ms: c.fail_cooldown_ms,
        }
    }
}

impl From<core::SwitchDirection> for EngineSwitchDirection {
    fn from(d: core::SwitchDirection) -> Self {
        match d {
            core::SwitchDirection::Down => Self::Down,
            core::SwitchDirection::Up => Self::Up,
        }
    }
}

impl From<EngineSwitchDirection> for core::SwitchDirection {
    fn from(d: EngineSwitchDirection) -> Self {
        match d {
            EngineSwitchDirection::Down => Self::Down,
            EngineSwitchDirection::Up => Self::Up,
        }
    }
}

impl From<core::SwitchReason> for EngineSwitchReason {
    fn from(r: core::SwitchReason) -> Self {
        match r {
            core::SwitchReason::Slow => Self::Slow,
            core::SwitchReason::BufferLow => Self::BufferLow,
            core::SwitchReason::Stalled => Self::Stalled,
            core::SwitchReason::Headroom => Self::Headroom,
        }
    }
}

impl From<core::LadderState> for EngineLadderState {
    fn from(s: core::LadderState) -> Self {
        use core::LadderState as S;
        match s {
            S::Fixed { version_id } => Self::Fixed { version_id },
            S::Measuring { started_ms } => Self::Measuring { started_ms },
            S::Playing {
                version_id,
                estimate_kbps,
                buffer_ms,
                slow_since_ms,
                headroom_since_ms,
                last_switch_ms,
                block_up_until_ms,
            } => Self::Playing {
                version_id,
                estimate_kbps,
                buffer_ms,
                slow_since_ms,
                headroom_since_ms,
                last_switch_ms,
                block_up_until_ms,
            },
            S::Switching {
                from_id,
                to_id,
                direction,
                started_ms,
                estimate_kbps,
                buffer_ms,
                block_up_until_ms,
            } => Self::Switching {
                from_id,
                to_id,
                direction: direction.into(),
                started_ms,
                estimate_kbps,
                buffer_ms,
                block_up_until_ms,
            },
        }
    }
}

impl From<EngineLadderState> for core::LadderState {
    fn from(s: EngineLadderState) -> Self {
        use EngineLadderState as S;
        match s {
            S::Fixed { version_id } => Self::Fixed { version_id },
            S::Measuring { started_ms } => Self::Measuring { started_ms },
            S::Playing {
                version_id,
                estimate_kbps,
                buffer_ms,
                slow_since_ms,
                headroom_since_ms,
                last_switch_ms,
                block_up_until_ms,
            } => Self::Playing {
                version_id,
                estimate_kbps,
                buffer_ms,
                slow_since_ms,
                headroom_since_ms,
                last_switch_ms,
                block_up_until_ms,
            },
            S::Switching {
                from_id,
                to_id,
                direction,
                started_ms,
                estimate_kbps,
                buffer_ms,
                block_up_until_ms,
            } => Self::Switching {
                from_id,
                to_id,
                direction: direction.into(),
                started_ms,
                estimate_kbps,
                buffer_ms,
                block_up_until_ms,
            },
        }
    }
}

impl From<EngineLadderInput> for core::LadderInput {
    fn from(i: EngineLadderInput) -> Self {
        use EngineLadderInput as I;
        match i {
            I::Bandwidth { now_ms, kbps } => Self::Bandwidth { now_ms, kbps },
            I::Buffer { now_ms, buffer_ms } => Self::Buffer { now_ms, buffer_ms },
            I::Stall { now_ms } => Self::Stall { now_ms },
            I::Tick { now_ms } => Self::Tick { now_ms },
            I::SwitchCompleted { now_ms } => Self::SwitchCompleted { now_ms },
            I::SwitchFailed { now_ms } => Self::SwitchFailed { now_ms },
        }
    }
}

impl From<core::LadderAction> for EngineLadderAction {
    fn from(a: core::LadderAction) -> Self {
        match a {
            core::LadderAction::None => Self::None,
            core::LadderAction::MeasureBandwidth => Self::MeasureBandwidth,
            core::LadderAction::Play { version_id } => Self::Play { version_id },
            core::LadderAction::SwitchTo {
                version_id,
                direction,
                reason,
            } => Self::SwitchTo {
                version_id,
                direction: direction.into(),
                reason: reason.into(),
            },
        }
    }
}

impl From<core::LadderStep> for EngineLadderStep {
    fn from(s: core::LadderStep) -> Self {
        Self {
            state: s.state.into(),
            action: s.action.into(),
        }
    }
}

/// The shipped numbers of the rule.
#[uniffi::export]
pub fn engine_ladder_default_config() -> EngineLadderConfig {
    core::LadderConfig::default().into()
}

/// Starts a play from the plan's `versions[]`. With `seed_kbps` (the speed of the last bandwidth
/// test) the version is chosen at once, else the action is `MeasureBandwidth`.
#[uniffi::export]
pub fn engine_ladder_start(
    versions: Vec<EnginePlanVersion>,
    config: EngineLadderConfig,
    now_ms: u64,
    seed_kbps: Option<u32>,
) -> EngineLadderStep {
    core::start(&versions_in(&versions), &config.into(), now_ms, seed_kbps).into()
}

/// The one transition: the state and an input in, the new state and the host's next action out.
#[uniffi::export]
pub fn engine_ladder_step(
    versions: Vec<EnginePlanVersion>,
    config: EngineLadderConfig,
    state: EngineLadderState,
    input: EngineLadderInput,
) -> EngineLadderStep {
    core::step(
        &versions_in(&versions),
        &config.into(),
        state.into(),
        input.into(),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(id: &str, kind: &str, kbps: u32) -> EnginePlanVersion {
        EnginePlanVersion {
            id: id.into(),
            kind: kind.into(),
            height: None,
            bitrate_kbps: Some(kbps),
        }
    }

    #[test]
    fn the_exported_functions_pick_and_switch_down() {
        let vs = vec![
            ver("original", "original", 18_000),
            ver("720p", "optimized", 2_000),
        ];
        let cfg = engine_ladder_default_config();
        let s = engine_ladder_start(vs.clone(), cfg.clone(), 0, None);
        assert_eq!(s.action, EngineLadderAction::MeasureBandwidth);
        let s = engine_ladder_step(
            vs.clone(),
            cfg.clone(),
            s.state,
            EngineLadderInput::Bandwidth {
                now_ms: 500,
                kbps: 30_000,
            },
        );
        assert_eq!(
            s.action,
            EngineLadderAction::Play {
                version_id: Some("original".into())
            }
        );
        let s = engine_ladder_step(
            vs,
            cfg,
            s.state,
            EngineLadderInput::Stall { now_ms: 20_000 },
        );
        assert!(matches!(
            s.action,
            EngineLadderAction::SwitchTo {
                direction: EngineSwitchDirection::Down,
                ..
            }
        ));
    }

    #[test]
    fn empty_versions_play_plain() {
        let s = engine_ladder_start(vec![], engine_ladder_default_config(), 0, Some(1_000));
        assert_eq!(s.action, EngineLadderAction::Play { version_id: None });
    }
}
