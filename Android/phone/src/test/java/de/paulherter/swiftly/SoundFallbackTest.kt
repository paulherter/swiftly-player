package de.paulherter.swiftly

import android.os.Handler
import android.os.Looper
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.mediacodec.MediaCodecInfo
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.metadata.MetadataOutput
import androidx.media3.exoplayer.text.TextOutput
import androidx.media3.exoplayer.video.VideoRendererEventListener
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** #94: sound the device cannot decode is decoded by the FFmpeg extension, in a film and in Live TV. */
@UnstableApi
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SoundFallbackTest {
    @Test fun everyPlayerBuiltOnTheFactoryHasTheFfmpegSoundRenderer() {
        // As Live TV builds it: nothing switched on by the caller.
        val factory = SwiftlyRenderersFactory(RuntimeEnvironment.getApplication(), DelayAudioProcessor(), "auto")
        val names = factory.createRenderers(Handler(Looper.getMainLooper()), object : VideoRendererEventListener {}, object : AudioRendererEventListener {},
            TextOutput { }, MetadataOutput { }).map { it.name }
        val device = names.indexOf("MediaCodecAudioRenderer")
        val ffmpeg = names.indexOf("FfmpegAudioRenderer")
        assertTrue("$names", device >= 0)
        assertTrue("the device decodes first, FFmpeg after it: $names", ffmpeg > device)
    }

    private val device = MediaCodecSelector { mime, _, _ -> listOf(MediaCodecInfo.newInstance("device", mime, mime, null, false, true, false, false, false)) }

    @Test fun afterAFailureOnlySoundFfmpegDecodesIsTakenFromTheDevice() {
        var ffmpegFirst = false
        val s = soundSelector({ ffmpegFirst }, { it == MimeTypes.AUDIO_AC3 }, device, SoundFailures())
        assertEquals(1, s.getDecoderInfos(MimeTypes.AUDIO_AC3, false, false).size)
        ffmpegFirst = true
        assertEquals(0, s.getDecoderInfos(MimeTypes.AUDIO_AC3, false, false).size)
        assertEquals(1, s.getDecoderInfos(MimeTypes.AUDIO_AAC, false, false).size)
        assertEquals(1, s.getDecoderInfos(MimeTypes.VIDEO_H264, false, false).size)
    }

    /** A phone whose Dolby decoder breaks on Atmos: the next title starts with FFmpeg at once, every other sound stays with the device. */
    @Test fun aFormatTheDeviceFailedOnGoesToFfmpegForTheRestOfTheRun() {
        val failed = SoundFailures()
        val s = soundSelector({ false }, { it != MimeTypes.AUDIO_AAC }, device, failed)
        failed.note(null)
        assertEquals(1, s.getDecoderInfos(MimeTypes.AUDIO_E_AC3, false, false).size)
        failed.note(MimeTypes.AUDIO_E_AC3)
        assertEquals(0, s.getDecoderInfos(MimeTypes.AUDIO_E_AC3, false, false).size)
        assertEquals(0, s.getDecoderInfos(MimeTypes.AUDIO_E_AC3_JOC, false, false).size)
        assertEquals(1, s.getDecoderInfos(MimeTypes.AUDIO_AC3, false, false).size)
        failed.note(MimeTypes.AUDIO_AAC)
        assertEquals("without FFmpeg for it the device keeps the sound", 1, s.getDecoderInfos(MimeTypes.AUDIO_AAC, false, false).size)
    }

    /** The next start of the app knows it already; an update of the app or the system gives the device's decoder a new chance. */
    @Test fun whatFailedIsKnownAfterARestartUntilAnUpdate() {
        val prefs = RuntimeEnvironment.getApplication().getSharedPreferences("sound-test", android.content.Context.MODE_PRIVATE)
        SoundFailures().apply { keep(prefs, "56/A"); note(MimeTypes.AUDIO_E_AC3_JOC) }
        val restarted = SoundFailures().apply { keep(prefs, "56/A") }
        assertTrue(restarted.knows(MimeTypes.AUDIO_E_AC3))
        assertFalse(restarted.knows(MimeTypes.AUDIO_AC3))
        assertFalse(SoundFailures().apply { keep(prefs, "56/B") }.knows(MimeTypes.AUDIO_E_AC3))
        assertFalse("the old entry is gone for good", SoundFailures().apply { keep(prefs, "56/A") }.knows(MimeTypes.AUDIO_E_AC3))
    }

    @Test fun aChannelIsPreparedOnceMoreOnlyForAFailedSoundDecoder() {
        val sound = PlayerEngine.ErrorKind("DECODER_INIT_FAILED", soundOutput = false, decoder = true, audio = true, audioMime = MimeTypes.AUDIO_AC3)
        val picture = PlayerEngine.ErrorKind("DECODER_INIT_FAILED", soundOutput = false, decoder = true)
        val network = PlayerEngine.ErrorKind("IO_NETWORK", soundOutput = false, decoder = false)
        assertTrue(liveSoundRetry(sound, tried = false) { true })
        assertFalse(liveSoundRetry(sound, tried = true) { true })
        assertFalse(liveSoundRetry(sound, tried = false) { false })
        assertFalse(liveSoundRetry(picture, tried = false) { true })
        assertFalse(liveSoundRetry(network, tried = false) { true })
    }
}
