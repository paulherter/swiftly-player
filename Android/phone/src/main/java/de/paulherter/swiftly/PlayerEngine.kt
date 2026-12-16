package de.paulherter.swiftly

import android.content.Context
import android.hardware.display.DisplayManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.Display
import android.view.Gravity
import android.view.SurfaceView
import androidx.compose.ui.graphics.asImageBitmap
import android.view.View
import android.widget.FrameLayout
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.mediacodec.MediaCodecUtil
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.CaptionStyleCompat
import androidx.media3.ui.SubtitleView
import de.paulherter.swiftly.rustcore.LegacyVideoDecoder
import androidx.media3.common.AudioAttributes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.media3.exoplayer.audio.AudioCapabilities
import java.util.concurrent.atomic.AtomicLong

/**
 * **Media3 (ExoPlayer) is the only engine on Android.** `PlayItem` talks only to this class; the names still follow
 * the old libVLC `MediaPlayer` so the player code above could stay as it was.
 *
 * Media3 does not draw subtitles into the picture; it hands them out as text or bitmaps, and the `SubtitleView`
 * above the video shows them in our look. Audio delay and subtitle delay live in `Media3Delays.kt`. Sound the
 * device cannot decode comes from the FFmpeg extension (`:ffmpeg`, LGPL, `Werkzeuge/media3-ffmpeg-bauen.sh`).
 *
 * **Threads.** Media3 may only be touched on the main thread, so every call made from another thread is posted to
 * the main thread, and reads from another thread return the last known value.
 */
@OptIn(UnstableApi::class)
class PlayerEngine(private val context: Context, private val isTv: Boolean, private var look: String = "") {
    private var exo: ExoPlayer? = null
    private val audioDelayProcessor = DelayAudioProcessor()
    private var passthroughBuilt = "auto"
    @Volatile private var dvOff = false
    private var bufferBuilt = "normal"
    private var multichannelBuilt = false
    /** After a device sound-decoder failure: the FFmpeg extension takes the sound first for this title (see `ffmpegAudioFirst`). */
    @Volatile private var ffmpegAudioFirst = false

    /** Can the bundled FFmpeg audio extension decode this sound format? False in a build without its libraries. */
    fun ffmpegDecodes(mime: String?): Boolean =
        mime != null && !testMarker("no-ffmpeg") && runCatching { androidx.media3.decoder.ffmpeg.FfmpegLibrary.supportsFormat(mime) }.getOrDefault(false)

    /** The next open (`media3Configure`) offers the device's sound decoders last; the FFmpeg extension decodes where it can. */
    fun ffmpegAudioPrefer(on: Boolean) { ffmpegAudioFirst = on }

    /**
     * Settings that are fixed when Media3 is built (main thread, before `openMedia3`): the sound output mode
     * (`Settings.passthrough`) and whether the Dolby Vision decoder is skipped for this title. A changed output mode
     * takes the player down so the next open builds it again.
     */
    fun media3Configure(passthrough: String, dolbyVisionOff: Boolean, bufferLevel: String = "normal", multichannel: Boolean = false) {
        dvOff = dolbyVisionOff
        // The buffer window (`pufferstufe`) and the 5.1 switch (`mehrkanalTon`) are fixed at build time too.
        if (passthrough != passthroughBuilt || bufferLevel != bufferBuilt || multichannel != multichannelBuilt) media3Down()
        passthroughBuilt = passthrough; bufferBuilt = bufferLevel; multichannelBuilt = multichannel
    }
    private var renderers: SwiftlyRenderersFactory? = null

    private val main = Handler(Looper.getMainLooper())
    private fun onMainThread() = Looper.myLooper() == Looper.getMainLooper()
    private fun onMain(block: () -> Unit) { if (onMainThread()) block() else main.post(block) }

    /** A track: id and name. */
    class Track(val id: Int, val name: String?)
    /** What is known about a track; `fourcc` in the four-letter identifier the core reads. */
    class TrackDetail(val id: Int, val audio: Boolean, val language: String?, val fourcc: Int, val channels: Int, val rate: Int,
                      /** Jellyfin index of an attached subtitle file (Media3 only). */
                      val file: Long?)
    /** Playback counters for the stall watch. */
    class Counters(val readBytes: Long, val demuxReadBytes: Long, val displayedPictures: Long, val lostPictures: Long,
                   val decodedVideo: Long, val decodedAudio: Long, val playedAbuffers: Long, val lostAbuffers: Long,
                   val demuxCorrupted: Long, val demuxDiscontinuity: Long)

    sealed interface Event {
        data object Playing : Event
        data object Paused : Event
        data object Stopped : Event
        data object Frame : Event
        data class Buffering(val percent: Float) : Event
        data object Ended : Event
        data object Error : Event
    }

    /** Why the last playback error happened, for the message and the retry. */
    class ErrorKind(val name: String, val soundOutput: Boolean, val decoder: Boolean,
                    /** The failing renderer plays sound; `audioMime` is its format (null when unknown). */
                    val audio: Boolean = false, val audioMime: String? = null)
    @Volatile var lastError: ErrorKind? = null
        private set

    /** Has Media3 reported the tracks of the open title yet (observable: the track menu stops saying "loading" once it has). */
    var tracksArrived by androidx.compose.runtime.mutableStateOf(false)
        private set
    /** The "no decoder for any sound track" case was reported for this open already. */
    private var silentAudioReported = false

    private var listener: ((Event) -> Unit)? = null

    fun onEvents(h: ((Event) -> Unit)?) { listener = h }

    private fun emit(e: Event) { listener?.invoke(e) }

    // MARK: Picture

    private var layout: FrameLayout? = null
    private var frame: AspectRatioFrameLayout? = null
    private var subtitleView: CaptionLayer? = null
    /** r12-r8: the captions live in their own frame (same aspect as the picture) in a host ABOVE the controls' scrim, never inside the video frame. */
    private var captionFrame: AspectRatioFrameLayout? = null
    private var videoAspect = 0f
    /** The text of the cues Media3 handed out last (tests and logs). */
    @Volatile var cueText: String = ""
        private set
    /** How many picture cues (PGS, VobSub) Media3 handed out last. */
    @Volatile var cueBitmaps: Int = 0
        private set
    private var fillFrame = false

    // MARK: Cue at a paused seek (contract line 14)

    /** The parsed cues of every text track; see `SubtitleCueTable`. */
    private val cueTable = SubtitleCueTable()
    private val mainHandler = android.os.Handler(android.os.Looper.getMainLooper())
    /** What the caption layer shows: Media3's cues, or ours right after a seek (see `CaptionScreen`). */
    private val captionScreen = CaptionScreen(cueTable) { cues ->
        cueBitmaps = cues.count { it.bitmap != null }
        cueText = cues.mapNotNull { it.text?.toString() }.joinToString("\n")
        subtitleView?.setCues(cues)
    }

    private fun selectedTextId(e: ExoPlayer): String? = e.currentTracks.groups.firstNotNullOfOrNull { g ->
        if (g.type != C.TRACK_TYPE_TEXT) null else (0 until g.length).firstOrNull { g.isTrackSelected(it) }?.let { g.getTrackFormat(it) }
    }?.id

    /** The caption position (us): the clock less the subtitle delay. */
    private fun captionPositionUs(e: ExoPlayer) = (e.currentPosition - (renderers?.subtitleDelayMs ?: 0)) * 1000L

    /** A moment after a seek: when Media3 has handed out no cue but the selected track has one active at the new position, draw that one. */
    private val fallbackCheck = Runnable {
        val e = exo ?: return@Runnable
        if (cueText.isNotEmpty() || cueBitmaps > 0) return@Runnable
        captionScreen.settle(selectedTextId(e) ?: return@Runnable, captionPositionUs(e))
        if (captionScreen.own && e.isPlaying) mainHandler.post(fallbackExpire)
    }

    /** While playing with one of our own cues up: take it down when its time is over. */
    private val fallbackExpire = object : Runnable {
        override fun run() {
            val e = exo ?: return
            if (!captionScreen.own || !e.isPlaying) return
            captionScreen.expire(selectedTextId(e), captionPositionUs(e))
            if (captionScreen.own) mainHandler.postDelayed(this, 150)
        }
    }

    // MARK: Pre-roll for a far jump with a subtitle track on (contract line 4 and 14; `PreRoll`)

    private var preRoll: PreRoll.State = PreRoll.State.Idle
    /** The picture is shown again with the first frame at the target. */
    private var unhideOnFrame = false
    /** Where the film was opened (ms): the track chosen right after the opening is read from before that point. */
    private var openedAtMs = 0L

    private fun subtitleOn(e: ExoPlayer): Boolean = e.currentTracks.groups.any { g ->
        g.type == C.TRACK_TYPE_TEXT && (0 until g.length).any { g.isTrackSelected(it) }
    }

    private val preRollTick = object : Runnable {
        override fun run() {
            val s = preRoll as? PreRoll.State.Reading ?: return
            val e = exo ?: return
            if (PreRoll.readyToLand(s, e.bufferedPosition, e.playbackState == Player.STATE_ENDED, android.os.SystemClock.uptimeMillis())) land(s, e)
            else mainHandler.postDelayed(this, 80)
        }
    }

    /** One place for the seek: a plain Media3 seek, or the hidden read from earlier (main thread). */
    private fun seekTo(target: Long, force: Boolean = false) {
        val e = exo ?: return
        val from = PreRoll.start(target, e.currentPosition, e.bufferedPosition, force || subtitleOn(e), force)
        if (from == null) { preRollCancel(e); e.seekTo(target); return }
        val resume = (preRoll as? PreRoll.State.Reading)?.resume ?: e.playWhenReady
        preRoll = PreRoll.State.Reading(target, from, resume, android.os.SystemClock.uptimeMillis() + PreRoll.TIMEOUT_MS)
        e.playWhenReady = false
        frameAlphaSet(0f)
        AppLog.writeOut("[Media3] Untertitel-Vorlauf $from → $target")
        e.seekTo(from)
        mainHandler.removeCallbacks(preRollTick)
        mainHandler.postDelayed(preRollTick, 80)
    }

    private fun land(s: PreRoll.State.Reading, e: ExoPlayer) {
        preRoll = PreRoll.State.Idle
        unhideOnFrame = true
        e.seekTo(s.target)
        e.playWhenReady = s.resume
        updateMirror(e)
        mainHandler.postDelayed({ if (unhideOnFrame) { unhideOnFrame = false; frameAlphaSet(1f) } }, 1500)
    }

    private fun preRollCancel(e: ExoPlayer?) {
        mainHandler.removeCallbacks(preRollTick)
        val s = preRoll as? PreRoll.State.Reading
        preRoll = PreRoll.State.Idle
        if (s != null && e != null) { e.playWhenReady = s.resume; updateMirror(e) }
        unhideOnFrame = false
        frameAlphaSet(1f)
    }

    /** Attach the video surface: a `SurfaceView` of Media3's own inside `l`. */
    fun attach(l: FrameLayout) {
        layout = l
        attachMedia3()
    }

    fun isAttached(): Boolean = frame?.parent != null

    /** A small copy (an eighth of the size) of the picture on the video surface for the glass to smear; `null` when none is up. */
    fun snapshot(done: (android.graphics.Bitmap?) -> Unit) = surfaceSnapshot(frame?.getChildAt(0) as? SurfaceView, done)

    /** Three buffers taken in turn: a copy is never written while the frame before it may still be drawn from it. */
    private val glassBuffers = arrayOfNulls<android.graphics.Bitmap>(3)
    private var glassNext = 0

    /**
     * A quarter-size live copy of the video surface for the glass over it, with the surface's place in the window; `null` when no
     * picture is up or the copy came back black (a surface the system will not read). Main thread.
     */
    suspend fun glassCopy(): de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture? = kotlinx.coroutines.suspendCancellableCoroutine { k ->
        val view = frame?.getChildAt(0) as? SurfaceView
        if (view == null || view.width < 8 || view.height < 8 || !view.holder.surface.isValid) { k.resumeWith(Result.success(null)); return@suspendCancellableCoroutine }
        val w = view.width / 4; val h = view.height / 4
        val bitmap = glassBuffers[glassNext]?.takeIf { it.width == w && it.height == h }
            ?: android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888).also { glassBuffers[glassNext] = it }
        glassNext = (glassNext + 1) % glassBuffers.size
        val at = IntArray(2).also { view.getLocationInWindow(it) }
        val area = androidx.compose.ui.geometry.Rect(at[0].toFloat(), at[1].toFloat(), (at[0] + view.width).toFloat(), (at[1] + view.height).toFloat())
        runCatching {
            android.view.PixelCopy.request(view, bitmap, { result ->
                val lit = result == android.view.PixelCopy.SUCCESS && (0 until 16).any { i ->
                    val c = bitmap.getPixel((i % 4) * w / 4 + w / 8, (i / 4) * h / 4 + h / 8)
                    maxOf(android.graphics.Color.red(c), android.graphics.Color.green(c), android.graphics.Color.blue(c)) > 8
                }
                if (k.isActive) k.resumeWith(Result.success(if (lit) de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture(bitmap.asImageBitmap(), area) else null))
            }, Handler(Looper.getMainLooper()))
        }.onFailure { if (k.isActive) k.resumeWith(Result.success(null)) }
    }

    fun detach() { removeFrame() }

    private fun attachMedia3() {
        val l = layout ?: return
        val e = exo ?: return
        val r = frame ?: AspectRatioFrameLayout(context).also { neu ->
            neu.addView(SurfaceView(context), FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
            frame = neu
        }
        r.resizeMode = if (fillFrame) AspectRatioFrameLayout.RESIZE_MODE_ZOOM else AspectRatioFrameLayout.RESIZE_MODE_FIT
        if (r.parent == null) l.addView(r, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER))
        r.visibility = View.VISIBLE
        e.setVideoSurfaceView(r.getChildAt(0) as SurfaceView)
    }

    /**
     * **The captions from the stored look** (spec section 9, contract line 8). The numbers come from the package
     * (`Kern.subtitleLookFacts`); `CaptionLayer` draws them like the Apple overlay (Inter SemiBold, outline in
     * percent of the font size) instead of Media3's fixed 2 dp edge. Embedded styles stay on only with "keep
     * the file's style"; the file's own sizes never apply.
     */
    private fun subtitleStyleApply(view: CaptionLayer) {
        val f = runCatching { org.json.JSONObject(KernRules.subtitleLookFacts(look, SubtitleBase.of(isTv))) }.getOrNull()
        view.apply(f)
    }

    /** Px from the bottom the captions must clear while the controls show (0: none); the core's rule, see [KernRules.subtitleClearance]. */
    private var captionClearance = 0f

    fun captionClearanceSet(px: Float) = onMain {
        captionClearance = px
        subtitleView?.clearanceSet(px)
    }

    /** The caption layer on screen (tests read pixels from it). */
    val captionLayer: CaptionLayer? get() = subtitleView

    /** A look that changed while a video runs (sync, settings): applied at once, main thread. */
    fun lookSet(json: String) = onMain {
        if (json == look) return@onMain
        look = json
        subtitleView?.let { subtitleStyleApply(it) }
    }

    private fun frameAlphaSet(a: Float) { frame?.alpha = a; captionFrame?.alpha = a }

    /**
     * Attach the captions into `h`, a host of its own that Compose stacks above the controls' scrim and below the buttons (the order
     * `SubtitleOverlay` has on Apple). The caption frame has the picture's aspect ratio and resize mode, so the size rules (picture height) hold.
     */
    fun attachCaptions(h: FrameLayout) {
        val c = captionFrame ?: AspectRatioFrameLayout(context).also { neu ->
            val sv = CaptionLayer(context).apply { subtitleStyleApply(this); clearanceSet(captionClearance, animated = false) }
            neu.addView(sv, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
            subtitleView = sv
            captionFrame = neu
        }
        (c.parent as? FrameLayout)?.takeIf { it !== h }?.removeView(c)
        if (c.parent == null) h.addView(c, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER))
        c.resizeMode = if (fillFrame) AspectRatioFrameLayout.RESIZE_MODE_ZOOM else AspectRatioFrameLayout.RESIZE_MODE_FIT
        if (videoAspect > 0f) c.setAspectRatio(videoAspect)
        c.alpha = frame?.alpha ?: 1f
    }

    fun captionsAttached(): Boolean = captionFrame?.parent != null

    private fun removeFrame() {
        captionFrame?.let { (it.parent as? FrameLayout)?.removeView(it) }
        captionFrame = null
        val r = frame ?: return
        (r.getChildAt(0) as? SurfaceView)?.let { exo?.clearVideoSurfaceView(it) }
        (r.parent as? FrameLayout)?.removeView(r)
        frame = null
        subtitleView = null
    }

    fun fillFrameSet(new: Boolean) {
        fillFrame = new
        val mode = if (new) AspectRatioFrameLayout.RESIZE_MODE_ZOOM else AspectRatioFrameLayout.RESIZE_MODE_FIT
        frame?.resizeMode = mode
        captionFrame?.resizeMode = mode
    }

    // MARK: Open

    /**
     * Bytes read, for the stream watch: Media3 reports them here. Written on
     * Media3's loader thread, read on the main thread: an `AtomicLong`, a plain `Long` can tear on 32-bit devices.
     */
    private val bytesRead = AtomicLong(0)
    private val byteCounter = object : TransferListener {
        override fun onTransferInitializing(source: DataSource, dataSpec: DataSpec, isNetwork: Boolean) {}
        override fun onTransferStart(source: DataSource, dataSpec: DataSpec, isNetwork: Boolean) {}
        override fun onBytesTransferred(source: DataSource, dataSpec: DataSpec, isNetwork: Boolean, bytesTransferred: Int) { bytesRead.addAndGet(bytesTransferred.toLong()) }
        override fun onTransferEnd(source: DataSource, dataSpec: DataSpec, isNetwork: Boolean) {}
    }


    /**
     * **Media3 plays the address from `since` seconds** (main thread). External subtitles go in right away
     * (`subtitles`: Jellyfin index and address).
     */
    fun openMedia3(address: String, since: Double?, subtitles: List<Pair<Long, String>>, formats: Map<Long, String> = emptyMap()) {
        val e = exo ?: buildMedia3().also { exo = it }
        displayRateReset()
        attachMedia3()
        val configs = subtitles.mapNotNull { (index, url) ->
            val kind = subtitleKind(url, formats[index]) ?: return@mapNotNull null
            MediaItem.SubtitleConfiguration.Builder(Uri.parse(url)).setId("datei:$index").setMimeType(kind).build()
        }
        val item = MediaItem.Builder().setUri(address).setSubtitleConfigurations(configs).build()
        preRollCancel(null)
        openedAtMs = ((since ?: 0.0) * 1000).toLong().coerceAtLeast(0)
        reportedPlaying = false
        tracksArrived = false
        silentAudioReported = false
        seen.clear()
        e.setMediaItem(item, ((since ?: 0.0) * 1000).toLong().coerceAtLeast(0))
        e.prepare()
    }

    /**
     * The forward buffer of the stored level (`pufferstufe`), the window the core gives every host
     * (`bufferWindow`: Apple's segment window in seconds, the prefetch bytes); `null` = Media3's own default (Normal).
     * The byte cap is kept under a quarter of the app's heap, so a long window on a weak device cannot run it out of memory.
     */
    private fun loadControlFor(level: String): androidx.media3.exoplayer.DefaultLoadControl? {
        val window = de.paulherter.swiftly.rustcore.bufferWindow(level) ?: return null
        val ms = (window.seconds.toLong() * 1000).toInt()
        val bytes = minOf(window.bytes.toLong(), Runtime.getRuntime().maxMemory() / 4).toInt()
        return androidx.media3.exoplayer.DefaultLoadControl.Builder()
            .setBufferDurationsMs(ms, ms, 2_500, 5_000)
            .setTargetBufferBytes(bytes)
            .build()
    }

    private fun buildMedia3(): ExoPlayer {
        val factory = SwiftlyRenderersFactory(context, audioDelayProcessor, passthroughBuilt, stereoDownmix = !multichannelBuilt)
            .also { renderers = it }
            // Dolby Vision off (profile 7 setting, Fire TV HDR10+ switch): without the DV decoder Media3 takes the HEVC
            // base layer (HDR10) of profile 4/7/8; profile 5 has none, so it is never switched off.
            .setMediaCodecSelector { mime, secure, tunneling ->
                if (dvOff && mime == MimeTypes.VIDEO_DOLBY_VISION) emptyList()
                // No device decoder for a sound the FFmpeg extension decodes: Media3 then gives that track to the extension
                // (the capability check runs again on every open, so no rebuild of the player is needed).
                else if (ffmpegAudioFirst && MimeTypes.isAudio(mime) && ffmpegDecodes(mime)) emptyList()
                // Debug builds only: a device sound decoder that cannot be created (proof of the retry chain, see `testMarker`).
                else if (MimeTypes.isAudio(mime) && testMarker("fail-audio-decoder")) listOf(brokenDecoder(mime))
                else androidx.media3.exoplayer.mediacodec.MediaCodecSelector.DEFAULT.getDecoderInfos(mime, secure, tunneling)
            }
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_ON)
            .setEnableDecoderFallback(true)
        val sources = DefaultDataSource.Factory(context, DefaultHttpDataSource.Factory().setUserAgent("Swiftly")
            .setAllowCrossProtocolRedirects(true)).setTransferListener(byteCounter)
        return ExoPlayer.Builder(context, factory)
            .also { b -> loadControlFor(bufferBuilt)?.let { b.setLoadControl(it) } }
            .setMediaSourceFactory(DefaultMediaSourceFactory(sources, DolbyVisionBaseLayerExtractors({ dvOff }, cueTable))
                .setSubtitleParserFactory(RecordingSubtitleParsers(cueTable)))
            // `PlayItem` manages audio focus itself, as with VLC.
            .setAudioAttributes(androidx.media3.common.AudioAttributes.Builder().setUsage(C.USAGE_MEDIA)
                .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), false)
            .build().also {
                it.addListener(media3Listener)
                // Phone: the display rate is voted by `displayRateKeep`, not by Media3. Media3 votes the film's own
                // rate (23.976), and on a 60/120 Hz panel the only even multiple of that is 120. TV keeps
                // Media3's default; there `TvImageTick` switches the output mode.
                if (!isTv) it.videoChangeFrameRateStrategy = C.VIDEO_CHANGE_FRAME_RATE_STRATEGY_OFF
            }
    }

    /**
     * **Test hook, debug builds only:** a file of this name in the app's files folder switches a failure on
     * (`fail-audio-decoder`: the device offers a sound decoder that does not exist; `no-ffmpeg`: the FFmpeg extension is
     * treated as missing). Created by hand with `adb shell run-as`; release builds never look.
     */
    private fun testMarker(name: String): Boolean = BuildConfig.DEBUG && java.io.File(context.filesDir, name).exists()

    private fun brokenDecoder(mime: String): androidx.media3.exoplayer.mediacodec.MediaCodecInfo =
        androidx.media3.exoplayer.mediacodec.MediaCodecInfo.newInstance(
            "c2.swiftly.broken.decoder", mime, mime, null, false, true, false, false, false)

    /** Take Media3 down (main thread), if it was running. */
    fun media3Down() {
        val e = exo ?: return
        preRollCancel(null)
        removeFrame()
        e.removeListener(media3Listener)
        e.release()
        exo = null
        exoPlaying = false
    }

    private var reportedPlaying = false
    private val seen = HashSet<Int>()
    /** Mirror for reads from other threads. */
    @Volatile private var exoPlaying = false
    @Volatile private var exoTime = 0L

    private fun updateMirror(e: ExoPlayer) {
        val wants = (preRoll as? PreRoll.State.Reading)?.resume ?: e.playWhenReady
        exoPlaying = wants && (e.playbackState == Player.STATE_READY || e.playbackState == Player.STATE_BUFFERING)
    }

    private val media3Listener = object : Player.Listener {
        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            val e = exo ?: return
            if (preRoll is PreRoll.State.Reading) return
            updateMirror(e)
            if (playWhenReady && e.playbackState == Player.STATE_READY && !reportedPlaying) { reportedPlaying = true; emit(Event.Playing) }
            if (!playWhenReady && reportedPlaying) { reportedPlaying = false; emit(Event.Paused) }
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            val e = exo ?: return
            updateMirror(e)
            when (playbackState) {
                Player.STATE_BUFFERING -> emit(Event.Buffering(0f))
                Player.STATE_READY -> {
                    emit(Event.Buffering(100f))
                    if (e.playWhenReady && !reportedPlaying && preRoll !is PreRoll.State.Reading) { reportedPlaying = true; emit(Event.Playing) }
                }
                Player.STATE_ENDED -> { reportedPlaying = false; emit(Event.Ended) }
                Player.STATE_IDLE -> if (reportedPlaying) { reportedPlaying = false; emit(Event.Stopped) }
            }
        }

        override fun onRenderedFirstFrame() {
            // Only a real decoded picture counts: a frame event while the video size is still unknown (surface attach,
            // renderer reset, a previous stream's last frame) would tell the core the picture is up while the screen is black.
            val size = exo?.videoSize
            AppLog.writeOut("[LiveTV] engine onRenderedFirstFrame size=${size?.width}x${size?.height} state=${exo?.playbackState} pos=${exo?.currentPosition}")
            if (size == null || size.width <= 0 || size.height <= 0) return
            if (unhideOnFrame && preRoll is PreRoll.State.Idle) { unhideOnFrame = false; frameAlphaSet(1f) }
            emit(Event.Frame)
            // The live runner (`Werkzeuge/android-live.py`) waits for this line: the format is known by now.
            AppLog.writeOut("[Media3] Erstes Bild")
            exo?.videoFormat?.let { AppLog.writeOut("[Media3] Video ${it.sampleMimeType} ${it.codecs.orEmpty()} ${it.width}×${it.height}") }
        }

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason != Player.DISCONTINUITY_REASON_SEEK) return
            // Media3 clears its cues on a seek and does not hand out a cue that began before the target: draw that one now.
            val e = exo
            val text = e?.let { selectedTextId(it) }
            if (e != null && text != null) captionScreen.seekedTo(text, (newPosition.positionMs - (renderers?.subtitleDelayMs ?: 0)) * 1000L) else captionScreen.seeked()
            if (captionScreen.own && e?.isPlaying == true) mainHandler.post(fallbackExpire)
            mainHandler.removeCallbacks(fallbackCheck)
            mainHandler.postDelayed(fallbackCheck, 250)
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (!isPlaying) return
            // The check after a seek stays queued while playing: a seek into the middle of a cue hands out no cue even then.
            mainHandler.removeCallbacks(fallbackExpire)
            if (captionScreen.own) mainHandler.post(fallbackExpire)
        }

        override fun onCues(cueGroup: CueGroup) {
            // Our own cue stays while Media3 only says "nothing" after a paused seek; any real cue replaces it.
            captionScreen.media3(cueGroup.cues, exo?.isPlaying == true)
        }

        override fun onPlayerError(error: PlaybackException) {
            AppLog.writeOut("[Media3] Fehler ${error.errorCodeName}: ${error.message}")
            // Which renderer failed: a sound renderer is told by its format (`ExoPlaybackException.rendererFormat`).
            val failed = (error as? androidx.media3.exoplayer.ExoPlaybackException)
                ?.takeIf { it.type == androidx.media3.exoplayer.ExoPlaybackException.TYPE_RENDERER }?.rendererFormat
            val audioMime = failed?.sampleMimeType?.takeIf { MimeTypes.isAudio(it) }
            if (failed != null) AppLog.writeOut("[Media3] Fehler im Renderer ${failed.sampleMimeType} ${failed.channelCount} Kanäle")
            lastError = ErrorKind(error.errorCodeName,
                soundOutput = error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED ||
                    error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED ||
                    error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_INIT_FAILED ||
                    error.errorCode == PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_WRITE_FAILED,
                decoder = error.errorCode == PlaybackException.ERROR_CODE_DECODER_INIT_FAILED ||
                    error.errorCode == PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED ||
                    error.errorCode == PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES ||
                    error.errorCode == PlaybackException.ERROR_CODE_DECODING_FAILED,
                audio = audioMime != null, audioMime = audioMime)
            emit(Event.Error)
        }

        override fun onVideoSizeChanged(videoSize: VideoSize) {
            if (videoSize.width > 0 && videoSize.height > 0)
                (videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height).let { videoAspect = it; frame?.setAspectRatio(it); captionFrame?.setAspectRatio(it) }
        }

        override fun onTracksChanged(tracks: Tracks) {
            exo?.videoFormat?.let { AppLog.writeOut("[Media3] Video ${it.sampleMimeType} ${it.codecs.orEmpty()} ${it.width}×${it.height}") }
            if (tracks.groups.isNotEmpty()) tracksArrived = true
            // **Sound tracks, but none the device or the FFmpeg extension can decode** (AC-3 without a decoder): Media3 plays the
            // picture silently and raises no error, so the retry chain never starts. Treat it as the decoder failing for that sound.
            val sound = tracks.groups.filter { it.type == C.TRACK_TYPE_AUDIO }
            if (sound.isNotEmpty() && !silentAudioReported && sound.none { g -> (0 until g.length).any { g.isTrackSupported(it, true) } }) {
                silentAudioReported = true
                val mime = sound.first().getTrackFormat(0).sampleMimeType
                AppLog.writeOut("[Media3] Kein Ton-Dekoder fuer $mime: Ton nicht abspielbar")
                lastError = ErrorKind("NO_AUDIO_DECODER", soundOutput = false, decoder = true, audio = true, audioMime = mime)
                emit(Event.Error)
            }
        }
    }

    // MARK: Control: the same names as libVLC's `MediaPlayer`.

    val isPlaying: Boolean get() = exoPlaying

    /** Milliseconds. */
    var time: Long
        get() = exo?.takeIf { onMainThread() }?.currentPosition?.also { exoTime = it } ?: exoTime
        set(value) { onMain { seekTo(value.coerceAtLeast(0)) } }

    /** Milliseconds, 0 while unknown. */
    val length: Long get() = exo?.takeIf { onMainThread() }?.duration?.let { if (it == C.TIME_UNSET) 0L else it } ?: 0L

    fun play() { onMain { setWanted(true) } }
    fun pause() { onMain { setWanted(false) } }

    /** Play or pause; during a pre-roll the player stays held and only the wish for after the landing changes. */
    private fun setWanted(play: Boolean) {
        val s = preRoll
        if (s is PreRoll.State.Reading) { preRoll = s.copy(resume = play); exo?.let { updateMirror(it) }; return }
        exo?.playWhenReady = play
    }

    /** Stop Media3 (main thread). */
    /** Live: jump to the live edge (the default position of the live window). */
    fun liveEdgeMedia3() { onMain { exo?.seekToDefaultPosition() } }
    fun stopMedia3() { onMain { exo?.stop() } }
    /** Live: jump to the live edge of the channel (the default position of a live window). */
    fun liveEdge() { onMain { exo?.seekToDefaultPosition() } }

    /** 0…100 as with VLC. */
    var volume: Int
        get() = exo?.takeIf { onMainThread() }?.let { (it.volume * 100).toInt() } ?: 100
        set(value) { onMain { exo?.volume = value.coerceIn(0, 100) / 100f } }

    fun rateSet(value: Float) { onMain { exo?.setPlaybackSpeed(value) } }

    fun hasMedia(): Boolean = exo?.takeIf { onMainThread() }?.let { it.mediaItemCount > 0 } ?: true

    // MARK: Delay (Media3Delays.kt)

    /** Media3: audio delay (silence in the sink) and subtitle delay (late clock for the text renderer), in ms. */
    fun delaysMedia3Set(audioMs: Int, subtitleMs: Int) {
        audioDelayProcessor.wantedMs = audioMs
        renderers?.subtitleDelayMs = subtitleMs
    }

    // MARK: Tracks: Media3 ids are group × 100 + track; -1 means off, as with VLC.

    private fun tracksOf(kind: Int): List<Pair<Int, Format>> {
        val e = exo?.takeIf { onMainThread() } ?: return emptyList()
        val list = ArrayList<Pair<Int, Format>>()
        e.currentTracks.groups.forEachIndexed { g, group ->
            if (group.type != kind) return@forEachIndexed
            for (t in 0 until group.length) if (group.isTrackSupported(t, true)) list += (g * 100 + t) to group.getTrackFormat(t)
        }
        return list
    }

    private fun selectedOf(kind: Int): Int {
        val e = exo?.takeIf { onMainThread() } ?: return -1
        e.currentTracks.groups.forEachIndexed { g, group ->
            if (group.type != kind) return@forEachIndexed
            for (t in 0 until group.length) if (group.isTrackSelected(t)) return g * 100 + t
        }
        return -1
    }

    private fun choose(kind: Int, id: Int) = onMain {
        val e = exo ?: return@onMain
        val p = e.trackSelectionParameters.buildUpon()
        val group = e.currentTracks.groups.getOrNull(id / 100)
        if (id < 0 || group == null || group.type != kind || id % 100 >= group.length) {
            p.setTrackTypeDisabled(kind, true)
        } else {
            p.setTrackTypeDisabled(kind, false).setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, id % 100))
        }
        e.trackSelectionParameters = p.build()
        AppLog.writeOut("[Media3] ${if (kind == C.TRACK_TYPE_TEXT) "Untertitel" else "Ton"} → $id")
        if (kind == C.TRACK_TYPE_TEXT && id < 0) subtitleView?.setCues(emptyList())
        // A film opened inside a cue (resume) never read the cue's start: read from before the opening point.
        if (kind == C.TRACK_TYPE_TEXT && id >= 0 && preRoll is PreRoll.State.Idle && openedAtMs > 0 &&
            Math.abs(e.currentPosition - openedAtMs) < 4_000) seekTo(e.currentPosition, force = true)
    }

    val audioTracks: List<Track>? get() = tracksOf(C.TRACK_TYPE_AUDIO).map { Track(it.first, it.second.label) }
    val spuTracks: List<Track>? get() = tracksOf(C.TRACK_TYPE_TEXT).map { Track(it.first, it.second.label) }
    val audioTracksCount: Int get() = tracksOf(C.TRACK_TYPE_AUDIO).size

    var audioTrack: Int
        get() = selectedOf(C.TRACK_TYPE_AUDIO)
        set(id) { choose(C.TRACK_TYPE_AUDIO, id) }
    var spuTrack: Int
        get() = selectedOf(C.TRACK_TYPE_TEXT)
        set(id) { choose(C.TRACK_TYPE_TEXT, id) }

    /** Language, codec and channels per track id. */
    fun trackDetails(): Map<Int, TrackDetail> =
        (tracksOf(C.TRACK_TYPE_AUDIO).map { it to true } + tracksOf(C.TRACK_TYPE_TEXT).map { it to false })
            .associate { (s, audio) ->
                val f = s.second
                s.first to TrackDetail(s.first, audio, f.language?.takeIf { it != C.LANGUAGE_UNDETERMINED }, fourccOf(f),
                    f.channelCount.coerceAtLeast(0), f.sampleRate.coerceAtLeast(0),
                    // Media3 may put something in front of the id when merging.
                    f.id?.substringAfter("datei:", "")?.takeWhile { it.isDigit() }?.toLongOrNull())
            }

    /** The file's frame rate once known, for `TvImageTick`. */
    fun frameRate(): Double? = exo?.takeIf { onMainThread() }?.videoFormat?.frameRate?.takeIf { it > 0 }?.toDouble()

    // MARK: Display rate (phone)

    /** The film's frame rate, measured once per opening . */
    private var filmRate: Double? = null
    private var rateTries = 0
    /** The layers already given a vote, by identity: a SurfaceView gets a new `SurfaceControl` after it was rebuilt. */
    private val voted = java.util.IdentityHashMap<android.view.SurfaceControl, Float>()

    /** The vote for the display mode `rateModeId` (-1: not computed). */
    private var rateModeId = -1
    private var rateTarget = 0f
    private var rateRates: List<Float> = emptyList()

    private fun displayRateReset() { filmRate = null; rateTries = 0; voted.clear(); rateModeId = -1 }

    /**
     * **Phone: ask for a display rate that fits the film, at most 60 Hz** (main thread, from the player tick).
     * Without a vote the system guesses from the video layer alone, and for 23.976 fps it picks 120 Hz on
     * 60/120 Hz panels because that is the only even multiple; the panel then stays at its top rate for the
     * whole film. The vote is placed on the video layer with `ONLY_IF_SEAMLESS`, so the picture never goes
     * black for a mode switch. It goes with the layer when the player closes; nothing to undo.
     */
    fun displayRateKeep(display: Display?) {
        if (isTv || android.os.Build.VERSION.SDK_INT < 31 || display == null) return
        val fps = filmRate ?: run {
            if (rateTries >= 40) return
            rateTries++
            frameRate()?.takeIf { it > 1 && it < 250 }?.also { filmRate = it } ?: return
        }
        @Suppress("DEPRECATION")
        val current = display.mode
        // `supportedModes` copies its array on every call; the answer only changes with the display mode.
        if (current.modeId != rateModeId) {
            val rates = display.supportedModes
                .filter { it.physicalWidth == current.physicalWidth && it.physicalHeight == current.physicalHeight }
                .flatMap { listOf(it.refreshRate) + it.alternativeRefreshRates.toList() }
            rateTarget = PhoneFrameRate.target(fps, rates)
            rateRates = rates
            rateModeId = current.modeId
        }
        val target = rateTarget
        val rates = rateRates
        for (sv in videoSurfaces()) {
            val sc = sv.surfaceControl?.takeIf { it.isValid } ?: continue
            if (voted[sc] == target) continue
            runCatching {
                // A Transaction owns native memory; close it after apply().
                val transaction = android.view.SurfaceControl.Transaction()
                try {
                    transaction
                        .setFrameRate(sc, target, android.view.Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE,
                            android.view.Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)
                        .apply()
                } finally {
                    transaction.close()
                }
                voted[sc] = target
                AppLog.writeOut("[Bildrate] Film ${"%.3f".format(fps)} fps → Anzeige $target Hz (Modi ${rates.distinct().sorted()})")
            }
        }
    }

    /** The visible video surface: Media3's own SurfaceView. */
    private fun videoSurfaces(): List<SurfaceView> = listOfNotNull(frame?.getChildAt(0) as? SurfaceView)

    /** Counters from the decoder counters and the bytes read. */
    fun counters(): Counters? {
        val e = exo?.takeIf { onMainThread() } ?: return null
        val v = e.videoDecoderCounters?.also { it.ensureUpdated() }
        val a = e.audioDecoderCounters?.also { it.ensureUpdated() }
        val shown = (v?.renderedOutputBufferCount ?: 0).toLong()
        val read = bytesRead.get()
        return Counters(read, read, shown, (v?.droppedBufferCount ?: 0).toLong(),
            shown + (v?.droppedBufferCount ?: 0) + (v?.skippedOutputBufferCount ?: 0),
            (a?.renderedOutputBufferCount ?: 0).toLong(), (a?.renderedOutputBufferCount ?: 0).toLong(), 0, 0, 0)
    }

    companion object {
        /**
         * **Can this device show Dolby Vision?** A Dolby Vision decoder and a display that reports Dolby
         * Vision.
         */
        /**
         * **Does any Dolby Vision decoder on this device take profile 7 (dual layer)?** Many do not (Pixel: no frames at
         * all, only sound); without one the HEVC base layer (HDR10) is the way, as with the setting "off".
         */
        /**
         * **The video decoders of this device**, asked of `MediaCodecList` once (the same list Media3 picks from): per codec
         * (`h264`, `hevc`, `av1`, `vp9`) and bit depth the largest picture a decoder takes. The core plans a server transcode
         * for a title none of them decodes, instead of handing out the original and closing at the first frame. `null` when
         * the list could not be read: the core then restricts nothing.
         */
        val videoDecoders: List<LegacyVideoDecoder>? by lazy {
            runCatching { videoDecodersProbe() }
                .onFailure { AppLog.writeOut("[Dekoder] Abfrage gescheitert: ${it.javaClass.simpleName}") }
                .getOrNull()
                ?.also { list -> AppLog.writeOut("[Dekoder] " + list.joinToString(" ") { "${it.codec}${if (it.tenBit) "/10" else ""}:${it.width}x${it.height}" }.ifEmpty { "keine" }) }
        }

        private fun videoDecodersProbe(): List<LegacyVideoDecoder> {
            // Per codec: the MIME type, the core's name and the profile numbers (`CodecProfileLevel`) that take 10 bits per channel.
            class Kind(val mime: String, val codec: String, val tenBit: Set<Int>)
            val kinds = listOf(
                Kind(MimeTypes.VIDEO_H264, "h264", setOf(0x10, 0x20, 0x40)),                       // High 10, High 4:2:2, High 4:4:4
                Kind(MimeTypes.VIDEO_H265, "hevc", setOf(0x2, 0x1000, 0x2000)),                    // Main 10, +HDR10, +HDR10+
                Kind(MimeTypes.VIDEO_AV1, "av1", setOf(0x2, 0x1000, 0x2000)),                      // Main 10, +HDR10, +HDR10+
                Kind(MimeTypes.VIDEO_VP9, "vp9", setOf(0x4, 0x8, 0x1000, 0x2000, 0x4000, 0x8000))) // Profile 2 and 3, HDR variants
            val rows = mutableListOf<LegacyVideoDecoder>()
            for (kind in kinds) {
                for (info in MediaCodecUtil.getDecoderInfos(kind.mime, false, false)) {
                    val caps = info.capabilities ?: continue
                    val video = caps.videoCapabilities
                    val width = (video?.supportedWidths?.upper ?: 4096).toUInt()
                    val height = (video?.supportedHeights?.upper ?: 2304).toUInt()
                    val profiles = caps.profileLevels.map { it.profile }
                    // A decoder that lists no profiles is taken for 8 bits (what the plan assumed before).
                    if (profiles.isEmpty() || profiles.any { it !in kind.tenBit }) rows += LegacyVideoDecoder(kind.codec, false, width, height)
                    if (profiles.any { it in kind.tenBit }) rows += LegacyVideoDecoder(kind.codec, true, width, height)
                }
            }
            return rows
        }

        /** The sound formats the device (or the FFmpeg extension) decodes; `null` when the list could not be read. */
        val audioDecoders: List<String>? by lazy {
            runCatching {
                audioCodecsDecodable { mime ->
                    MediaCodecUtil.getDecoderInfos(mime, false, false).isNotEmpty() ||
                        runCatching { androidx.media3.decoder.ffmpeg.FfmpegLibrary.supportsFormat(mime) }.getOrDefault(false)
                }
            }.onFailure { AppLog.writeOut("[Dekoder] Tonabfrage gescheitert: ${it.javaClass.simpleName}") }.getOrNull()
                ?.also { AppLog.writeOut("[Dekoder] Ton " + it.joinToString(" ")) }
        }

        /** Is there any Dolby Vision decoder at all (the emulator and many TVs have none)? */
        fun dolbyVisionAnyDecoder(): Boolean =
            runCatching { MediaCodecUtil.getDecoderInfos(MimeTypes.VIDEO_DOLBY_VISION, false, false).isNotEmpty() }.getOrDefault(false)

        /**
         * **Play the HEVC base layer (HDR10) instead of Dolby Vision?** Profiles 4, 7 and 8 carry a plain HEVC base layer;
         * profile 5 has none (the server transcodes it) and profile 10 is AV1 (own rules). Without a Dolby Vision
         * decoder the device fails at once (`ERROR_CODE_DECODING_FAILED` at index 0) for a `dvhe.08` track.
         */
        fun dolbyVisionBaseLayerNeeded(profile: Int?, anyDecoder: Boolean): Boolean =
            profile != null && profile != 5 && profile != 10 && !anyDecoder

        fun dolbyVision7Decodable(): Boolean = runCatching {
            MediaCodecUtil.getDecoderInfos(MimeTypes.VIDEO_DOLBY_VISION, false, false).any { info ->
                info.capabilities?.profileLevels?.any {
                    it.profile == android.media.MediaCodecInfo.CodecProfileLevel.DolbyVisionProfileDvheDtb
                } == true
            }
        }.getOrDefault(false)

        fun dolbyVisionPossible(context: Context): Boolean {
            val decoder = runCatching { MediaCodecUtil.getDecoderInfos(MimeTypes.VIDEO_DOLBY_VISION, false, false).isNotEmpty() }
                .getOrDefault(false)
            if (!decoder) return false
            val display = (context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager)?.getDisplay(Display.DEFAULT_DISPLAY) ?: return false
            @Suppress("DEPRECATION")
            val kinds = if (android.os.Build.VERSION.SDK_INT >= 34) display.mode.supportedHdrTypes
                        else display.hdrCapabilities?.supportedHdrTypes ?: IntArray(0)
            @Suppress("DEPRECATION")
            return Display.HdrCapabilities.HDR_TYPE_DOLBY_VISION in kinds
        }

        /**
         * **Can Media3 play this sound (device decoder, passthrough or the FFmpeg extension)?** The device decodes it (MediaCodec) or can
         * pass it through to the output. `codec` is the Jellyfin name of the default track (`""`: no sound).
         */
        fun audioPlayable(context: Context, codec: String): Boolean {
            if (codec.isEmpty()) return true
            val mime = EngineChoice.audioMime(codec) ?: return false
            if (mime == MimeTypes.AUDIO_RAW) return true
            val decodes = runCatching { MediaCodecUtil.getDecoderInfos(mime, false, false).isNotEmpty() }.getOrDefault(false)
            if (decodes) return true
            // The LGPL FFmpeg extension (`:ffmpeg`, libs from Werkzeuge/media3-ffmpeg-bauen.sh) decodes AC-3, E-AC-3,
            // TrueHD/MLP, DTS (incl. HD core), FLAC, Opus, Vorbis, AAC, MP3 and ALAC in software.
            if (runCatching { androidx.media3.decoder.ffmpeg.FfmpegLibrary.supportsFormat(mime) }.getOrDefault(false)) return true
            return runCatching {
                val format = Format.Builder().setSampleMimeType(mime).setChannelCount(6).setSampleRate(48_000).build()
                AudioCapabilities.getCapabilities(context, AudioAttributes.DEFAULT, null)
                    .isPassthroughPlaybackSupported(format, AudioAttributes.DEFAULT)
            }.getOrDefault(false)
        }

        /** Subtitle files Media3 can load alongside, by the ending of the address. */
        private fun subtitleKind(url: String, hint: String? = null): String? = when (Uri.parse(url).lastPathSegment?.takeIf { '.' in it }?.substringAfterLast('.')?.lowercase() ?: hint?.lowercase()) {
            "srt", "subrip" -> MimeTypes.APPLICATION_SUBRIP
            "vtt", "webvtt" -> MimeTypes.TEXT_VTT
            "ass", "ssa" -> MimeTypes.TEXT_SSA
            "ttml" -> MimeTypes.APPLICATION_TTML
            else -> null
        }

        /** libVLC's four-letter identifier (`fourcc`, lowest byte first) from Media3's MIME type. */
        private fun fourccOf(f: Format): Int {
            val mime = if (f.sampleMimeType == MimeTypes.APPLICATION_MEDIA3_CUES) f.codecs else f.sampleMimeType
            val k = when (mime) {
                MimeTypes.AUDIO_AAC -> "mp4a"; MimeTypes.AUDIO_AC3 -> "a52 "
                MimeTypes.AUDIO_E_AC3, MimeTypes.AUDIO_E_AC3_JOC -> "eac3"
                MimeTypes.AUDIO_DTS, MimeTypes.AUDIO_DTS_HD, MimeTypes.AUDIO_DTS_EXPRESS -> "dts "
                MimeTypes.AUDIO_TRUEHD -> "trhd"; MimeTypes.AUDIO_FLAC -> "flac"; MimeTypes.AUDIO_ALAC -> "alac"
                MimeTypes.AUDIO_OPUS -> "opus"; MimeTypes.AUDIO_MPEG -> "mp3 "; MimeTypes.AUDIO_VORBIS -> "vorb"
                MimeTypes.APPLICATION_SUBRIP -> "subt"; MimeTypes.TEXT_SSA -> "ssa "; MimeTypes.APPLICATION_PGS -> "bdpg"
                MimeTypes.APPLICATION_VOBSUB -> "spu "; MimeTypes.APPLICATION_TX3G -> "tx3g"; MimeTypes.TEXT_VTT -> "wvtt"
                MimeTypes.APPLICATION_TTML -> "stpp"; MimeTypes.APPLICATION_DVBSUBS -> "dvbs"
                else -> return 0
            }
            return k.foldIndexed(0) { i, sum, z -> sum or (z.code shl (8 * i)) }
        }
    }
}

/**
 * Which display rate a phone asks for while a film runs. **Never above 60 Hz**: the lowest rate the panel
 * offers up to 60 that the film divides evenly (24 → 24/48, 25 → 50, 30 → 30/60, 60 → 60). If none
 * divides evenly (24 fps on a 60/120 Hz panel), 60 Hz with pulldown, as the iPhone plays it, instead
 * of 120 Hz for the whole film.
 */
internal object PhoneFrameRate {
    const val CEILING = 60.5f

    fun target(fps: Double, rates: List<Float>): Float {
        val low = rates.filter { it >= 1f && it <= CEILING }.distinct().sorted()
        low.firstOrNull { r ->
            val factor = r / fps
            factor >= 0.99 && kotlin.math.abs(factor - kotlin.math.round(factor)) < 0.01
        }?.let { return it }
        return low.lastOrNull() ?: 60f
    }
}

/** A small copy (an eighth of the size) of the picture on a video surface for the glass to smear; `null` when none is up. */
internal fun surfaceSnapshot(view: SurfaceView?, done: (android.graphics.Bitmap?) -> Unit) {
    if (view == null || view.width < 8 || view.height < 8 || !view.holder.surface.isValid) { done(null); return }
    val bitmap = android.graphics.Bitmap.createBitmap(view.width / 8, view.height / 8, android.graphics.Bitmap.Config.ARGB_8888)
    runCatching {
        android.view.PixelCopy.request(view, bitmap, { result ->
            // A copy that came back black (a surface the system cannot read) would only darken the glass: treat it as none.
            val sample = if (result == android.view.PixelCopy.SUCCESS) (0 until 64).maxOf { i ->
                val c = bitmap.getPixel((i % 8) * bitmap.width / 8, (i / 8) * bitmap.height / 8)
                maxOf(android.graphics.Color.red(c), android.graphics.Color.green(c), android.graphics.Color.blue(c))
            } else -1
            android.util.Log.i("Swiftly", "[Glass] snapshot result=$result brightest=$sample size=${bitmap.width}x${bitmap.height}")
            done(if (sample > 8) bitmap else null)
        }, Handler(Looper.getMainLooper()))
    }.onFailure { done(null) }
}
