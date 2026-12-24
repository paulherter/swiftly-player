package de.paulherter.swiftly

import de.paulherter.swiftly.design.parts.SwiftlyTabTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The end of a page: the last line above the tab bar's veil, and the end of a sign-in form above its button. */
class PageEndTest {
    /** Gesture bar (24), three buttons (48) and none; with and without the mini player on the bar. */
    @Test fun theLastLineEndsAboveTheVeil() {
        for (navigation in listOf(0f, 24f, 48f)) for (mini in listOf(0f, 56f)) {
            val room = SwiftlyTabTheme.scrollRoom(navigation, mini)
            assertTrue(room >= SwiftlyTabTheme.veilReach)
            assertTrue(room >= SwiftlyTabTheme.stripHeight + navigation + mini)
        }
        assertEquals(207f, SwiftlyTabTheme.scrollRoom(24f), 0f)
    }

    @Test fun aFormMovesUpByWhatIsMissingAndNeverPastItsFirstField() {
        assertEquals(40, formTravel(missing = 40, firstField = 210))
        assertEquals(210, formTravel(missing = 500, firstField = 210))
        assertEquals(0, formTravel(missing = 0, firstField = 210))
        assertEquals(0, formTravel(missing = 500, firstField = null))
        assertEquals(0, formTravel(missing = Int.MAX_VALUE, firstField = 210))
    }
}
