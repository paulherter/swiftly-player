//! What is on now and next on one channel.

use crate::model::{ChannelId, NowNext, Program, UtcMs};

/// `now` is the program with `start <= now < end` (of overlapping ones the one that started
/// latest); `next` the earliest program that starts at or
/// after the end of `now` (or after `now` when nothing airs). Invalid programs are ignored.
pub fn now_next(channel: &ChannelId, programs: &[Program], now: UtcMs) -> NowNext {
    let mut valid: Vec<&Program> = programs
        .iter()
        .filter(|p| p.channel == *channel && p.is_valid())
        .collect();
    valid.sort_by_key(|p| p.start);
    let current = valid
        .iter()
        .rfind(|p| p.start <= now && now < p.end)
        .copied();
    let after = current.map_or(now + 1, |c| c.end);
    let next = valid
        .iter()
        .find(|p| p.start >= after && Some(**p) != current)
        .copied();
    let progress = current.map(|c| {
        let done = (now - c.start) as f64 / (c.end - c.start) as f64;
        done.clamp(0.0, 1.0) as f32
    });
    NowNext {
        channel: channel.clone(),
        now: current.cloned(),
        next: next.cloned(),
        progress,
        at: now,
    }
}
