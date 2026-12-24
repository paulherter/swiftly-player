package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 22.12.: about nine seconds of pause, Play, and the player said "Verbindung unterbrochen" and rebuilt a healthy stream. The watch
 * went on counting through the pause: a picture that was missing for a moment before it counted as missing for nine seconds after it.
 *
 * The rule is the core's (`stream_watch.rs`: 6 s of standstill, 2 s right after a network change, none within 4 s of new bytes),
 * written out here because a unit test on the computer has no core library.
 */
class StreamStandstillTest {
    private fun advice(standstill: Double, networkChange: Double, jump: Double, bytes: Double): String = when {
        standstill < (if (networkChange in 0.0..90.0) 2.0 else 6.0) -> "nochNicht"
        jump < 20 -> "sprungLaeuft"
        bytes < 4 -> "pufferWaechst"
        else -> "neuVerbinden"
    }

    private var networkChangedAt: Long? = null
    private val watch = StreamStandstill(
        advice = { stands, bytes, now -> advice(stands, networkChangedAt?.let { (now - it) / 1000.0 } ?: -1.0, 999.0, bytes) },
        picturesStand = { before, now -> before > 0 && before == now },
        reconnect = "neuVerbinden",
    ).also { it.newStream(0) }

    /** Plays from [from] to [until] (ms) in steps of the player's tick; the clock and the pictures run on, the buffer is full. */
    private fun plays(from: Long, until: Long, media: Long = from, pictures: (Long) -> Long = { it / 40 }) {
        var now = from
        while (now <= until) { assertNull("at $now ms", watch.look(now, media + now - from, BYTES, pictures(now)).reason); now += 500 }
    }

    @Test fun aPauseIsNoMissingPicture() {
        plays(1_000, 20_000)
        // One look without a new picture, then the viewer pauses: no look runs before he plays on.
        assertNull(watch.look(20_500, 20_500, BYTES, 20_000L / 40).reason)
        watch.rest(20_600)
        watch.rest(29_600)
        // The clock moves before the first new picture is out: that is the ordinary way back from a pause.
        assertNull(watch.look(29_700, 20_700, BYTES, 20_000L / 40).reason)
        assertNull(watch.look(30_200, 21_200, BYTES, 20_000L / 40 + 6).reason)
    }

    @Test fun aPauseIsNoStandingClock() {
        plays(1_000, 20_000)
        assertNull(watch.look(20_500, 20_000, BYTES, 500).reason)
        watch.rest(20_600)
        watch.rest(29_600)
        assertNull(watch.look(29_700, 20_000, BYTES, 500).reason)
    }

    @Test fun rightAfterANetworkChangeThePauseDoesNotCountAsABufferThatStoppedGrowing() {
        networkChangedAt = 10_000
        plays(1_000, 20_000)
        watch.rest(20_600)
        watch.rest(29_600)
        // Two seconds until the clock runs again after the pause.
        for (now in listOf(29_700L, 30_700L, 31_800L)) assertNull("at $now ms", watch.look(now, 20_000, BYTES, 500).reason)
    }

    @Test fun aClockThatStandsWhilePlayingIsStillADrop() {
        plays(1_000, 20_000)
        val reasons = (20_500L..28_000L step 500).mapNotNull { watch.look(it, 20_000, BYTES, 500).reason }
        assertEquals("Bild steht seit 6 s", reasons.first())
    }

    @Test fun aClockThatStandsAfterThePauseIsStillADrop() {
        plays(1_000, 20_000)
        watch.rest(20_600)
        watch.rest(29_600)
        val first = (29_700L..50_000L step 500).first { watch.look(it, 20_000, BYTES, 500).reason != null }
        assertTrue("found after ${first - 29_700} ms", first - 29_700 in 6_000L..6_500L)
    }

    @Test fun aPictureThatStandsWhileTheClockRunsIsStillADrop() {
        plays(1_000, 20_000)
        val reasons = (20_500L..30_000L step 500).mapNotNull { watch.look(it, it, BYTES, 500).reason }
        assertEquals("kein neues Bild seit 6 s, Uhr laeuft weiter", reasons.first())
    }

    @Test fun newBytesKeepTheStreamAlive() {
        plays(1_000, 20_000)
        for (now in 20_500L..40_000L step 500) assertNull(watch.look(now, 20_000, BYTES + now, 500).reason)
    }

    private companion object { const val BYTES = 1_000_000L }
}
