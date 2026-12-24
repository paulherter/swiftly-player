package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyScrollPhysics
import kotlin.math.exp
import kotlin.math.pow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The lists' edge and run-out against `UIScrollView`. */
class ScrollPhysicsTest {
    @Test fun theBandGivesLessTheFurtherItIsPulled() {
        val first = SwiftlyScrollPhysics.shown(100f, 800f)
        val second = SwiftlyScrollPhysics.shown(200f, 800f) - first
        assertEquals((1f - 1f / (100f * 0.55f / 800f + 1f)) * 800f, first, 0.01f)
        assertTrue(second < first)
        assertTrue(SwiftlyScrollPhysics.shown(100_000f, 800f) < 800f)
    }

    @Test fun bothDirectionsAlike() =
        assertEquals(-SwiftlyScrollPhysics.shown(150f, 800f), SwiftlyScrollPhysics.shown(-150f, 800f), 0.001f)

    @Test fun aCaughtContentStaysUnderTheFinger() {
        for (travel in listOf(-300f, -20f, 0f, 20f, 300f)) {
            assertEquals(travel, SwiftlyScrollPhysics.travel(SwiftlyScrollPhysics.shown(travel, 800f), 800f), 0.1f)
        }
    }

    @Test fun theRunOutIsTheSystemsPerMillisecond() {
        val afterASecond = exp(-4.2f * SwiftlyScrollPhysics.frictionMultiplier)
        assertEquals(0.998f.pow(1000), afterASecond, 0.001f)
    }

    /** What is left after each millisecond, added up: a fling of 1000 px per second goes on for 499 px. */
    @Test fun theWayAFlingStillGoes() {
        assertEquals(499f, SwiftlyScrollPhysics.runOut(1000f), 0.1f)
        assertEquals(-499f, SwiftlyScrollPhysics.runOut(-1000f), 0.1f)
    }
}
