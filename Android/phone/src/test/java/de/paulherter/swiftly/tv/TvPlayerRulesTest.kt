package de.paulherter.swiftly.tv

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TvPlayerRulesTest {
    @Test fun aHoldRightAfterTheFirstPictureDoesNotSeek() {
        assertFalse(TvPlayerRules.holdMaySeek(1_000, null))
        assertFalse(TvPlayerRules.holdMaySeek(1_000, 2_000))
        assertFalse(TvPlayerRules.holdMaySeek(3_500, 2_000))
        assertTrue(TvPlayerRules.holdMaySeek(3_501, 2_000))
    }

    @Test fun theBarStandsUpUnderTheFocusToo() {
        assertEquals(3, TvPlayerRules.pieceRaised(seeks = false, focused = true) { 3 })
        assertEquals(3, TvPlayerRules.pieceRaised(seeks = true, focused = false) { 3 })
        assertEquals(-1, TvPlayerRules.pieceRaised(seeks = false, focused = false) { 3 })
    }

    @Test fun theTimesAreTheAppleTvs() {
        assertEquals(8000L, TvPlayerRules.CONTROLS_STAY_MS)
        assertEquals(4000L, TvPlayerRules.HINT_MS)
    }
}
