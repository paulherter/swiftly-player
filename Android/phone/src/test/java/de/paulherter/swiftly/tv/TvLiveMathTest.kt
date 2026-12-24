package de.paulherter.swiftly.tv

import androidx.media3.common.Player
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TvLiveMathTest {
    @Test fun theGuideCountsTheMinutesItDraws() {
        // 1920 - 80 edge - 240 column, 10 points a minute.
        assertEquals(160, LiveGuideMath.viewportMinutes(1920, 80, 240, 10))
        assertEquals(160, LiveGuideMath.viewport)
    }

    @Test fun aPageKeepsOneStepInSight() {
        assertEquals(120, LiveGuideMath.pageStep(LiveGuideMath.viewport))
        assertEquals(30, LiveGuideMath.pageStep(40))
    }

    @Test fun aProgrammePastTheRightEdgeComesIntoView() {
        // Starts at minute 170 with 0..160 on screen: one step brings it in. With the old 310 minutes the view stayed put.
        assertEquals(30, LiveGuideMath.reveal(170, 200, 0, LiveGuideMath.viewport))
        assertEquals(30, LiveGuideMath.reveal(160, 200, 0, LiveGuideMath.viewport))
    }

    @Test fun aProgrammePartlyInViewLeavesTheViewWhereItIs() {
        assertEquals(60, LiveGuideMath.reveal(0, 90, 60, 160))
        assertEquals(60, LiveGuideMath.reveal(200, 400, 60, 160))
    }

    @Test fun aProgrammeLeftOfTheViewBringsItsEndBack() {
        assertEquals(60, LiveGuideMath.reveal(30, 90, 120, 160))
        assertEquals(0, LiveGuideMath.reveal(0, 0, 60, 160))
    }

    @Test fun theNowLineLeavesWithTheView() {
        assertTrue(LiveGuideMath.nowInView(160, 0, 160))
        assertFalse(LiveGuideMath.nowInView(161, 0, 160))
        assertFalse(LiveGuideMath.nowInView(59, 60, 160))
    }

    @Test fun aClickActsWhenItIsLetGo() {
        val p = LivePress()
        assertFalse(p.down(0, 0, false))
        assertFalse(p.down(1, 100, false))
        assertTrue(p.up())
        assertFalse(p.up())
    }

    @Test fun aHeldPressOpensTheMenuOnceAndItsReleaseDoesNothing() {
        val p = LivePress()
        p.down(0, 0, false)
        assertFalse(p.down(1, 499, false))
        assertTrue(p.down(2, 500, false))
        assertFalse(p.down(3, 550, true))
        assertFalse(p.up())
        p.down(0, 0, false)
        assertTrue(p.down(1, 400, true))
    }

    @Test fun aPressThatBeganElsewhereIsNotAClickHere() {
        val p = LivePress()
        assertFalse(p.down(4, 900, true))
        assertFalse(p.up())
    }

    @Test fun theScreenStaysAwakeOnlyWhileTheChannelRuns() {
        assertTrue(liveKeepsAwake(true, Player.STATE_READY))
        assertTrue(liveKeepsAwake(true, Player.STATE_BUFFERING))
        assertFalse(liveKeepsAwake(false, Player.STATE_READY))
        assertFalse(liveKeepsAwake(true, Player.STATE_IDLE))
        assertFalse(liveKeepsAwake(true, Player.STATE_ENDED))
    }
}
