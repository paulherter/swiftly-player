package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same cases as `HeaderRestTests.swift`: a short list scrolled 15 and stayed there, its title half behind the back button. */
class HeaderRestTest {
    private val travel = 56f

    @Test fun theTravelIsTheHeadersOwn() = assertEquals(travel, HeaderRest.Travel, 0f)

    @Test fun noScrollEndsWithTheTitleHalfBehindTheButton() {
        var target = 0.5f
        while (target < travel) {
            val rest = HeaderRest.offset(target, travel)
            assertTrue("$target rests at $rest", rest == 0f || rest == travel)
            target += 0.5f
        }
        assertEquals(0f, HeaderRest.offset(15f, travel), 0f)
        assertEquals(travel, HeaderRest.offset(40f, travel), 0f)
    }

    @Test fun theRestOfThePageScrollsFreely() {
        for (target in listOf(-30f, 0f, 56f, 57f, 900f)) assertEquals(target, HeaderRest.offset(target, travel), 0f)
    }

    @Test fun aPageThatScrollsALittleGetsRoomToScrollTheTitleAway() {
        val added = HeaderRest.room(15f, 0f, travel)
        assertEquals(41f, added, 0f)
        // Measured again with the room in it, the answer stays: no loop.
        assertEquals(added, HeaderRest.room(15f + added, added, travel), 0f)
    }

    @Test fun aPageThatFitsOrIsLongGetsNone() {
        assertEquals(0f, HeaderRest.room(-200f, 0f, travel), 0f)
        assertEquals(0f, HeaderRest.room(0.4f, 0f, travel), 0f)
        assertEquals(0f, HeaderRest.room(56f, 0f, travel), 0f)
        assertEquals(0f, HeaderRest.room(900f, 41f, travel), 0f)
        // The list got shorter while the room was there: it goes again.
        assertEquals(0f, HeaderRest.room(-159f, 41f, travel), 0f)
    }
}
