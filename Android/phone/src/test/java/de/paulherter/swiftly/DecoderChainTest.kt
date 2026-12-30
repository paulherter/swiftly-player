package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.PlayerFailure
import de.paulherter.swiftly.rustcore.playerStartFailure
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The order in which the player tries things when a decoder fails (#94: silent AC-3 in an MKV). */
class DecoderChainTest {
    private val sound = PlayerEngine.ErrorKind("DECODING_FAILED", soundOutput = false, decoder = true, audio = true, audioMime = "audio/ac3")
    private val picture = PlayerEngine.ErrorKind("DECODER_INIT_FAILED", soundOutput = false, decoder = true)
    private val output = PlayerEngine.ErrorKind("AUDIO_TRACK_INIT_FAILED", soundOutput = true, decoder = false)
    private val network = PlayerEngine.ErrorKind("IO_NETWORK", soundOutput = false, decoder = false)

    private fun step(e: PlayerEngine.ErrorKind?, passthrough: String = "off", imageFree: Boolean = true, dv: Int? = null, base: Boolean = false,
                     ffmpeg: Boolean = false, decodes: Boolean = true, converted: Boolean = false, switching: Boolean = false) =
        errorStep(e, ErrorFacts(passthrough, imageFree, dv, base, ffmpeg, decodes, converted, switching))

    @Test fun aFailingSoundDecoderGoesToFfmpegThenToTheServerThenGivesUp() {
        assertEquals(ErrorStep.FfmpegSound, step(sound))
        assertEquals(ErrorStep.ServerConverts, step(sound, ffmpeg = true))
        assertEquals(ErrorStep.GiveUp, step(sound, ffmpeg = true, converted = true))
    }

    @Test fun aBuildWithoutFfmpegAsksTheServerAtOnce() = assertEquals(ErrorStep.ServerConverts, step(sound, decodes = false))

    @Test fun aRefusedBitstreamPlaysAsPcmOnce() {
        assertEquals(ErrorStep.PcmOnly, step(output, passthrough = "auto"))
        assertEquals(ErrorStep.GiveUp, step(output, passthrough = "off"))
    }

    @Test fun dolbyVisionFallsBackToItsBaseLayerOnlyWhereThereIsOne() {
        assertEquals(ErrorStep.BaseLayer, step(picture, imageFree = false, dv = 8))
        assertEquals(ErrorStep.ServerConverts, step(picture, imageFree = false, dv = 8, base = true))
        for (profile in listOf(5, 10)) assertEquals(ErrorStep.ServerConverts, step(picture, imageFree = false, dv = profile))
    }

    @Test fun aLostConnectionIsNoDecoderProblem() {
        assertEquals(ErrorStep.GiveUp, step(network))
        assertEquals(ErrorStep.GiveUp, step(null))
    }

    @Test fun nothingStartsWhileAnotherSwitchRuns() = assertEquals(ErrorStep.GiveUp, step(sound, switching = true))

    /** A picture this device cannot decode and the server does not convert: both pages say that, none of them blames the connection. */
    @Test fun aRefusedPictureIsNamedOnBothErrorPages() {
        val words = PlayerFailure("Verbindung unterbrochen", "Prüf die Verbindung und versuch es noch einmal.", "Erneut versuchen", "Schließen")
        assertEquals(words, playerFailureWords(words, refused = false))
        val said = playerFailureWords(words, refused = true)
        assertEquals(playerStartFailure().header, said.header)
        assertEquals("Dieses Videoformat wird auf diesem Gerät nicht unterstützt.", said.text)
        assertEquals(listOf(words.primary, words.quiet), listOf(said.primary, said.quiet))
    }

    /** A conversion that loses its connection is told as that, one the device refuses too stays a format. */
    @Test fun onlyARefusedPictureIsTheFormat() {
        assertTrue(pictureRefused(picture))
        assertFalse(pictureRefused(sound))
        assertFalse(pictureRefused(network))
        assertFalse(pictureRefused(null))
    }

    /** "Erneut versuchen" never repeats the way that just failed, unless the stream itself did not come. */
    @Test fun aRetryTakesAnotherWay() {
        fun path(e: PlayerEngine.ErrorKind?, reached: Boolean = true, sound: Boolean = false, possible: Boolean = true, picture: Boolean = false) =
            retryPath(e, reached, sound, possible, picture)
        assertEquals(RetryPath.FfmpegSound, path(sound))
        assertEquals(RetryPath.Device, path(sound, sound = true))
        assertEquals(RetryPath.FfmpegSound, path(null))
        assertEquals(RetryPath.SoftwarePicture, path(null, sound = true))
        assertEquals(RetryPath.SoftwarePicture, path(null, possible = false))
        assertEquals(RetryPath.Device, path(null, sound = true, picture = true))
        assertEquals(RetryPath.SoftwarePicture, path(picture))
        assertEquals(RetryPath.Same, path(null, reached = false))
        assertEquals(RetryPath.Same, path(PlayerEngine.ErrorKind("ERROR_CODE_IO_NETWORK_CONNECTION_FAILED", soundOutput = false, decoder = false)))
    }

    /** "Erneut versuchen" that is refused at once still shows the loader first. */
    @Test fun aRetryRefusedAtOnceShowsTheLoaderFirst() {
        assertEquals(RETRY_LOADER_MS - 60, retryLoaderLeft(1_000, 1_060))
        assertEquals(0L, retryLoaderLeft(1_000, 1_000 + RETRY_LOADER_MS))
        assertEquals(0L, retryLoaderLeft(1_000, 60_000))
    }
}
