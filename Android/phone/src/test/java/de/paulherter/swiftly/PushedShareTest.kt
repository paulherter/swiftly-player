package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** The page under the back gesture follows the finger one to one, from either edge, and only outwards. */
class PushedShareTest {
    @Test fun theFingersWayIsThePagesWay() {
        assertEquals(0f, pushedShare(10f, 10f, fromRight = false, width = 1000, progress = 0.4f), 0f)
        assertEquals(0.5f, pushedShare(10f, 510f, fromRight = false, width = 1000, progress = 0.4f), 1e-6f)
        assertEquals(0.5f, pushedShare(990f, 490f, fromRight = true, width = 1000, progress = 0.4f), 1e-6f)
    }
    @Test fun itNeverLeavesTheOtherWay() {
        assertEquals(0f, pushedShare(200f, 50f, fromRight = false, width = 1000, progress = 0.4f), 0f)
        assertEquals(1f, pushedShare(0f, 1500f, fromRight = false, width = 1000, progress = 0.4f), 0f)
    }
    @Test fun withoutAFingerTheSystemsProgressCounts() =
        assertEquals(0.4f, pushedShare(Float.NaN, Float.NaN, fromRight = false, width = 1000, progress = 0.4f), 0f)
}
