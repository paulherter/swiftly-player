package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When the picture stands back during an episode change, as `changeMotion` in `Sources/iOS/PlayerScreen.swift` decides it. */
class PlayerChangeTest {
    private val rest = PlayerChange()
    private val away = rest.next(switches = true, item = "a", pictureUp = true, covered = false)

    @Test fun theSwitchSendsThePictureBack() {
        assertTrue(away.back)
        assertEquals("a", away.from)
        assertEquals("stays while it switches", away, away.next(true, "b", false, false))
    }

    @Test fun theCardsOwnZoomDoesNot() = assertFalse(rest.next(true, "a", true, covered = true).back)

    @Test fun aNewEpisodeWaitsForItsFirstFrame() {
        val waits = away.next(false, "b", pictureUp = false, covered = false)
        assertTrue(waits.back)
        assertFalse(waits.next(false, "b", pictureUp = true, covered = false).back)
    }

    @Test fun onlyANewEpisodeComesInFromTheBlur() {
        val arrived = away.next(false, "b", pictureUp = true, covered = false)
        assertEquals(1, arrived.arrivals)
        assertEquals("a failed switch", 0, away.next(false, "a", pictureUp = true, covered = false).arrivals)
        assertEquals("the next one again", 2, arrived.next(true, "b", true, false).next(false, "c", true, false).arrivals)
    }

    @Test fun aFailedSwitchJustComesBack() = assertFalse(away.next(false, "a", pictureUp = true, covered = false).back)

    @Test fun withoutASwitchNothingMoves() = assertEquals(rest, rest.next(false, "a", true, false))
}
