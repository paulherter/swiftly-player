package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.PlayerFailure
import de.paulherter.swiftly.rustcore.playerStartFailure
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlaybackException

/** What the player does after Media3 reports an error, in the order it tries things. */
internal enum class ErrorStep {
    /** Sound output refused with a bitstream mode: the same title with PCM only. */
    PcmOnly,
    /** The Dolby Vision decoder refused before any picture: the same title with its base layer (HDR10). */
    BaseLayer,
    /** The device's sound decoder failed: the same title, the FFmpeg extension takes the sound. */
    FfmpegSound,
    /** No decoder for the title here: the server converts it. */
    ServerConverts,
    /** No decoder problem, or nothing left to try: rebuild the stream or tell the viewer. */
    GiveUp,
}

/** What the title and the player already are when the error arrives. */
internal class ErrorFacts(
    val passthrough: String, val imageFree: Boolean, val dolbyVisionProfile: Int?, val baseLayerTried: Boolean,
    val ffmpegTried: Boolean, val ffmpegDecodes: Boolean, val converted: Boolean, val switching: Boolean,
)

/**
 * **The decoder chain** (#94: an AC-3 track in an MKV stayed silent and the menu stood on "Loading tracks…"): every step is tried once and
 * the next one takes over, so a title ends with sound, as a conversion by the server, or with a message, never silent.
 */
internal fun errorStep(e: PlayerEngine.ErrorKind?, f: ErrorFacts): ErrorStep = when {
    e == null -> ErrorStep.GiveUp
    e.soundOutput && f.passthrough != "off" -> ErrorStep.PcmOnly
    e.decoder && !f.imageFree && !f.baseLayerTried && f.dolbyVisionProfile != null && f.dolbyVisionProfile != 5 && f.dolbyVisionProfile != 10 ->
        ErrorStep.BaseLayer
    e.audio && e.decoder && !f.ffmpegTried && !f.switching && f.ffmpegDecodes -> ErrorStep.FfmpegSound
    e.decoder && !f.converted && !f.switching -> ErrorStep.ServerConverts
    else -> ErrorStep.GiveUp
}

/** What a Media3 error is about. A sound renderer is told by its format (`ExoPlaybackException.rendererFormat`). */
@UnstableApi
internal fun errorKindOf(error: PlaybackException): PlayerEngine.ErrorKind {
    val failed = (error as? ExoPlaybackException)?.takeIf { it.type == ExoPlaybackException.TYPE_RENDERER }?.rendererFormat
    val audioMime = failed?.sampleMimeType?.takeIf { MimeTypes.isAudio(it) }
    if (failed != null) AppLog.writeOut("[Media3] Fehler im Renderer ${failed.sampleMimeType} ${failed.channelCount} Kanäle")
    return PlayerEngine.ErrorKind(error.errorCodeName,
        soundOutput = error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_INIT_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_WRITE_FAILED,
        decoder = error.errorCode == PlaybackException.ERROR_CODE_DECODER_INIT_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED ||
            error.errorCode == PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES ||
            error.errorCode == PlaybackException.ERROR_CODE_DECODING_FAILED,
        audio = audioMime != null, audioMime = audioMime)
}

/** What "Erneut versuchen" does differently from the start that failed. */
internal enum class RetryPath {
    /** The stream never came or broke off: the same way again. */
    Same,
    /** FFmpeg takes the sound. */
    FfmpegSound,
    /** The device's software decoder takes the picture. */
    SoftwarePicture,
    /** Everything was tried: back to the device's own choice. */
    Device,
}

/**
 * **The same file on the same way only fails the same way.** Each press takes the next one. [reached]: the player had read the title's tracks;
 * without them the server or the connection failed and no decoder is to blame.
 */
internal fun retryPath(e: PlayerEngine.ErrorKind?, reached: Boolean, soundTried: Boolean, soundPossible: Boolean, pictureTried: Boolean): RetryPath = when {
    !reached || e?.name?.startsWith("ERROR_CODE_IO") == true -> RetryPath.Same
    !soundTried && soundPossible && !pictureRefused(e) -> RetryPath.FfmpegSound
    !pictureTried && e?.audio != true -> RetryPath.SoftwarePicture
    else -> RetryPath.Device
}

/** Live TV: the device's sound decoder failed, so the channel is prepared once more with FFmpeg for the sound (a film's [ErrorStep.FfmpegSound]). */
internal fun liveSoundRetry(e: PlayerEngine.ErrorKind, tried: Boolean, decodes: (String?) -> Boolean): Boolean =
    e.audio && e.decoder && !tried && decodes(e.audioMime)

/**
 * The words of a player's error page. [refused]: the device cannot decode the picture and the server gave no conversion. That is said as it is, on
 * the start's page and on the one over the last picture; "Prüf die Verbindung" would send the viewer the wrong way.
 */
internal fun playerFailureWords(words: PlayerFailure, refused: Boolean): PlayerFailure =
    if (!refused) words else words.copy(header = playerStartFailure().header, text = "Dieses Videoformat wird auf diesem Gerät nicht unterstützt.")

/** Whether this error says that the device cannot decode the picture (never a sound, never the connection). */
internal fun pictureRefused(e: PlayerEngine.ErrorKind?): Boolean = e != null && e.decoder && !e.audio

/** How long the loader stands at least after "Erneut versuchen" before the error page may come back. */
internal const val RETRY_LOADER_MS = 800L

/** What is left of [RETRY_LOADER_MS] for a start tried again at [pressed]. */
internal fun retryLoaderLeft(pressed: Long, now: Long): Long = (RETRY_LOADER_MS - (now - pressed)).coerceAtLeast(0)
