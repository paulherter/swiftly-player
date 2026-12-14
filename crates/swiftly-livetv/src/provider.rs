//! What every server family answers for Live TV: one trait, implemented over the existing
//! clients by `LiveSource` in `swiftly-vm`. The trait lives here, free of any transport, so the
//! state machines can run over a fake.

use std::future::Future;

use crate::guide_scope::GuideScope;
use crate::model::{
    ChannelId, CloseRef, CloseVia, EndFailure, FavOrigin, GuideFailure, HolderCandidate,
    LiveStreamHandle, Program, ProgramId, ServerFamily, TuneFailure, TuneRef, UtcMs,
};
use crate::provider_types::{Availability, ChannelPage};

/// Channels per page of the channel list.
pub const PAGE_SIZE: u32 = 75;

/// Which channels a page asks for: `limit` channels from index `start` of the server's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub start: u32,
    pub limit: u32,
}

impl Page {
    /// The page that starts at channel `start`, [`PAGE_SIZE`] channels long.
    #[must_use]
    pub fn from(start: u32) -> Self {
        Self {
            start,
            limit: PAGE_SIZE,
        }
    }
}

/// The ids one player owns for the length of a live session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionIds {
    /// A uuid per player (Plex sends it as `X-Plex-Session-Identifier`).
    pub session_id: String,
}

/// One server's Live TV, as the view models see it.
pub trait LiveTvProvider: Send + Sync {
    fn family(&self) -> ServerFamily;

    /// Whether a guide request covers one channel list (Jellyfin, Emby) or the whole lineup (Plex).
    fn guide_scope(&self) -> GuideScope;

    fn availability(&self) -> impl Future<Output = Result<Availability, GuideFailure>> + Send;

    fn channels(
        &self,
        page: Page,
    ) -> impl Future<Output = Result<ChannelPage, GuideFailure>> + Send;

    /// The programs of `channels` over `[from, to)`. An empty `channels` answers at once with
    /// nothing and sends no request. `generation` is the refresh generation the caller stamps on
    /// the answer.
    fn programs(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        generation: u64,
    ) -> impl Future<Output = Result<Vec<Program>, GuideFailure>> + Send;

    fn program_detail(
        &self,
        id: &ProgramId,
    ) -> impl Future<Output = Result<Program, GuideFailure>> + Send;

    /// What is on now across the channels (LT-21).
    fn on_now(&self, limit: u32)
    -> impl Future<Output = Result<Vec<Program>, GuideFailure>> + Send;

    /// Plex has no write-back and answers [`FavOrigin::Local`] without a request.
    fn set_favourite(
        &self,
        channel: &ChannelId,
        on: bool,
    ) -> impl Future<Output = Result<FavOrigin, GuideFailure>> + Send;

    fn open(
        &self,
        tune: &TuneRef,
        generation: u64,
        session: &SessionIds,
    ) -> impl Future<Output = Result<LiveStreamHandle, TuneFailure>> + Send;

    /// Switches the audio or subtitle track of an open stream: the same stream (same close reference, same
    /// tuner), a new stream address. Never opens or closes. A server that cannot do it without a new tune
    /// (Plex) answers [`TuneFailure::Stale`]; the caller then retunes.
    fn change_tracks(
        &self,
        _handle: &LiveStreamHandle,
        _audio: Option<i64>,
        _subtitle: Option<i64>,
    ) -> impl Future<Output = Result<LiveStreamHandle, TuneFailure>> + Send {
        async { Err(TuneFailure::Stale) }
    }

    /// Releases an opened stream, by the one release `via` names. Never fails: what the server
    /// said is not the caller's business. Idempotent: a handle that was closed before sends
    /// nothing, whatever `via` says (the server counts consumers and would let a second call end
    /// another viewer's stream).
    fn close(&self, close: &CloseRef, via: CloseVia) -> impl Future<Output = ()> + Send;

    /// The other viewers' live sessions that may hold the tuner (A14): never the signed-in
    /// user's own, never a movie, never one without a device. One candidate: the button ends it;
    /// several: the shell lists them; none: no button. Only an administrator's source asks the
    /// server; the default answers nothing.
    fn busy_candidates(&self) -> impl Future<Output = Vec<HolderCandidate>> + Send {
        async { Vec::new() }
    }

    /// Ends exactly the session `session_id` of [`Self::busy_candidates`] and nothing else.
    fn end_session(&self, session_id: &str) -> impl Future<Output = Result<(), EndFailure>> + Send {
        let _ = session_id;
        async { Err(EndFailure::NotOnThisServer) }
    }
}
