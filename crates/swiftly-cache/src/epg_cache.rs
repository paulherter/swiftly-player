//! The on-device programme guide: channels, programs and the slots that were fetched, in the same
//! SQLite file as the entity cache (schema v2). See `livetv_tables` for the rows and
//! `swiftly_livetv::merge` for how a fetch lands in them.
//!
//! * **Generations.** [`EpgCache::begin_refresh`] hands out a [`EpgTicket`] with a generation that
//!   grows with every refresh start. A response is written with the ticket it was requested with;
//!   when a newer refresh has begun in the meantime the write is [`PutOutcome::Dropped`] (G-5).
//! * **TTL.** A fetched slot is fresh for [`TTL_SECS`]; older slots still read, they only say stale.
//! * **Offline.** [`EpgCache::set_offline`]: reads work, writes are [`PutOutcome::Offline`].
//! * **Bounded.** Programs that ended more than 6 hours ago go with every write; a scope above its
//!   byte budget loses the oldest fetched slots first, never the window just written.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use swiftly_livetv::time::HOUR_MS;
use swiftly_livetv::{Channel, ChannelId, NowNext, Program, UtcMs};

use crate::livetv_tables as t;
use crate::{CacheError, EntityCache, Scope, Ticket, lock};

pub use crate::livetv_tables::SlotState;

/// Seconds a fetched slot counts as fresh (15 minutes).
pub const TTL_SECS: f64 = 900.0;

/// Payload bytes per scope before eviction starts (8 MB).
pub const DEFAULT_BUDGET: u64 = 8 * 1024 * 1024;

/// How long a program stays after it ended (keeps "earlier today").
const KEEP_AFTER_END_MS: i64 = 6 * HOUR_MS;

/// What a write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutOutcome {
    /// Written.
    Stored,
    /// A newer refresh began after this response was requested; nothing written.
    Dropped,
    /// The cache is offline (read-only); nothing written.
    Offline,
}

/// Taken when a refresh starts and handed back with each response of it.
#[derive(Debug, Clone)]
pub struct EpgTicket {
    scope: Scope,
    generation: u64,
    entity: Ticket,
}

impl EpgTicket {
    /// The refresh generation (grows with every [`EpgCache::begin_refresh`] of the scope).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The scope the refresh belongs to.
    pub fn scope(&self) -> &Scope {
        &self.scope
    }
}

struct Shared {
    /// Latest generation handed out per scope.
    generations: Mutex<HashMap<Scope, u64>>,
    offline: AtomicBool,
}

/// The guide cache. Cheap to clone; clones share everything.
#[derive(Clone)]
pub struct EpgCache {
    cache: EntityCache,
    shared: Arc<Shared>,
    budget: u64,
}

impl EpgCache {
    /// Wraps the entity cache (same file, same scope rules).
    pub fn new(cache: EntityCache) -> Self {
        Self {
            cache,
            shared: Arc::new(Shared {
                generations: Mutex::new(HashMap::new()),
                offline: AtomicBool::new(false),
            }),
            budget: DEFAULT_BUDGET,
        }
    }

    /// The same cache with another per-scope byte budget.
    #[must_use]
    pub fn with_budget(mut self, bytes: u64) -> Self {
        self.budget = bytes;
        self
    }

    /// Offline: reads work, writes are skipped.
    pub fn set_offline(&self, offline: bool) {
        self.shared.offline.store(offline, Ordering::Relaxed);
    }

    /// Whether writes are skipped.
    pub fn is_offline(&self) -> bool {
        self.shared.offline.load(Ordering::Relaxed)
    }

    fn now_ms(&self) -> UtcMs {
        (self.cache.now() * 1000.0) as UtcMs
    }

    /// Starts a refresh: a new generation, above everything stored so far (also after a restart).
    pub fn begin_refresh(&self, scope: &Scope) -> EpgTicket {
        let mut gens = lock(&self.shared.generations);
        let current = match gens.get(scope) {
            Some(g) => *g,
            None => self
                .cache
                .with_db(|c| t::max_generation(c, &scope.0))
                .unwrap_or(0),
        };
        let generation = current + 1;
        gens.insert(scope.clone(), generation);
        EpgTicket {
            scope: scope.clone(),
            generation,
            entity: self.cache.ticket(scope),
        }
    }

    /// Replaces the channel list of the scope; channels that left it take their programs along.
    ///
    /// # Errors
    /// [`CacheError::StaleTicket`] if the scope was dropped, [`CacheError::Storage`] otherwise.
    pub fn put_channels(
        &self,
        ticket: &EpgTicket,
        list: &[Channel],
    ) -> Result<PutOutcome, CacheError> {
        let gens = lock(&self.shared.generations);
        self.cache.check(&ticket.entity)?;
        if self.is_offline() {
            return Ok(PutOutcome::Offline);
        }
        if gens
            .get(&ticket.scope)
            .is_some_and(|g| ticket.generation < *g)
        {
            return Ok(PutOutcome::Dropped);
        }
        let now = self.cache.now();
        self.cache.with_db(|c| {
            let tx =
                rusqlite::Transaction::new_unchecked(c, rusqlite::TransactionBehavior::Immediate)?;
            t::put_channels(&tx, &ticket.scope.0, list, now)?;
            tx.commit()
        })?;
        self.cache.still(&ticket.entity)?;
        Ok(PutOutcome::Stored)
    }

    /// Stores the answer for `request` over `[from, to)` and marks those slots as fetched, in one
    /// transaction. Channels of the request without programs in `incoming` end up empty ("no guide
    /// data"). `request` is every channel the fetch covered: one page for a per-channel server,
    /// the whole list for a global grid.
    ///
    /// # Errors
    /// [`CacheError::StaleTicket`] if the scope was dropped, [`CacheError::Storage`] otherwise.
    pub fn put_programs(
        &self,
        ticket: &EpgTicket,
        request: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        incoming: &[Program],
    ) -> Result<PutOutcome, CacheError> {
        let gens = lock(&self.shared.generations);
        self.cache.check(&ticket.entity)?;
        if self.is_offline() {
            return Ok(PutOutcome::Offline);
        }
        if gens
            .get(&ticket.scope)
            .is_some_and(|g| ticket.generation < *g)
        {
            return Ok(PutOutcome::Dropped);
        }
        let (now, cutoff, budget) = (
            self.cache.now(),
            self.now_ms() - KEEP_AFTER_END_MS,
            self.budget,
        );
        let scope = &ticket.scope.0;
        self.cache.with_db(|c| {
            let tx =
                rusqlite::Transaction::new_unchecked(c, rusqlite::TransactionBehavior::Immediate)?;
            t::put_programs(&tx, scope, ticket.generation, request, from, to, incoming)?;
            t::mark_slots(&tx, scope, request, from, to, ticket.generation, now)?;
            t::prune_before(&tx, scope, cutoff)?;
            t::evict(&tx, scope, budget, from, to)?;
            tx.commit()
        })?;
        self.cache.still(&ticket.entity)?;
        Ok(PutOutcome::Stored)
    }

    /// Deletes what ended before `now - 6 h` (the day change; writes do it too).
    pub fn prune(&self, scope: &Scope) {
        let cutoff = self.now_ms() - KEEP_AFTER_END_MS;
        let _ = self.cache.with_db(|c| t::prune_before(c, &scope.0, cutoff));
    }

    /// The channel list in number order (empty when none is stored).
    pub fn channels(&self, scope: &Scope) -> Vec<Channel> {
        self.cache
            .with_db(|c| t::channels(c, &scope.0))
            .unwrap_or_default()
    }

    /// When the channel list was fetched (seconds since 1970).
    pub fn channels_fetched(&self, scope: &Scope) -> Option<f64> {
        self.cache
            .with_db(|c| t::channels_fetched(c, &scope.0))
            .ok()
            .flatten()
    }

    /// Programs of `ids` overlapping `[from, to)`, by channel then start. One query.
    pub fn programs(
        &self,
        scope: &Scope,
        ids: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
    ) -> Vec<Program> {
        self.cache
            .with_db(|c| t::programs(c, &scope.0, ids, from, to))
            .unwrap_or_default()
    }

    /// The latest end of any program in the cache of the scope: how far the guide reaches.
    pub fn programs_end(&self, scope: &Scope) -> Option<UtcMs> {
        self.cache
            .with_db(|c| t::programs_end(c, &scope.0))
            .ok()
            .flatten()
    }

    /// One entry per channel and 30-minute slot of `[from, to)`: never loaded, or fetched (fresh
    /// or stale by [`TTL_SECS`]). A fetched slot that no program covers is "no guide data".
    pub fn slot_state(
        &self,
        scope: &Scope,
        ids: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
    ) -> Vec<SlotState> {
        let now = self.cache.now();
        self.cache
            .with_db(|c| t::slot_state(c, &scope.0, ids, from, to, now, TTL_SECS))
            .unwrap_or_default()
    }

    /// What is on now and next on each channel at `at`.
    pub fn now_next(&self, scope: &Scope, ids: &[ChannelId], at: UtcMs) -> Vec<NowNext> {
        self.cache
            .with_db(|c| t::now_next(c, &scope.0, ids, at))
            .unwrap_or_default()
    }

    /// Guide payload bytes of the scope.
    pub fn scope_bytes(&self, scope: &Scope) -> u64 {
        self.cache
            .with_db(|c| t::scope_bytes(c, &scope.0))
            .unwrap_or(0)
    }

    /// Deletes everything of the scope (guide and entities) and voids its tickets.
    pub fn drop_scope(&self, scope: &Scope) {
        let mut gens = lock(&self.shared.generations);
        self.cache.drop_scope(scope);
        let next = gens.get(scope).copied().unwrap_or(0) + 1;
        gens.insert(scope.clone(), next);
    }
}
