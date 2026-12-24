package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The frame rate measured from the first frames of a file whose header names none (`rateOfSteps`). */
class FrameMeterTest {
    /** `n` frame times at `fps`, in microseconds, rounded to whole milliseconds like a Matroska timecode. */
    private fun stamps(fps: Double, n: Int = 48, millis: Boolean = true): LongArray =
        LongArray(n) { i -> (i * 1_000_000.0 / fps).let { if (millis) Math.round(it / 1000.0) * 1000 else Math.round(it) } }

    @Test fun sixtyInMilliseconds() = assertEquals(60.0, rateOfSteps(stamps(60.0))!!, 0.1)
    @Test fun filmRatesInMilliseconds() {
        // A millisecond clock cannot tell 24 from 23.976 (or 60 from 59.94): either snap is right for a display match.
        assertEquals(24.0, rateOfSteps(stamps(23.976))!!, 0.05)
        assertEquals(24.0, rateOfSteps(stamps(24.0))!!, 0.05)
        assertEquals(25.0, rateOfSteps(stamps(25.0))!!, 0.0)
        assertEquals(30.0, rateOfSteps(stamps(29.97))!!, 0.05)
        assertEquals(60.0, rateOfSteps(stamps(59.94))!!, 0.1)
    }
    @Test fun exactMicrosecondTimes() = assertEquals(24.0, rateOfSteps(stamps(24.0, millis = false))!!, 0.0)
    @Test fun exactMicrosecondFilmRate() = assertEquals(23.976, rateOfSteps(stamps(23.976, millis = false))!!, 0.0)
    @Test fun aDroppedFrameDoesNotMoveTheRate() {
        val s = stamps(24.0)
        for (i in 20 until s.size) s[i] += 41_667 // one frame never shown: one double step
        assertEquals(24.0, rateOfSteps(s)!!, 0.05)
    }
    @Test fun anUnusualRateStaysAMeasurement() = assertEquals(37.5, rateOfSteps(stamps(37.5, millis = false))!!, 0.001)
    @Test fun tooFewFramesGiveNothing() = assertNull(rateOfSteps(stamps(24.0, n = 8)))
}
