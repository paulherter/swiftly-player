package de.paulherter.swiftly.tv

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the Seerr page offers "Anmelden", and what a season row says at its right end (tvOS `SeerrConnectView.ready`, `seasonRow`). */
class TvSeerrRulesTest {
    @Test fun noButtonWithoutAName() {
        assertFalse(seerrSignInReady(false, "", " ", false, ""))
        assertTrue(seerrSignInReady(false, "", "paula", false, ""))
    }

    @Test fun plexHasNoNameToAskFor() = assertTrue(seerrSignInReady(false, "", null, false, ""))

    @Test fun theAddressAndThePasswordWhereTheyAreNeeded() {
        assertFalse(seerrSignInReady(true, "", "paula", false, ""))
        assertFalse(seerrSignInReady(false, "", "paula", true, ""))
        assertTrue(seerrSignInReady(true, "seerr.example.de", "paula", true, "x"))
    }

    @Test fun aSeasonSaysItsEpisodesElseItsState() {
        assertEquals("10 Folgen", seerrSeasonRight("10 Folgen", false, "Da", "Ist da"))
        assertEquals("Da", seerrSeasonRight(null, false, "Da", "Ist da"))
        assertEquals("Ist da", seerrSeasonRight(null, false, "", "Ist da"))
        assertEquals(null, seerrSeasonRight(null, true, "Da", "Ist da"))
    }
}
