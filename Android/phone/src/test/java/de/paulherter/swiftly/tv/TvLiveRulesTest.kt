package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.LiveFailure
import de.paulherter.swiftly.rustcore.LiveGuideState
import de.paulherter.swiftly.rustcore.LivePhase
import de.paulherter.swiftly.rustcore.LiveSeek
import de.paulherter.swiftly.rustcore.LiveTuneFailure
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TvLiveRulesTest {
    @Test fun rowsStayWhileTheGuideLoads() {
        assertEquals(LiveGuideShows.Grid, liveGuideShows(LiveGuideState.Loading, hasRows = true))
        assertEquals(LiveGuideShows.Loading, liveGuideShows(LiveGuideState.Loading, hasRows = false))
        assertEquals(LiveGuideShows.Loading, liveGuideShows(LiveGuideState.Idle, hasRows = true))
        assertEquals(LiveGuideShows.Loading, liveGuideShows(LiveGuideState.Cached(true, 0L), hasRows = false))
        assertEquals(LiveGuideShows.Grid, liveGuideShows(LiveGuideState.Cached(false, 0L), hasRows = false))
    }

    @Test fun aFailedFirstLoadSaysSo() {
        assertEquals(LiveGuideShows.Failed(LiveFailure.SERVER), liveGuideShows(LiveGuideState.NeverUpdated(LiveFailure.SERVER), hasRows = false))
        assertEquals(LiveGuideShows.Failed(LiveFailure.SERVER), liveGuideShows(LiveGuideState.Stale(0L, LiveFailure.SERVER), hasRows = false))
        assertEquals(LiveGuideShows.Failed(null), liveGuideShows(LiveGuideState.Offline(false, 0L), hasRows = false))
        assertEquals(LiveGuideShows.Grid, liveGuideShows(LiveGuideState.Stale(0L, LiveFailure.SERVER), hasRows = true))
        assertEquals(LiveGuideShows.Grid, liveGuideShows(LiveGuideState.Offline(true, 0L), hasRows = true))
    }

    @Test fun whatHoldsOrWillHoldAStreamIsHeldOverHome() {
        assertEquals("a", liveHeldChannel(LivePhase.Playing("a", LiveSeek.None)))
        assertEquals("a", liveHeldChannel(LivePhase.Opening("a")))
        assertNull(liveHeldChannel(LivePhase.Idle))
        assertNull(liveHeldChannel(LivePhase.Closing))
    }

    @Test fun theReturnTunesOnceAndOnlyUnderItsOwnPlayer() {
        assertEquals("a", liveRejoins("a", playerOpen = true, phase = LivePhase.Idle))
        // The close is still on its way: the core opens only after it.
        assertEquals("a", liveRejoins("a", playerOpen = true, phase = LivePhase.Closing))
        // A number typed on the error card just before Home.
        assertEquals("a", liveRejoins("a", playerOpen = true, phase = LivePhase.Failed("b", LiveTuneFailure.Timeout)))
        assertNull(liveRejoins("a", playerOpen = false, phase = LivePhase.Idle))
        assertNull(liveRejoins("a", playerOpen = true, phase = LivePhase.Opening("b")))
        assertNull(liveRejoins(null, playerOpen = true, phase = LivePhase.Idle))
    }
}
