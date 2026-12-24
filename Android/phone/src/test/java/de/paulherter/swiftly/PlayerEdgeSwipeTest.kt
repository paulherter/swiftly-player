package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The rules of the swipe at the picture's edges, with the numbers of `Sources/iOS/PlayerEdgeSwipe.swift`. */
class PlayerEdgeSwipeTest {
    private val width = 800f
    private val height = 480f

    @Test fun theZonesLieInsideTheSystemsEdge() {
        assertNull(EdgeSwipe.side(23f, width))
        assertEquals(EdgeSwipe.Side.Brightness, EdgeSwipe.side(24f, width))
        assertEquals(EdgeSwipe.Side.Brightness, EdgeSwipe.side(96f, width))
        assertNull(EdgeSwipe.side(97f, width))
        assertNull(EdgeSwipe.side(703f, width))
        assertEquals(EdgeSwipe.Side.Volume, EdgeSwipe.side(704f, width))
        assertEquals(EdgeSwipe.Side.Volume, EdgeSwipe.side(776f, width))
        assertNull(EdgeSwipe.side(777f, width))
    }

    @Test fun onlyAVerticalMoveInTheFreeBandTakesTheEdge() {
        assertEquals(EdgeSwipe.Side.Brightness, EdgeSwipe.picks(5f, -8f, 50f, 200f, width, height))
        assertNull("not steep enough", EdgeSwipe.picks(6f, -9f, 50f, 200f, width, height))
        assertNull("in the title row", EdgeSwipe.picks(0f, 20f, 50f, 110f, width, height))
        assertNull("over the timeline", EdgeSwipe.picks(0f, 20f, 50f, height - 170f, width, height))
        assertNull("middle of the picture", EdgeSwipe.picks(0f, 20f, 400f, 200f, width, height))
    }

    @Test fun theFreeHeightIsTheWholeRange() {
        assertEquals(200f, EdgeSwipe.span(height), 0f)
        assertEquals(1f, EdgeSwipe.span(100f), 0f)
        assertEquals(0.75f, EdgeSwipe.level(0.5f, -50f, height), 1e-6f)
        assertEquals(0.25f, EdgeSwipe.level(0.5f, 50f, height), 1e-6f)
        assertEquals(1f, EdgeSwipe.level(0.5f, -500f, height), 0f)
        assertEquals(0f, EdgeSwipe.level(0.5f, 500f, height), 0f)
    }
}
