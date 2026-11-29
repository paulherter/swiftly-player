package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** u9b-4: a player rebuilt after process death loads the title at its position and waits for the viewer. */
class RestoredPlayerTest {
    @Test fun aRestoredRequestStartsPausedAndKeepsPositionAndSource() {
        val w = restoredPlayRequest("e1", 120.5, "s2")
        assertEquals(PlayRequest("e1", 120.5, "s2", restored = true), w)
        assertTrue(startsPaused(w))
    }

    @Test fun anOffsetUnderASecondMeansFromTheBeginning() {
        assertEquals(null, restoredPlayRequest("e1", 0.5, "").since)
    }

    @Test fun everyOtherRequestPlaysAtOnce() {
        assertFalse(startsPaused(PlayRequest("e1", 10.0)))
    }
}
