package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The tablet's sidebar has its Downloads row while downloads are switched on and the account may load; the phone's bar keeps its own rule. */
class SidebarDownloadsTest {
    @Test fun theRowStandsBetweenLiveTvAndRequests() {
        assertEquals(listOf(Region.Start, Region.Movies, Region.Series, Region.LiveTv, Region.Downloads, Region.Requests),
            sidebarRows(liveOn = true, downloads = true, requests = true))
        assertEquals(listOf(Region.Start, Region.Movies, Region.Series, Region.Downloads), sidebarRows(liveOn = false, downloads = true, requests = false))
    }

    @Test fun withoutDownloadsThereIsNoRow() {
        assertEquals(listOf(Region.Start, Region.Movies, Region.Series, Region.LiveTv, Region.Requests),
            sidebarRows(liveOn = true, downloads = false, requests = true))
    }

    @Test fun onAWideWindowLiveTvTakesNothingAway() {
        assertTrue(downloadsHasEntry(wide = true, switchedOn = true, mayLoad = true, liveOn = true))
        assertTrue(downloadsHasEntry(wide = true, switchedOn = true, mayLoad = true, liveOn = false))
    }

    @Test fun onAWideWindowTheRightCounts() {
        assertFalse(downloadsHasEntry(wide = true, switchedOn = true, mayLoad = false, liveOn = false))
        assertFalse(downloadsHasEntry(wide = true, switchedOn = false, mayLoad = false, liveOn = false))
    }

    @Test fun thePhoneKeepsItsRule() {
        assertTrue(downloadsHasEntry(wide = false, switchedOn = true, mayLoad = false, liveOn = false))
        assertFalse(downloadsHasEntry(wide = false, switchedOn = true, mayLoad = true, liveOn = true))
        assertFalse(downloadsHasEntry(wide = false, switchedOn = false, mayLoad = false, liveOn = false))
    }
}
