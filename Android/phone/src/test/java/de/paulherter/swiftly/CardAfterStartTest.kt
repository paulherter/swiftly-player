package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.PlayerStartVeil
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The next episode did not load: its preview stood over the whole picture for good, and "Das startet nicht" behind it was never seen. */
class CardAfterStartTest {
    private val card = CardsSwitch(CardsEpisode("e2", "Two", "S1 · F2", null), beginning = 0)

    @Test fun aStartThatFailedTakesTheCardAway() = assertTrue(cardAfterStart(card, PlayerStartVeil.FAILED)!!.failed)

    @Test fun whileItOpensTheCardStays() = assertEquals(card, cardAfterStart(card, PlayerStartVeil.OPENING))

    @Test fun withoutACardNothingComes() = assertNull(cardAfterStart(null, PlayerStartVeil.FAILED))
}
