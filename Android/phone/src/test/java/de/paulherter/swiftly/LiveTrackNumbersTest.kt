package de.paulherter.swiftly

import androidx.media3.common.MimeTypes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A channel's menu shows the server's tracks: the core needs Media3's tracks under numbers of their own and in the server's spelling. */
class LiveTrackNumbersTest {
    @Test fun codecsComeInTheServersSpelling() {
        val expected = mapOf(
            MimeTypes.AUDIO_AC3 to "ac3", MimeTypes.AUDIO_E_AC3_JOC to "eac3", MimeTypes.AUDIO_AAC to "aac",
            MimeTypes.AUDIO_DTS_HD to "dts", MimeTypes.APPLICATION_DVBSUBS to "dvbsub", MimeTypes.TEXT_VTT to "webvtt",
            MimeTypes.APPLICATION_CEA608 to "eia_608")
        for ((mime, codec) in expected) assertEquals(mime, codec, liveTrackCodec(mime, null))
    }

    @Test fun anUncertainCodecIsLeftOpen() {
        assertEquals("", liveTrackCodec(MimeTypes.AUDIO_MPEG, null))
        assertEquals("", liveTrackCodec(MimeTypes.AUDIO_MPEG_L2, null))
        assertEquals("", liveTrackCodec(null, null))
    }

    @Test fun subtitlesTurnedIntoCuesKeepTheirFormat() {
        assertEquals("dvbsub", liveTrackCodec(MimeTypes.APPLICATION_MEDIA3_CUES, MimeTypes.APPLICATION_DVBSUBS))
    }

    /** Neither player counts a channel's tracks from 0: such a number could be another track's number on the server. */
    @Test fun phoneAndTvNumberFromTheBase() {
        val dir = java.io.File("src/main/java/de/paulherter/swiftly")
        val phone = java.io.File(dir, "Media3EngineHost.kt").readText()
        assertTrue(phone.contains("(LIVE_TRACK_BASE + position)"))
        assertTrue(phone.contains("serverIndex - LIVE_TRACK_BASE.toInt()"))
        val tv = java.io.File(dir, "tv/TvLiveEngine.kt").readText()
        assertTrue(tv.contains("var next = LIVE_TRACK_BASE"))
        assertFalse(tv.contains("var next = 0L"))
    }
}
