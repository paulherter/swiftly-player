package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules of the swipe across the picture, with the numbers of `Sources/iOS/PlayerRelativeSeek.swift`. */
class PlayerRelativeSeekTest {
    private val width = 800f

    @Test fun theSpanGrowsWithTheTitleBetweenItsEnds() {
        assertEquals(90.0, RelativeSeek.span(0.0), 0.0)
        assertEquals(90.0, RelativeSeek.span(600.0), 0.0)
        assertEquals(150.0, RelativeSeek.span(1_500.0), 1e-9)
        assertEquals(600.0, RelativeSeek.span(6_000.0), 1e-9)
        assertEquals(600.0, RelativeSeek.span(20_000.0), 0.0)
    }

    @Test fun onlyAClearlyHorizontalMoveSeeks() {
        assertTrue(RelativeSeek.engages(12f, 5f, 400f, width))
        assertTrue(RelativeSeek.engages(-12f, 0f, 400f, width))
        assertFalse("too short", RelativeSeek.engages(11.9f, 0f, 400f, width))
        assertFalse("twice as wide as high is not enough", RelativeSeek.engages(20f, 10f, 400f, width))
        assertFalse("vertical", RelativeSeek.engages(5f, 40f, 400f, width))
    }

    @Test fun theScreenEdgesBelongToTheSystem() {
        assertFalse(RelativeSeek.engages(40f, 0f, 23.9f, width))
        assertTrue(RelativeSeek.engages(40f, 0f, 24f, width))
        assertTrue(RelativeSeek.engages(-40f, 0f, width - 24f, width))
        assertFalse(RelativeSeek.engages(-40f, 0f, width - 23.9f, width))
        assertFalse(RelativeSeek.engages(40f, 0f, 0f, 0f))
    }

    @Test fun theTargetFollowsTheFingerAndStaysInTheTitle() {
        assertEquals(1_300.0, RelativeSeek.target(1_000.0, 400f, width, 6_000.0), 1e-6)
        assertEquals(700.0, RelativeSeek.target(1_000.0, -400f, width, 6_000.0), 1e-6)
        assertEquals(0.0, RelativeSeek.target(100.0, -800f, width, 6_000.0), 0.0)
        assertEquals(6_000.0, RelativeSeek.target(5_900.0, 800f, width, 6_000.0), 0.0)
        assertEquals(10.0, RelativeSeek.target(10.0, 400f, 0f, 6_000.0), 0.0)
    }

    @Test fun onlyALongVerticalSwipeChangesTheChannel() {
        assertEquals(false, zapSwipe(0f, -61f))
        assertEquals(true, zapSwipe(0f, 61f))
        assertEquals("60 is not more than 60", null, zapSwipe(0f, 60f))
        assertEquals("too slanted", null, zapSwipe(60f, 90f))
        assertEquals(true, zapSwipe(59f, 90f))
    }

    @Test fun theBandKeepsClearOfTitleAndTimeline() {
        assertFalse(playerSwipeBand(110f, 360f))
        assertTrue(playerSwipeBand(111f, 360f))
        assertTrue(playerSwipeBand(189f, 360f))
        assertFalse(playerSwipeBand(190f, 360f))
    }
}
