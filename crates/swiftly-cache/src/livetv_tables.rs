//! SQLite tables of the Live TV guide (schema v2): channels, programs, and which 30-minute slots
//! of which channel were fetched. All DDL is `IF NOT EXISTS`, so a build that opens a file another
//! build left half-way can run the migration again.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, params, params_from_iter};
use swiftly_livetv::merge::{Stored, merge};
use swiftly_livetv::now_next::now_next as pure_now_next;
use swiftly_livetv::time::{HALF_HOUR_MS, HOUR_MS};
use swiftly_livetv::{Channel, ChannelId, NowNext, Program, UtcMs};

/// One guide slot is 30 minutes of the wall clock.
pub(crate) const SLOT_MS: i64 = HALF_HOUR_MS;

/// Ids per `IN (...)` list.
const IN_CHUNK: usize = 400;

/// What is known about one channel in one slot.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotState {
    /// The channel.
    pub channel: ChannelId,
    /// `start_ms / 1_800_000`.
    pub slot: i64,
    /// When the slot was fetched (seconds since 1970); `None` = never loaded (skeleton). A fetched
    /// slot without a program is "no guide data".
    pub fetched: Option<f64>,
    /// The refresh generation that fetched it (0 when never loaded).
    pub generation: u64,
    /// Fetched and younger than the TTL. Stale slots still render; they only trigger a refresh.
    pub fresh: bool,
}

/// Slot number of a time.
pub(crate) fn slot_of(ms: UtcMs) -> i64 {
    ms.div_euclid(SLOT_MS)
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn json<T: serde::Serialize>(v: &T) -> rusqlite::Result<Vec<u8>> {
    serde_json::to_vec(v).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn sort_key(c: &Channel) -> String {
    let (major, minor, tail) = &c.number.sort;
    format!("{major:010}.{minor:010}.{tail}|{}", c.name.to_lowercase())
}

/// The guide tables. Run on every open; also the body of the 1 to 2 migration.
pub(crate) const LIVETV_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS livetv_channel(
  scope TEXT NOT NULL, id TEXT NOT NULL, data BLOB NOT NULL, sort_key TEXT NOT NULL, fetched REAL NOT NULL,
  PRIMARY KEY(scope, id)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS livetv_program(
  scope TEXT NOT NULL, channel TEXT NOT NULL, id TEXT NOT NULL, start INTEGER NOT NULL, \"end\" INTEGER NOT NULL,
  data BLOB NOT NULL, gen INTEGER NOT NULL,
  PRIMARY KEY(scope, channel, id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS livetv_program_range ON livetv_program(scope, channel, \"end\", start);
CREATE TABLE IF NOT EXISTS livetv_slot(
  scope TEXT NOT NULL, channel TEXT NOT NULL, slot INTEGER NOT NULL, fetched REAL NOT NULL, gen INTEGER NOT NULL,
  PRIMARY KEY(scope, channel, slot)) WITHOUT ROWID;
";

/// Drops the guide tables (their indexes go with them).
pub(crate) fn drop_livetv(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "DROP TABLE IF EXISTS livetv_channel; DROP TABLE IF EXISTS livetv_program; DROP TABLE IF EXISTS livetv_slot;",
    )
}

/// 1 to 2. An older build that wiped a v2 file leaves these tables behind with stale rows, so the
/// step starts from nothing.
pub(crate) fn migrate_v1_v2(conn: &Connection) -> rusqlite::Result<()> {
    drop_livetv(conn)?;
    conn.execute_batch(LIVETV_SCHEMA)
}

/// Deletes every guide row of one scope.
pub(crate) fn drop_livetv_scope(conn: &Connection, scope: &str) -> rusqlite::Result<()> {
    for table in ["livetv_channel", "livetv_program", "livetv_slot"] {
        conn.execute(
            &format!("DELETE FROM {table} WHERE scope=?1"),
            params![scope],
        )?;
    }
    Ok(())
}

/// Replaces the channel list of the scope. Channels that are not in `list` leave with their
/// programs and slots.
pub(crate) fn put_channels(
    conn: &Connection,
    scope: &str,
    list: &[Channel],
    now: f64,
) -> rusqlite::Result<()> {
    let keep: HashSet<&str> = list.iter().map(|c| c.id.0.as_str()).collect();
    let mut gone = Vec::new();
    {
        let mut st = conn.prepare_cached("SELECT id FROM livetv_channel WHERE scope=?1")?;
        for id in st.query_map(params![scope], |r| r.get::<_, String>(0))? {
            let id = id?;
            if !keep.contains(id.as_str()) {
                gone.push(id);
            }
        }
    }
    for id in &gone {
        delete_channel(conn, scope, id)?;
    }
    let mut ins = conn.prepare_cached(
        "INSERT OR REPLACE INTO livetv_channel(scope, id, data, sort_key, fetched) VALUES(?1,?2,?3,?4,?5)",
    )?;
    for c in list {
        ins.execute(params![scope, c.id.0, json(c)?, sort_key(c), now])?;
    }
    Ok(())
}

fn delete_channel(conn: &Connection, scope: &str, id: &str) -> rusqlite::Result<()> {
    for table in ["livetv_channel", "livetv_program", "livetv_slot"] {
        let col = if table == "livetv_channel" {
            "id"
        } else {
            "channel"
        };
        conn.execute(
            &format!("DELETE FROM {table} WHERE scope=?1 AND {col}=?2"),
            params![scope, id],
        )?;
    }
    Ok(())
}

/// The channel list in number order. Rows that no longer parse are skipped.
pub(crate) fn channels(conn: &Connection, scope: &str) -> rusqlite::Result<Vec<Channel>> {
    let mut st = conn
        .prepare_cached("SELECT data FROM livetv_channel WHERE scope=?1 ORDER BY sort_key, id")?;
    let rows = st.query_map(params![scope], |r| r.get::<_, Vec<u8>>(0))?;
    let mut out = Vec::new();
    for data in rows {
        if let Ok(c) = serde_json::from_slice(&data?) {
            out.push(c);
        }
    }
    Ok(out)
}

/// Oldest `fetched` of the channel list, if there is one.
pub(crate) fn channels_fetched(conn: &Connection, scope: &str) -> rusqlite::Result<Option<f64>> {
    conn.query_row(
        "SELECT MIN(fetched) FROM livetv_channel WHERE scope=?1",
        params![scope],
        |r| r.get(0),
    )
}

/// Stored programs of `ids` that overlap `[from, to)`, by channel then start. The generation is
/// kept for the merge.
fn stored_rows(
    conn: &Connection,
    scope: &str,
    ids: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
) -> rusqlite::Result<Vec<(Program, u64)>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(IN_CHUNK) {
        let sql = format!(
            "SELECT data, gen FROM livetv_program WHERE scope=? AND \"end\" > ? AND start < ? AND channel IN ({}) ORDER BY channel, start, id",
            placeholders(chunk.len())
        );
        let mut st = conn.prepare_cached(&sql)?;
        let mut args: Vec<rusqlite::types::Value> =
            vec![scope.to_owned().into(), from.into(), to.into()];
        args.extend(chunk.iter().map(|c| c.0.clone().into()));
        let rows = st.query_map(params_from_iter(args), |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (data, generation) = row?;
            if let Ok(p) = serde_json::from_slice::<Program>(&data) {
                out.push((p, generation.max(0) as u64));
            }
        }
    }
    Ok(out)
}

/// Programs of `ids` overlapping `[from, to)`, ordered by channel then start.
pub(crate) fn programs(
    conn: &Connection,
    scope: &str,
    ids: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
) -> rusqlite::Result<Vec<Program>> {
    Ok(stored_rows(conn, scope, ids, from, to)?
        .into_iter()
        .map(|(p, _)| p)
        .collect())
}

/// Merges a fetch of `[from, to)` for `request` into the stored guide ([`merge`]).
pub(crate) fn put_programs(
    conn: &Connection,
    scope: &str,
    generation: u64,
    request: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
    incoming: &[Program],
) -> rusqlite::Result<()> {
    // An answer without one valid program for the request is "no update": servers answer empty
    // while they refresh their own guide, and that must not wipe what is stored. A channel that
    // is merely missing from a non-empty answer (Plex grid) still ends up empty (see `merge`).
    let wanted: HashSet<&ChannelId> = request.iter().collect();
    if !incoming
        .iter()
        .any(|p| p.is_valid() && wanted.contains(&p.channel))
    {
        return Ok(());
    }
    let loaded = stored_rows(conn, scope, request, from, to)?;
    let existing: Vec<Stored> = loaded
        .iter()
        .map(|(p, g)| Stored {
            program: p.clone(),
            generation: *g,
        })
        .collect();
    let merged = merge(existing.clone(), incoming, request, from, to, generation);
    let before: HashMap<(&ChannelId, &str), &Stored> = existing
        .iter()
        .map(|s| ((&s.program.channel, s.program.id.0.as_str()), s))
        .collect();
    let after: HashMap<(&ChannelId, &str), &Stored> = merged
        .iter()
        .map(|s| ((&s.program.channel, s.program.id.0.as_str()), s))
        .collect();
    let mut del =
        conn.prepare_cached("DELETE FROM livetv_program WHERE scope=?1 AND channel=?2 AND id=?3")?;
    for (key, _) in before.iter().filter(|(k, _)| !after.contains_key(*k)) {
        del.execute(params![scope, key.0.0, key.1])?;
    }
    let mut ins = conn.prepare_cached(
        "INSERT OR REPLACE INTO livetv_program(scope, channel, id, start, \"end\", data, gen) VALUES(?1,?2,?3,?4,?5,?6,?7)",
    )?;
    for row in &merged {
        if before.get(&(&row.program.channel, row.program.id.0.as_str())) == Some(&row) {
            continue;
        }
        let p = &row.program;
        ins.execute(params![
            scope,
            p.channel.0,
            p.id.0,
            p.start,
            p.end,
            json(p)?,
            row.generation as i64
        ])?;
    }
    Ok(())
}

/// Marks every 30-minute slot of `[from, to)` as fetched for the channels.
pub(crate) fn mark_slots(
    conn: &Connection,
    scope: &str,
    ids: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
    generation: u64,
    now: f64,
) -> rusqlite::Result<()> {
    if to <= from {
        return Ok(());
    }
    let mut ins = conn.prepare_cached(
        "INSERT OR REPLACE INTO livetv_slot(scope, channel, slot, fetched, gen) VALUES(?1,?2,?3,?4,?5)",
    )?;
    for c in ids {
        for slot in slot_of(from)..=slot_of(to - 1) {
            ins.execute(params![scope, c.0, slot, now, generation as i64])?;
        }
    }
    Ok(())
}

/// One entry per channel and slot of `[from, to)`, channel-major, in the order of `ids`.
pub(crate) fn slot_state(
    conn: &Connection,
    scope: &str,
    ids: &[ChannelId],
    from: UtcMs,
    to: UtcMs,
    now: f64,
    ttl: f64,
) -> rusqlite::Result<Vec<SlotState>> {
    if to <= from {
        return Ok(Vec::new());
    }
    let (first, last) = (slot_of(from), slot_of(to - 1));
    let mut known: HashMap<(String, i64), (f64, u64)> = HashMap::new();
    for chunk in ids.chunks(IN_CHUNK) {
        let sql = format!(
            "SELECT channel, slot, fetched, gen FROM livetv_slot WHERE scope=? AND slot>=? AND slot<=? AND channel IN ({})",
            placeholders(chunk.len())
        );
        let mut st = conn.prepare_cached(&sql)?;
        let mut args: Vec<rusqlite::types::Value> =
            vec![scope.to_owned().into(), first.into(), last.into()];
        args.extend(chunk.iter().map(|c| c.0.clone().into()));
        let rows = st.query_map(params_from_iter(args), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        for row in rows {
            let (c, slot, fetched, generation) = row?;
            known.insert((c, slot), (fetched, generation.max(0) as u64));
        }
    }
    let mut out = Vec::with_capacity(ids.len() * (last - first + 1) as usize);
    for c in ids {
        for slot in first..=last {
            let hit = known.get(&(c.0.clone(), slot));
            out.push(SlotState {
                channel: c.clone(),
                slot,
                fetched: hit.map(|h| h.0),
                generation: hit.map_or(0, |h| h.1),
                fresh: hit.is_some_and(|h| now - h.0 <= ttl),
            });
        }
    }
    Ok(out)
}

/// What is on now and next on each channel (`at` is UTC ms). Looks 12 hours ahead.
pub(crate) fn now_next(
    conn: &Connection,
    scope: &str,
    ids: &[ChannelId],
    at: UtcMs,
) -> rusqlite::Result<Vec<NowNext>> {
    let rows = programs(conn, scope, ids, at, at + 12 * HOUR_MS)?;
    let mut by: HashMap<&ChannelId, Vec<Program>> = HashMap::new();
    for p in &rows {
        by.entry(&p.channel).or_default().push(p.clone());
    }
    Ok(ids
        .iter()
        .map(|c| pure_now_next(c, by.get(c).map_or(&[][..], Vec::as_slice), at))
        .collect())
}

/// Bytes of guide payload (channels and programs) of the scope.
pub(crate) fn scope_bytes(conn: &Connection, scope: &str) -> rusqlite::Result<u64> {
    let n: i64 = conn.query_row(
        "SELECT COALESCE((SELECT SUM(length(data)) FROM livetv_program WHERE scope=?1),0)
              + COALESCE((SELECT SUM(length(data)) FROM livetv_channel WHERE scope=?1),0)",
        params![scope],
        |r| r.get(0),
    )?;
    Ok(n.max(0) as u64)
}

/// The latest end of any stored program of the scope.
pub(crate) fn programs_end(conn: &Connection, scope: &str) -> rusqlite::Result<Option<UtcMs>> {
    conn.query_row(
        "SELECT MAX(\"end\") FROM livetv_program WHERE scope=?1",
        params![scope],
        |r| r.get(0),
    )
}

/// The highest generation stored for the scope (0 when empty).
pub(crate) fn max_generation(conn: &Connection, scope: &str) -> rusqlite::Result<u64> {
    let n: i64 = conn.query_row(
        "SELECT MAX(COALESCE((SELECT MAX(gen) FROM livetv_program WHERE scope=?1),0),
                    COALESCE((SELECT MAX(gen) FROM livetv_slot WHERE scope=?1),0))",
        params![scope],
        |r| r.get(0),
    )?;
    Ok(n.max(0) as u64)
}

/// Brings the scope under `budget` bytes: first rows of channels that left the list, then the
/// slots with the oldest `fetched` and the programs that start in them. Slots and programs that
/// touch `[keep_from, keep_to)` (the current window) are never removed. Returns the size after.
pub(crate) fn evict(
    conn: &Connection,
    scope: &str,
    budget: u64,
    keep_from: UtcMs,
    keep_to: UtcMs,
) -> rusqlite::Result<u64> {
    let mut size = scope_bytes(conn, scope)?;
    if size <= budget {
        return Ok(size);
    }
    for table in ["livetv_program", "livetv_slot"] {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE scope=?1 AND channel NOT IN (SELECT id FROM livetv_channel WHERE scope=?1)"
            ),
            params![scope],
        )?;
    }
    size = scope_bytes(conn, scope)?;
    while size > budget {
        let victims: Vec<(String, i64)> = {
            let mut st = conn.prepare_cached(
                "SELECT channel, slot FROM livetv_slot WHERE scope=?1
                   AND NOT (slot * ?4 < ?3 AND (slot + 1) * ?4 > ?2)
                 ORDER BY fetched, slot, channel LIMIT 200",
            )?;
            st.query_map(params![scope, keep_from, keep_to, SLOT_MS], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        if victims.is_empty() {
            break;
        }
        let mut del_p = conn.prepare_cached(
            "DELETE FROM livetv_program WHERE scope=?1 AND channel=?2 AND start >= ?3 AND start < ?4
               AND NOT (start < ?6 AND \"end\" > ?5)",
        )?;
        let mut del_s = conn
            .prepare_cached("DELETE FROM livetv_slot WHERE scope=?1 AND channel=?2 AND slot=?3")?;
        for (channel, slot) in &victims {
            del_p.execute(params![
                scope,
                channel,
                slot * SLOT_MS,
                (slot + 1) * SLOT_MS,
                keep_from,
                keep_to
            ])?;
            del_s.execute(params![scope, channel, slot])?;
        }
        size = scope_bytes(conn, scope)?;
    }
    Ok(size)
}

/// Deletes programs that ended at or before `cutoff` and the slots that end at or before it.
pub(crate) fn prune_before(conn: &Connection, scope: &str, cutoff: UtcMs) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM livetv_program WHERE scope=?1 AND \"end\" <= ?2",
        params![scope, cutoff],
    )?;
    conn.execute(
        "DELETE FROM livetv_slot WHERE scope=?1 AND (slot + 1) * ?3 <= ?2",
        params![scope, cutoff, SLOT_MS],
    )?;
    Ok(())
}
