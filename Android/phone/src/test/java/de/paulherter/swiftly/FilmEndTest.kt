package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Round 6, cell 13: at the end of a film Play did nothing (Media3 stood in STATE_ENDED) and after a step back the time froze,
 * because the end had already closed the core's session. iOS keeps the session to the close and starts over on Play.
 */
class FilmEndTest {
    @Test fun playAtTheEndStartsTheFilmOver() {
        assertEquals(0.0, FilmEnd.playFrom(fileEnded = true)!!, 0.0)
    }

    @Test fun playBeforeTheEndPlaysOn() {
        assertNull(FilmEnd.playFrom(fileEnded = false))
    }

    @Test fun theEndStandsOnceAndOnlyWithoutANextEpisode() {
        assertTrue(FilmEnd.standsAtEnd(fileEnded = true, hasNext = false, shown = false, keptOpen = false))
        assertFalse(FilmEnd.standsAtEnd(fileEnded = true, hasNext = false, shown = true, keptOpen = false))
        assertFalse(FilmEnd.standsAtEnd(fileEnded = true, hasNext = true, shown = false, keptOpen = false))
        // An open menu waits: the core closes the player, or the controls come up, once it is gone.
        assertFalse(FilmEnd.standsAtEnd(fileEnded = true, hasNext = false, shown = false, keptOpen = true))
        assertFalse(FilmEnd.standsAtEnd(fileEnded = false, hasNext = false, shown = false, keptOpen = false))
    }

    @Test fun playingAgainEndsTheEnd() {
        // A step back from the end plays on by itself before the tick has shown the end.
        assertTrue(FilmEnd.playingClears(fileEnded = true, shown = false))
        assertTrue(FilmEnd.playingClears(fileEnded = true, shown = true))
        assertFalse(FilmEnd.playingClears(fileEnded = false, shown = false))
    }
}
