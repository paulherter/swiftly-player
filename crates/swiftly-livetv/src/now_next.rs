//! What is on now and next on one channel.

use crate::model::{ChannelId, NowNext, Program, UtcMs};
use crate::timeline::slots;

/// `now` is the program whose slot holds `now` (see [`crate::timeline`]), `next` the one of the slot after it (or after `now`
/// when nothing airs). Both carry the times of their slot, as the grid's cells do. Invalid programs are ignored.
pub fn now_next(channel: &ChannelId, programs: &[Program], now: UtcMs) -> NowNext {
    let slots = slots(programs.iter().filter(|p| p.channel == *channel));
    let after = slots.partition_point(|s| s.end <= now);
    let current = slots.get(after).filter(|s| s.start <= now);
    let next = slots.get(after + usize::from(current.is_some()));
    let progress = current.map(|c| {
        let done = (now - c.start) as f64 / (c.end - c.start) as f64;
        done.clamp(0.0, 1.0) as f32
    });
    NowNext {
        channel: channel.clone(),
        now: current.map(|s| s.to_program()),
        next: next.map(|s| s.to_program()),
        progress,
        at: now,
    }
}
