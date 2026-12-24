package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** F-349: "Merken" right after a page opened, before the server has said whether the title is on the list. */
class WatchlistMarkTest {
    @Test fun aPressBeforeTheAnswerDoesNothing() {
        assertNull(watchlistPress(watchlistMark(present = false, seed = false, answered = false, marked = false)))
        // The stored copy says "not on the list", and may be wrong.
        assertNull(watchlistPress(watchlistMark(present = true, seed = true, answered = false, marked = false)))
        assertNull(watchlistMark(present = true, seed = true, answered = false, marked = true))
    }

    @Test fun theAnswerIsSwitched() {
        assertEquals(false, watchlistPress(watchlistMark(present = true, seed = false, answered = true, marked = true)))
        assertEquals(true, watchlistPress(watchlistMark(present = true, seed = false, answered = true, marked = false)))
        // Seen earlier in this session: a real answer of the server.
        assertEquals(false, watchlistPress(watchlistMark(present = true, seed = false, answered = false, marked = true)))
    }

    @Test fun aFailedLoadFallsBackToTheStoredCopy() {
        assertEquals(false, watchlistPress(watchlistMark(present = true, seed = true, answered = true, marked = true)))
        assertNull("nothing known at all", watchlistMark(present = false, seed = false, answered = true, marked = false))
    }
}
