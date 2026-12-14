//! Merging fetched programs into the stored guide (CORE-PLAN section 3). Pure: the cache loads the
//! stored rows, calls [`merge`] and writes the result back.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::model::{ChannelId, Program, ProgramId, UtcMs};

/// A stored program with the generation of the refresh that wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub program: Program,
    pub generation: u64,
}

/// Plex airings of one program share a rating key, so the id adds the start: `ratingKey@beginsAt`.
pub fn plex_program_id(rating_key: &str, begins_at: i64) -> ProgramId {
    ProgramId(format!("{rating_key}@{begins_at}"))
}

/// A flat list of airings (the Plex grid) grouped by channel, each channel in start order.
pub fn group_by_channel(programs: &[Program]) -> BTreeMap<ChannelId, Vec<Program>> {
    let mut out: BTreeMap<ChannelId, Vec<Program>> = BTreeMap::new();
    for p in programs {
        out.entry(p.channel.clone()).or_default().push(p.clone());
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| (a.start, &a.id).cmp(&(b.start, &b.id)));
    }
    out
}

fn overlaps(p: &Program, from: UtcMs, to: UtcMs) -> bool {
    p.start < to && p.end > from
}

/// Of two rows with the same `(channel, id)`: the newer generation wins; equal generations pick the
/// same row whatever the order they arrive in.
fn better(a: Stored, b: Stored) -> Stored {
    use std::cmp::Ordering::{Greater, Less};
    match a.generation.cmp(&b.generation) {
        Greater => a,
        Less => b,
        std::cmp::Ordering::Equal => {
            if a.program == b.program || format!("{:?}", a.program) >= format!("{:?}", b.program) {
                a
            } else {
                b
            }
        }
    }
}

/// Stores a fetch of `[from, to)` for `channels` (the request, authoritative): existing programs of
/// those channels that overlap the window and carry an older generation go; the valid incoming
/// programs of those channels come in with `generation`, deduplicated by `(channel, id)`.
/// Channels of the request that are missing from `incoming` end up without programs in the window
/// (Plex grid, P5). The result is sorted by channel, start, id.
///
/// Idempotent, and independent of the order of fetches that share a generation.
pub fn merge(
    existing: Vec<Stored>,
    incoming: &[Program],
    channels: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
    generation: u64,
) -> Vec<Stored> {
    let requested: HashSet<&ChannelId> = channels.iter().collect();
    let mut rows: HashMap<(ChannelId, ProgramId), Stored> = HashMap::new();
    let mut put = |row: Stored| {
        let key = (row.program.channel.clone(), row.program.id.clone());
        match rows.remove(&key) {
            Some(prev) => rows.insert(key, better(prev, row)),
            None => rows.insert(key, row),
        };
    };
    for row in existing {
        let replaced = requested.contains(&row.program.channel)
            && overlaps(&row.program, from, to)
            && row.generation < generation;
        if !replaced && row.program.is_valid() {
            put(row);
        }
    }
    for p in incoming {
        if p.is_valid() && requested.contains(&p.channel) {
            put(Stored {
                program: p.clone(),
                generation,
            });
        }
    }
    let mut out: Vec<Stored> = rows.into_values().collect();
    out.sort_by(|a, b| {
        (&a.program.channel, a.program.start, &a.program.id).cmp(&(
            &b.program.channel,
            b.program.start,
            &b.program.id,
        ))
    });
    out
}
