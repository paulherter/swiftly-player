package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.WinterSnowField
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Kotlin snow field lands on the generator's reference flakes, so Android, Apple and the desktop show the same snow. */
class SnowFieldTest {
    @Test
    fun landsOnTheReferenceProbes() {
        for (p in SnowRecipe.probes) {
            val i = p[0].toInt()
            val at = WinterSnowField.position(i, p[1], p[2].toFloat())
            assertEquals("flake $i at ${p[1]} s, ${p[2]} wide (x)", p[3], at.x.toDouble(), 0.01)
            assertEquals("flake $i at ${p[1]} s, ${p[2]} wide (y)", p[4], at.y.toDouble(), 0.01)
            assertEquals(p[5], WinterSnowField.flake(i).size.toDouble(), 0.001)
        }
    }

    /** Wider pages get more flakes, but slower than the width: a TV is calmer than a phone. */
    @Test
    fun countsFollowTheWidthCurve() {
        for ((w, dots, crystals) in SnowRecipe.countProbes) {
            assertEquals("dots at $w", dots, WinterSnowField.count(w))
            assertEquals("crystals at $w", crystals, WinterSnowField.flakes(w).count { it >= WinterSnowField.CRYSTAL })
        }
    }

    @Test
    fun aPausedClockHoldsAndTheFirstFrameAfterItOnlyTakesTheTime() {
        WinterSnowField.frame(1_000_000_000L, first = true)
        val held = WinterSnowField.clock
        WinterSnowField.frame(9_000_000_000L, first = true)
        assertEquals(held, WinterSnowField.clock, 0.0)
        WinterSnowField.frame(9_008_000_000L, first = false)
        assertTrue(WinterSnowField.clock - held in 0.0079..0.0081)
    }
}
