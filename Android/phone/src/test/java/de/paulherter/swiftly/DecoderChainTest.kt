package de.paulherter.swiftly

import org.junit.Assert.assertEquals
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
}
