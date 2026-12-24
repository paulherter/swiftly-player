package de.paulherter.swiftly.design

import android.os.Looper
import de.paulherter.swiftly.design.parts.ColdStartStage
import de.paulherter.swiftly.design.parts.LaunchEntrance
import de.paulherter.swiftly.design.parts.LaunchGroundImage
import de.paulherter.swiftly.design.parts.LaunchTiming
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.Duration

/** The cold start's timeline and its one state machine, as in Sources/Shared/LaunchEntrance.swift. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LaunchEntranceTest {
    private fun idle(ms: Long) = shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms))

    @Test fun rowsStartOneAfterAnother() {
        assertEquals(listOf(0.0, 0.0, 0.07, 0.12, 0.17), (0..4).map { Math.round(LaunchTiming.rowDelay(it) * 1000) / 1000.0 })
    }

    @Test fun anEventThatDoesNotFitChangesNothing() {
        val chosen = ColdStartStage.Entering.after(ColdStartStage.Event.Chose)
        assertEquals(ColdStartStage.Leaving, chosen)
        assertEquals(ColdStartStage.Leaving, chosen.after(ColdStartStage.Event.Entered))
        assertEquals(ColdStartStage.Leaving, chosen.after(ColdStartStage.Event.Chose))
        assertFalse(chosen.takesChoice)
        assertEquals(ColdStartStage.Gone, chosen.after(ColdStartStage.Event.Gone))
    }

    @Test fun theFlightBringsHeaderTabsAndRowsInTheirOrder() {
        LaunchEntrance.begin()
        assertTrue(LaunchEntrance.hold && LaunchEntrance.entering && LaunchEntrance.profileHeld)
        LaunchEntrance.playStart()
        idle(250)
        assertFalse(LaunchEntrance.headerIn)
        idle(20)
        assertTrue(LaunchEntrance.headerIn)
        assertFalse(LaunchEntrance.tabsIn)
        idle(30)
        assertTrue(LaunchEntrance.tabsIn)
        assertTrue(LaunchEntrance.hold)
        idle(40)
        assertFalse(LaunchEntrance.hold)
        // The profile picture belongs to the flying circle until that hands over.
        assertTrue(LaunchEntrance.profileHeld)
        LaunchEntrance.handOver()
        assertFalse(LaunchEntrance.profileHeld)
        idle(2100)
        assertFalse(LaunchEntrance.entering)
    }

    @Test fun aWayOutWithoutAFlightFreesEverything() {
        LaunchEntrance.begin()
        LaunchEntrance.ensureReleased()
        idle(60)
        assertFalse(LaunchEntrance.hold || LaunchEntrance.profileHeld)
        assertTrue(LaunchEntrance.headerIn && LaunchEntrance.tabsIn)
        idle(2100)
        assertFalse(LaunchEntrance.entering)
    }

    @Test fun startIsNeverHeldForGood() {
        LaunchEntrance.begin()
        idle(10_100)
        assertFalse(LaunchEntrance.hold || LaunchEntrance.profileHeld)
        idle(2100)
        assertFalse(LaunchEntrance.entering)
    }

    @Test fun theBlurKeepsAnEvenPictureAndSpreadsASpot() {
        val even = IntArray(12 * 12) { 0xFF336699.toInt() }
        assertArrayEquals(even, LaunchGroundImage.blur(even, 12, 12, 2f))
        val spot = IntArray(12 * 12) { 0xFF000000.toInt() }.also { it[6 * 12 + 6] = 0xFFFFFFFF.toInt() }
        val soft = LaunchGroundImage.blur(spot, 12, 12, 1f)
        val centre = soft[6 * 12 + 6] and 0xFF
        val beside = soft[6 * 12 + 7] and 0xFF
        assertTrue(centre in 1..80 && beside in 1 until centre)
    }
}
