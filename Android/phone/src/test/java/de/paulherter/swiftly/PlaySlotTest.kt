package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** F-614: "Play" pressed while the player before still fades opens exactly one new player. */
class PlaySlotTest {
    private fun film(id: String = "m1") = PlayRequest(id, null)
    /** A slot whose [first] request is on screen. */
    private fun playing(first: PlayRequest) = PlaySlot().apply { play.value = first; assertTrue(handOver(first)) }

    @Test fun theEndOfAPlayerTakesItsOwnRequestAway() {
        val a = film()
        val slot = playing(a).apply { playing(a, PlayRequest("m1", 12.0)) }
        slot.closed(a)
        assertNull(slot.play.value); assertNull(slot.handedOver); assertNull(slot.point)
        assertFalse("nothing opens without a new press", slot.handOver(slot.play.value))
    }

    @Test fun aPressDuringTheFadeSurvivesAlsoForTheSameTitle() {
        for (id in listOf("m2", "m1")) {
            val a = film(); val b = film(id)
            val slot = playing(a)
            slot.play.value = b
            assertSame("the press counts, equal or not", b, slot.play.value)
            // Taken before the old player is gone, or after: one player either way.
            slot.closed(a)
            assertSame(b, slot.play.value)
            assertTrue(slot.handOver(slot.play.value))
            assertFalse(slot.handOver(slot.play.value))
        }
    }

    @Test fun aRequestTakenBeforeTheOldPlayerIsGoneStaysTaken() {
        val a = film(); val b = film()
        val slot = playing(a)
        slot.play.value = b
        assertTrue(slot.handOver(b))
        slot.playing(b, PlayRequest("m1", 3.0))
        slot.closed(a)
        assertSame(b, slot.play.value)
        assertEquals(3.0, slot.point?.since)
        assertFalse("no second player", slot.handOver(slot.play.value))
    }

    @Test fun aNewRequestDoesNotStartWithTheOldPosition() {
        val a = film(); val b = film("m2")
        val slot = playing(a).apply { playing(a, PlayRequest("m1", 90.0)) }
        slot.play.value = b
        slot.playing(a, PlayRequest("m1", 91.0))
        slot.handOver(b)
        assertNull(slot.point)
        slot.playing(a, PlayRequest("m1", 92.0))
        assertNull(slot.point)
    }

    @Test fun aRequestNobodyTookGoesWithTheAccount() {
        val a = film()
        val slot = playing(a)
        slot.dropWaiting()
        assertSame("the open player ends its own way", a, slot.play.value)
        slot.play.value = film()
        slot.dropWaiting()
        slot.closed(a)
        assertNull(slot.play.value)
    }

    @Test fun aChannelsPlayerLeavesAFilmAskedForMeanwhile() {
        val slot = PlaySlot(); val b = film()
        slot.play.value = b
        slot.closed(null)
        assertSame(b, slot.play.value)
        assertTrue(slot.handOver(b))
    }

    @Test fun anEffectRestartsForAnEqualRequest() {
        val a = film()
        assertEquals(ByIdentity(a), ByIdentity(a))
        assertNotEquals(ByIdentity(a), ByIdentity(film()))
    }

    @Test fun onlyItsOwnMediaSessionEndsWithAPlayer() {
        assertTrue(endsMediaSession("a", "a"))
        assertTrue(endsMediaSession(null, "a"))
        assertFalse(endsMediaSession("b", "a"))
    }
}
