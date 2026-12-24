package de.paulherter.swiftly.support

import org.junit.Assert.assertEquals
import org.junit.Test

/** The hearts behind the thanks, `RisingHearts` in SupportGrowSheet.swift: 4.6 s a round, 0.9 at a fifth of the way, gone at its end. */
class RisingHeartTest {
    @Test fun aHeartWaitsUnseenUntilItsTurn() = assertEquals(RisingHeart(0f, 0f), RisingHeart.at(1f, 1.2f))

    @Test fun itIsClearestAfterAFifthAndGoneAtTheTop() {
        assertEquals(0.9f, RisingHeart.at(0.92f, 0f).alpha, 0.001f)
        val top = RisingHeart.at(4.599f, 0f)
        assertEquals(0f, top.alpha, 0.001f)
        assertEquals(1f, top.rise, 0.001f)
    }

    @Test fun afterOneRoundItStartsAgain() = assertEquals(RisingHeart.at(0.5f, 0f).rise, RisingHeart.at(5.1f, 0f).rise, 0.001f)
}
