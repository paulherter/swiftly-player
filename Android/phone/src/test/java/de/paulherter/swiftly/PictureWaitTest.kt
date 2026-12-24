package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * F-283: after a jump the stream brought nothing, the clock ran on, and the player tried again for ever or went to the next episode.
 * The rule is the core's (`stream_wait.rs`: 30 s without a picture, no new bytes within 4 s), written out here because a unit test on
 * the computer has no core library.
 */
class PictureWaitTest {
    private val wait = PictureWait { without, data -> without >= 30.0 && (data == null || data >= 4.0) }.also { it.newTitle() }
    private var pictures = 0L

    /** A second of pictures at each look, one look a second. */
    private fun plays(from: Long, until: Long) {
        for (s in from..until) { pictures += 24; assertFalse(wait.look(s * 1000, pictures, s * 1000, false)) }
    }

    @Test fun aRunningClockWithoutAPictureIsGivenUpAfterThirtySeconds() {
        plays(1, 10)
        wait.restart(10_000, jump = true)
        for (s in 11L..39) { assertFalse("$s", wait.look(s * 1000, pictures, 10_000, false)); assertFalse(wait.counts(s * 1000)) }
        assertTrue(wait.look(40_000, pictures, 10_000, false))
        assertTrue(wait.jumpOpen)
    }

    @Test fun aNewConnectionDoesNotStartTheWaitAnew() {
        plays(1, 10)
        for (s in 11L..39) { if (s % 8 == 0L) wait.newStream(); assertFalse("$s", wait.look(s * 1000, 0, 0, false)) }
        assertTrue(wait.look(40_000, 0, 0, false))
    }

    /** The engine counts on over its connections: neither the old pictures nor the old bytes are news of the new one. */
    @Test fun countersThatOutliveTheConnectionAreNoPictureAndNoData() {
        plays(1, 10)
        for (s in 11L..39) { if (s % 5 == 0L) wait.newStream(); assertFalse("$s", wait.look(s * 1000, pictures, 10_000, false)) }
        assertTrue(wait.look(40_000, pictures, 10_000, false))
    }

    /** Pictures shown between the last look and the jump are not the jump's. */
    @Test fun thePicturesJustBeforeAJumpDoNotEndItsWait() {
        plays(1, 10)
        wait.restart(10_200, jump = true)
        pictures += 3
        assertFalse(wait.look(10_250, pictures, 10_000, false))
        assertTrue(wait.jumpOpen)
        assertFalse(wait.counts(10_300))
    }

    @Test fun aSlowStreamThatStillDeliversIsWaitedFor() {
        plays(1, 10)
        for (s in 11L..60) assertFalse("$s", wait.look(s * 1000, pictures, s * 1000, false))
        for (s in 61L..63) assertFalse("$s", wait.look(s * 1000, pictures, 60_000, false))
        assertTrue(wait.look(64_000, pictures, 60_000, false))
    }

    @Test fun aPauseIsNoMissingPicture() {
        plays(1, 10)
        assertFalse(wait.look(11_000, pictures, 11_000, false))
        wait.rest()
        assertTrue(wait.counts(90_000))
        assertFalse(wait.look(90_000, pictures, 11_000, false))
        assertEquals(0L, wait.missing(90_000))
    }

    @Test fun thePictureAfterAJumpEndsTheWait() {
        plays(1, 10)
        wait.restart(10_000, jump = true)
        assertFalse(wait.counts(10_100))
        plays(11, 12)
        assertFalse(wait.jumpOpen)
        assertTrue(wait.counts(12_500))
    }

    @Test fun aTitleWithoutAnyPictureNeverMissesOne() {
        for (s in 1L..90) assertFalse(wait.look(s * 1000, 0, 1, false))
        assertTrue(wait.counts(90_000))
    }

    @Test fun soundThatOutlastsTheVideoTrackIsPlayedToItsEnd() {
        plays(1, 10)
        for (s in 11L..90) { assertFalse("$s", wait.look(s * 1000, pictures, 10_000, true)); assertTrue(wait.counts(s * 1000)) }
        // The very last moment: nothing lies ahead any more.
        assertFalse(wait.look(90_250, pictures, 10_000, false))
        assertTrue(wait.counts(90_250))
    }
}
