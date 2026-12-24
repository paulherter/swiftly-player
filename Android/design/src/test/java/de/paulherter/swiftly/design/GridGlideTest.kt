package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyGridGlideRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The way of a letter jump through the library grid. */
class GridGlideTest {
    @Test fun downAndUpFromTheMiddleOfALine() {
        assertEquals(3 * 200f - 50f + 20f, SwiftlyGridGlideRules.way(from = 2, scrolled = 50, to = 5, clear = 20, pitch = 200f), 0.001f)
        assertEquals(-2 * 200f - 50f, SwiftlyGridGlideRules.way(from = 2, scrolled = 50, to = 0, clear = 0, pitch = 200f), 0.001f)
    }

    @Test fun aNearLetterIsShownWhole() = assertEquals(0, SwiftlyGridGlideRules.skipped(1500f, 200f, 800f))

    @Test fun aFarLetterShowsTwoScreensOfItsWay() {
        for (way in listOf(20_050f, -20_050f)) {
            val left = way - SwiftlyGridGlideRules.skipped(way, 200f, 800f) * 200f
            assertTrue(left * way > 0f)
            assertTrue(kotlin.math.abs(left) in 1600f..1800f)
        }
    }
}
