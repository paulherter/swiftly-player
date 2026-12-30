package de.paulherter.swiftly

import android.content.Context
import android.media.AudioFormat
import android.os.Looper
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.audio.ChannelMixingAudioProcessor
import androidx.media3.common.audio.ChannelMixingMatrix
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ForwardingRenderer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.audio.AudioCapabilities
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.video.MediaCodecVideoRenderer
import androidx.media3.exoplayer.text.TextOutput
import java.nio.ByteBuffer

/**
 * **Audio delay for Media3** (VLC had `audioDelay`). A positive delay plays the sound later: silence is inserted
 * once when the value grows, and the first samples are dropped when it shrinks. Works on decoded sound only;
 * a passthrough track (the receiver decodes) cannot be delayed, the delay then stays without effect.
 */
@UnstableApi
class DelayAudioProcessor : BaseAudioProcessor() {
    /** Wanted delay in milliseconds, read on the audio thread. */
    @Volatile var wantedMs: Int = 0
    private var appliedFrames = 0L
    private var bytesPerFrame = 0
    private var rate = 0

    override fun onConfigure(inputAudioFormat: AudioProcessor.AudioFormat): AudioProcessor.AudioFormat {
        bytesPerFrame = inputAudioFormat.bytesPerFrame
        rate = inputAudioFormat.sampleRate
        appliedFrames = 0
        return inputAudioFormat
    }

    override fun isActive(): Boolean = super.isActive()

    override fun onFlush() { appliedFrames = 0 }

    override fun queueInput(inputBuffer: ByteBuffer) {
        // Media3 also calls with an empty buffer (start and end of the stream). `replaceOutputBuffer(0)` then hands
        // back the very same shared empty buffer, and `put(inputBuffer)` into itself throws: every title failed
        // before its first picture. Nothing to move, nothing to count.
        if (!inputBuffer.hasRemaining()) return
        val target = wantedMs.toLong() * rate / 1000
        val diff = target - appliedFrames
        appliedFrames = target
        if (diff > 0) {
            val silence = replaceOutputBuffer((diff * bytesPerFrame + inputBuffer.remaining()).toInt())
            silence.put(ByteArray((diff * bytesPerFrame).toInt()))
            silence.put(inputBuffer)
            silence.flip()
        } else {
            if (diff < 0) inputBuffer.position(minOf(inputBuffer.limit().toLong(), inputBuffer.position() - diff * bytesPerFrame).toInt())
            val out = replaceOutputBuffer(inputBuffer.remaining())
            out.put(inputBuffer)
            out.flip()
        }
    }
}

/** Renderer that sees the clock `delayUs` late: text and picture subtitles appear that much later (negative: earlier). */
@UnstableApi
class ShiftedRenderer(delegate: Renderer, private val delayUs: () -> Long) : ForwardingRenderer(delegate) {
    override fun render(positionUs: Long, elapsedRealtimeUs: Long) {
        super.render(positionUs - delayUs(), elapsedRealtimeUs)
    }
}

/** Can the bundled FFmpeg audio extension decode this sound format? False in a build without its libraries. */
@UnstableApi
internal fun ffmpegAudioDecodes(mime: String?): Boolean =
    mime != null && runCatching { androidx.media3.decoder.ffmpeg.FfmpegLibrary.supportsFormat(mime) }.getOrDefault(false)

/**
 * **Sound formats the device's own decoder gave up on.** Kept over a restart until the app or the system is updated ([keep]): then the
 * device's decoder gets a new chance. Some phones offer a Dolby decoder that breaks on the
 * first E-AC-3 frames with Atmos; the next title then starts with FFmpeg at once instead of failing first. Atmos (`eac3-joc`) and plain
 * E-AC-3 count as one: a Matroska file does not say which it is, and Media3 falls back from the one decoder to the other.
 */
internal class SoundFailures {
    private val mimes = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    private var store: android.content.SharedPreferences? = null
    private var stamp = ""

    /** Reads what an earlier run learned; [now] names this app and system version, another one forgets it all. */
    fun keep(prefs: android.content.SharedPreferences, now: String) {
        store = prefs; stamp = now
        if (prefs.getString("stamp", null) == now) mimes += prefs.getStringSet("mimes", null).orEmpty()
        else prefs.edit().clear().apply()
    }

    private fun key(mime: String) = if (mime == MimeTypes.AUDIO_E_AC3_JOC) MimeTypes.AUDIO_E_AC3 else mime
    fun note(mime: String?) {
        if (mime != null && mimes.add(key(mime))) store?.edit()?.putString("stamp", stamp)?.putStringSet("mimes", mimes.toSet())?.apply()
    }
    fun knows(mime: String?): Boolean = mime != null && key(mime) in mimes
}

/** One for films and Live TV alike. */
internal val deviceSoundFailures = SoundFailures()

/**
 * The device's decoders, except for a sound FFmpeg decodes while [ffmpegFirst] says so or after the device [failed] on it: with none offered Media3 gives that track to
 * the extension. The capability check runs again on every prepare, so the player is not rebuilt.
 */
@UnstableApi
internal fun soundSelector(ffmpegFirst: () -> Boolean, decodes: (String) -> Boolean = ::ffmpegAudioDecodes,
                           device: MediaCodecSelector = MediaCodecSelector.DEFAULT,
                           failed: SoundFailures = deviceSoundFailures) = MediaCodecSelector { mime, secure, tunneling ->
    if (MimeTypes.isAudio(mime) && (ffmpegFirst() || failed.knows(mime)) && decodes(mime)) emptyList() else device.getDecoderInfos(mime, secure, tunneling)
}

/**
 * **The decoder starts on the surface it will show on (F-421).** The film is prepared while the player's window is still being laid
 * out, so there is no surface yet; Media3 then opens the decoder on an invisible placeholder and moves it over a moment later. That
 * move is what decoders get wrong (the picture stays black while the film runs). So until the first surface was there the decoder
 * waits for it. Afterwards everything is Media3's own again: in the background the decoder lives on the placeholder.
 */
@UnstableApi
internal class ScreenFirstVideoRenderer(builder: MediaCodecVideoRenderer.Builder) : MediaCodecVideoRenderer(builder) {
    private var hadScreen = false

    override fun handleMessage(messageType: Int, message: Any?) {
        if (messageType == Renderer.MSG_SET_VIDEO_OUTPUT && message is android.view.Surface) hadScreen = true
        super.handleMessage(messageType, message)
    }

    override fun shouldUsePlaceholderSurface(codecInfo: androidx.media3.exoplayer.mediacodec.MediaCodecInfo) =
        hadScreen && super.shouldUsePlaceholderSurface(codecInfo)

    /** The same for Android 15's decoders without a surface. */
    override fun shouldUseDetachedSurface(codecInfo: androidx.media3.exoplayer.mediacodec.MediaCodecInfo) =
        hadScreen && super.shouldUseDetachedSurface(codecInfo)
}

/**
 * Media3's standard renderers with our audio delay in the sink and the subtitle delay in the text renderer. **Every player built on it
 * (film, Live TV) decodes sound the device cannot (AC-3, E-AC-3, DTS) with the FFmpeg extension** (#94).
 */
@UnstableApi
class SwiftlyRenderersFactory(context: Context, val audioDelay: DelayAudioProcessor, private val passthrough: String,
                              /** `mehrkanalTon` off: decoded sound goes out as stereo (bitstream passthrough is not touched). */
                              private val stereoDownmix: Boolean = false)
    : DefaultRenderersFactory(context) {
    @Volatile var subtitleDelayMs: Int = 0

    init {
        setExtensionRendererMode(EXTENSION_RENDERER_MODE_ON)
        setEnableDecoderFallback(true)
    }

    /**
     * Sound output. `auto`: what the output reports (Media3's default). `off`: PCM only (the FFmpeg decoders or the
     * device decode, nothing goes to the receiver as a bitstream). `ac3`: AC-3 and E-AC-3 only. `all`: AC-3, E-AC-3,
     * DTS, DTS-HD and TrueHD are offered whether the probe finds them or not (the manual switch of the wiki list).
     */
    private fun capabilities(): AudioCapabilities? {
        val pcm = AudioFormat.ENCODING_PCM_16BIT
        return when (passthrough) {
            "off" -> AudioCapabilities(intArrayOf(pcm), 8)
            "ac3" -> AudioCapabilities(intArrayOf(pcm, AudioFormat.ENCODING_AC3, AudioFormat.ENCODING_E_AC3), 8)
            "all" -> AudioCapabilities(intArrayOf(pcm, AudioFormat.ENCODING_AC3, AudioFormat.ENCODING_E_AC3, AudioFormat.ENCODING_E_AC3_JOC,
                AudioFormat.ENCODING_DTS, AudioFormat.ENCODING_DTS_HD, AudioFormat.ENCODING_DOLBY_TRUEHD), 8)
            else -> null
        }
    }

    /** Media3's own video renderer, except that it opens its decoder on the screen's surface: see [ScreenFirstVideoRenderer]. */
    override fun buildVideoRenderers(context: Context, extensionRendererMode: Int, mediaCodecSelector: MediaCodecSelector, enableDecoderFallback: Boolean,
                                     eventHandler: android.os.Handler, eventListener: androidx.media3.exoplayer.video.VideoRendererEventListener,
                                     allowedVideoJoiningTimeMs: Long, out: ArrayList<Renderer>) {
        super.buildVideoRenderers(context, extensionRendererMode, mediaCodecSelector, enableDecoderFallback, eventHandler, eventListener, allowedVideoJoiningTimeMs, out)
        val at = out.indexOfFirst { it is MediaCodecVideoRenderer }
        if (at >= 0) out[at] = ScreenFirstVideoRenderer(MediaCodecVideoRenderer.Builder(context)
            .setCodecAdapterFactory(codecAdapterFactory)
            .setMediaCodecSelector(mediaCodecSelector)
            .setAllowedJoiningTimeMs(allowedVideoJoiningTimeMs)
            .setEnableDecoderFallback(enableDecoderFallback)
            .setEventHandler(eventHandler)
            .setEventListener(eventListener)
            .setMaxDroppedFramesToNotify(MAX_DROPPED_VIDEO_FRAME_COUNT_TO_NOTIFY))
    }

    override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioOutputPlaybackParams: Boolean): AudioSink =
        DefaultAudioSink.Builder(context)
            .setEnableFloatOutput(enableFloatOutput)
            .setEnableAudioTrackPlaybackParams(enableAudioOutputPlaybackParams)
            .setAudioProcessors(if (stereoDownmix) arrayOf(audioDelay, stereoMixer()) else arrayOf(audioDelay))
            .also { b -> capabilities()?.let { b.setAudioCapabilities(it) } }
            .build()

    private fun stereoMixer() = ChannelMixingAudioProcessor().also { mixer ->
        for (n in 1..8) mixer.putChannelMixingMatrix(stereoMatrix(n))
    }

    override fun buildTextRenderers(context: Context, output: TextOutput, outputLooper: Looper, extensionRendererMode: Int,
                                    out: ArrayList<Renderer>) {
        val own = ArrayList<Renderer>()
        super.buildTextRenderers(context, output, outputLooper, extensionRendererMode, own)
        own.mapTo(out) { ShiftedRenderer(it) { subtitleDelayMs * 1000L } }
    }
}

/**
 * One (left, right) pair per PCM input, in Android AudioFormat's canonical channel mask order.
 * Media3 1.9.4's constant-gain factory rejects 6→2. Its constant-power factory routes the
 * centre to the left only, so specify the pairs explicitly. Encoded passthrough bypasses this.
 */
@UnstableApi
internal fun stereoMatrix(channels: Int): ChannelMixingMatrix {
    val g = 0.7071f // −3 dB for centre and a single surround pair
    val pairs = when (channels) {
        1, 2 -> return ChannelMixingMatrix.createForConstantGain(channels, 2)
        3 -> floatArrayOf(1f, 0f, 0f, 1f, g, g)
        4 -> floatArrayOf(1f, 0f, 0f, 1f, g, 0f, 0f, g) // quad, no centre
        5 -> floatArrayOf(1f, 0f, 0f, 1f, g, g, g, 0f, 0f, g)
        // FL, FR, centre, LFE, back left/right. 6.1 adds back centre, 7.1 adds side left/right.
        // Split the surround contribution across the back and side pairs in 7.1.
        6 -> floatArrayOf(1f, 0f, 0f, 1f, g, g, .5f, .5f, g, 0f, 0f, g)
        7 -> floatArrayOf(1f, 0f, 0f, 1f, g, g, .5f, .5f, g, 0f, 0f, g, .5f, .5f)
        8 -> floatArrayOf(1f, 0f, 0f, 1f, g, g, .5f, .5f, .5f, 0f, 0f, .5f, .5f, 0f, 0f, .5f)
        else -> error("Unsupported PCM channel count: $channels")
    }
    return ChannelMixingMatrix(channels, 2, pairs)
}
