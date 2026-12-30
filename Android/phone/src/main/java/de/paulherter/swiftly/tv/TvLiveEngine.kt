package de.paulherter.swiftly.tv

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.SurfaceView
import android.widget.FrameLayout
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import de.paulherter.swiftly.CaptionLayer
import de.paulherter.swiftly.DelayAudioProcessor
import de.paulherter.swiftly.LIVE_TRACK_BASE
import de.paulherter.swiftly.ScreenKeep
import de.paulherter.swiftly.PlayerSources
import de.paulherter.swiftly.StreamForwarder
import de.paulherter.swiftly.SwiftlyRenderersFactory
import de.paulherter.swiftly.channelSource
import de.paulherter.swiftly.errorKindOf
import de.paulherter.swiftly.ffmpegAudioDecodes
import de.paulherter.swiftly.liveSoundRetry
import de.paulherter.swiftly.liveTrackCodec
import de.paulherter.swiftly.pictureAspect
import de.paulherter.swiftly.rustcore.PlayerEngine
import de.paulherter.swiftly.rustcore.PlayerEngineEvent
import de.paulherter.swiftly.rustcore.PlayerEngineState
import de.paulherter.swiftly.rustcore.PlayerLoad
import de.paulherter.swiftly.rustcore.PlayerPictureMode
import de.paulherter.swiftly.rustcore.PlayerPip
import de.paulherter.swiftly.rustcore.PlayerRect
import de.paulherter.swiftly.rustcore.PlayerSubtitleRoute
import de.paulherter.swiftly.rustcore.PlayerTrack
import de.paulherter.swiftly.soundSelector

/**
 * **The core's engine for Live TV on Android TV: Media3 behind the `PlayerEngine` seam** (the Apple twin is
 * `CoreAetherPort` + `PlayerEngineDriver`). Commands arrive on any thread and return at once; they run on the main
 * thread. Everything the engine learns goes back as `PlayerEngineEvent`s through [events]; nothing is decided here
 * (titles, retries, failure texts are the core's). Track ids are the player's own running numbers from
 * [LIVE_TRACK_BASE]: the core finds the server's track for each and sends the same ids back with `selectAudio`/`selectSubtitle`.
 */
class TvLiveEngine(private val context: Context,
                   /** Behind a proxy the forwarder fetches the channel with the own headers, as for a film. Without headers the address stays as it is. */
                   private val through: (String) -> String = { StreamForwarder.gemeinsam.address(it) },
                   /** "Mehrkanal-Ton (5.1)", asked before every load: off sends stereo out. */
                   private val multichannel: () -> Boolean) : PlayerEngine {
    /** Receives every event (set once, before the first load). */
    @Volatile var events: (PlayerEngineEvent) -> Unit = {}
    /** The picture surface, inside [frame]. */
    val surface = SurfaceView(context)
    /** The channel's own shape in the middle of the screen (tvOS `resizeAspect`, the film player's frame): the screen puts this view into the layout. */
    private val pictureFrame = AspectRatioFrameLayout(context).also { it.addView(surface, fullFrame()) }
    val frame = FrameLayout(context).also { it.addView(pictureFrame, fullFrame()) }
    private var captionFrame: AspectRatioFrameLayout? = null
    private var aspect: Float? = null
    private var fill = false
    /** Draws the subtitles: the screen creates it and stacks it between the scrim and the controls. */
    var captions: CaptionLayer? = null
        private set
    private var cues: List<Cue> = emptyList()
    private val audioDelay = DelayAudioProcessor()
    private var renderers: SwiftlyRenderersFactory? = null
    private var subtitleDelayMs = 0
    /** The device's sound decoder failed on this channel: FFmpeg takes the sound (read on the playback thread). */
    @Volatile private var ffmpegSoundFirst = false
    /** The screensaver stays away while a channel runs. */
    private val screen = ScreenKeep { on -> surface.keepScreenOn = on }

    private val main = Handler(Looper.getMainLooper())
    private var exo: ExoPlayer? = null
    private var attempt = 0
    private var openedUrl: String? = null
    private var first = false
    private val groups = mutableMapOf<Long, Tracks.Group>()
    private var tick: Runnable? = null

    private fun post(block: () -> Unit) { if (Looper.myLooper() == Looper.getMainLooper()) block() else main.post(block) }
    private fun emit(e: PlayerEngineEvent) {
        if (e !is PlayerEngineEvent.Clock) de.paulherter.swiftly.AppLog.writeOut("[LiveTV] engine event -> core: $e")
        events(e)
    }

    private fun fullFrame() = FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT, Gravity.CENTER)

    private fun shapeApply() {
        val mode = if (fill) AspectRatioFrameLayout.RESIZE_MODE_ZOOM else AspectRatioFrameLayout.RESIZE_MODE_FIT
        listOfNotNull(pictureFrame, captionFrame).forEach { f -> f.resizeMode = mode; aspect?.let { f.setAspectRatio(it) } }
    }

    /** The subtitles in the picture's own frame, so they keep to the picture as in the film player. */
    fun captionsMake(context: Context): FrameLayout {
        val layer = CaptionLayer(context)
        captions = layer
        layer.setCues(cues)
        val shaped = AspectRatioFrameLayout(context).also { it.addView(layer, fullFrame()); captionFrame = it }
        shapeApply()
        return FrameLayout(context).also { it.addView(shaped, fullFrame()) }
    }

    fun captionsDrop() { captions = null; captionFrame = null }

    private fun cuesSet(shown: List<Cue>) { cues = shown; captions?.setCues(shown) }
    private fun wakeUpdate() { val e = exo; screen.playing(e != null && liveKeepsAwake(e.playWhenReady, e.playbackState)) }

    private val listener = object : Player.Listener {
        override fun onCues(cueGroup: CueGroup) = cuesSet(cueGroup.cues)

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = wakeUpdate()

        override fun onPlaybackStateChanged(state: Int) {
            wakeUpdate()
            when (state) {
                Player.STATE_BUFFERING -> emit(PlayerEngineEvent.State(PlayerEngineState.Loading))
                Player.STATE_READY -> emit(PlayerEngineEvent.State(if (exo?.isPlaying == true) PlayerEngineState.Playing else PlayerEngineState.Paused))
                Player.STATE_ENDED -> emit(PlayerEngineEvent.State(PlayerEngineState.Ended))
                else -> {}
            }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (exo?.playbackState == Player.STATE_READY) emit(PlayerEngineEvent.State(if (isPlaying) PlayerEngineState.Playing else PlayerEngineState.Paused))
        }

        override fun onRenderedFirstFrame() {
            // Only a real decoded picture counts (video size known), as in the phone engine.
            val size = exo?.videoSize
            de.paulherter.swiftly.AppLog.writeOut("[LiveTV] engine onRenderedFirstFrame size=${size?.width}x${size?.height} state=${exo?.playbackState} pos=${exo?.currentPosition}")
            if (size == null || size.width <= 0 || size.height <= 0) return
            if (first) return
            first = true
            de.paulherter.swiftly.AppLog.writeOut("[LiveTV] first frame")
            emit(PlayerEngineEvent.FirstFrame)
            emit(PlayerEngineEvent.LoadFinished(attempt.toUInt()))
        }

        override fun onVideoSizeChanged(size: androidx.media3.common.VideoSize) {
            pictureAspect(size.width, size.height, size.pixelWidthHeightRatio)?.let { aspect = it; shapeApply() }
            emit(PlayerEngineEvent.VideoSize(size.width * size.pixelWidthHeightRatio.toDouble(), size.height.toDouble()))
        }

        override fun onPlayerError(error: PlaybackException) {
            de.paulherter.swiftly.AppLog.writeOut("[LiveTV] player error ${error.errorCodeName}")
            val p = exo
            if (p != null && liveSoundRetry(errorKindOf(error), ffmpegSoundFirst, ::ffmpegAudioDecodes)) {
                de.paulherter.swiftly.AppLog.writeOut("[LiveTV] sound decoder failed, FFmpeg takes the sound")
                ffmpegSoundFirst = true
                de.paulherter.swiftly.deviceSoundFailures.note(errorKindOf(error).audioMime)
                p.seekToDefaultPosition()
                p.prepare()
                return
            }
            screen.failed()
            emit(PlayerEngineEvent.LoadFailed(attempt.toUInt(), error.message ?: error.errorCodeName, error.errorCodeName))
        }

        override fun onTracksChanged(tracks: Tracks) {
            groups.clear()
            val audio = mutableListOf<PlayerTrack>(); val subs = mutableListOf<PlayerTrack>()
            var activeAudio: Long? = null; var activeSub: Long? = null
            var next = LIVE_TRACK_BASE
            for (g in tracks.groups) {
                if (g.type != C.TRACK_TYPE_AUDIO && g.type != C.TRACK_TYPE_TEXT) continue
                val f = g.getTrackFormat(0)
                val id = next++
                groups[id] = g
                val t = PlayerTrack(id, liveTrackCodec(f.sampleMimeType, f.codecs), f.language?.takeIf { it != C.LANGUAGE_UNDETERMINED }, f.label ?: "", f.channelCount.coerceAtLeast(0).toLong(),
                    f.selectionFlags and C.SELECTION_FLAG_DEFAULT != 0, f.selectionFlags and C.SELECTION_FLAG_FORCED != 0)
                if (g.type == C.TRACK_TYPE_AUDIO) { audio += t; if (g.isSelected) activeAudio = id } else { subs += t; if (g.isSelected) activeSub = id }
            }
            emit(PlayerEngineEvent.Tracks(audio, subs, activeAudio, activeSub))
        }
    }

    /** The sound output is fixed when the player is built: a changed setting builds a new one with the next channel. */
    private var multichannelBuilt = false
    private fun soundApply() {
        val wanted = multichannel()
        if (wanted != multichannelBuilt) playerDown()
        multichannelBuilt = wanted
    }

    private fun playerDown() { tick?.let { main.removeCallbacks(it) }; tick = null; exo?.release(); exo = null; renderers = null; groups.clear() }

    private fun renderersMake() = SwiftlyRenderersFactory(context, audioDelay, "auto", stereoDownmix = !multichannelBuilt).also {
        it.subtitleDelayMs = subtitleDelayMs; renderers = it
        it.setMediaCodecSelector(soundSelector({ ffmpegSoundFirst }))
    }

    private fun player(): ExoPlayer = exo ?: ExoPlayer.Builder(context, renderersMake()).setMediaSourceFactory(DefaultMediaSourceFactory(context)).build().also { p ->
        p.addListener(listener)
        p.setVideoSurfaceView(surface)
        exo = p
        // The clock: the core wants the engine's own position about four times a second.
        val r = object : Runnable { override fun run() {
            val e = exo ?: return
            if (e.isPlaying) { val s = e.currentPosition / 1000.0; emit(PlayerEngineEvent.Clock(s, s)) }
            main.postDelayed(this, 250)
        } }
        tick = r; main.postDelayed(r, 250)
    }

    override fun load(request: PlayerLoad) = post {
        // The same address again (a retry) keeps the attempt counter level with the core's; a new address starts at 1.
        if (openedUrl != request.url) { attempt = 0; openedUrl = request.url; ffmpegSoundFirst = false }
        attempt += 1
        first = false
        cuesSet(emptyList())
        de.paulherter.swiftly.AppLog.writeOut("[LiveTV] engine load attempt=$attempt live=${request.live != null} at=${android.net.Uri.parse(request.url).let { it.host + ":" + it.port + it.path }}")
        soundApply()
        val p = player()
        val headers = request.headers.associate { it.name to it.value }
        StreamForwarder.gemeinsam.hold(this)
        val address = through(request.url)
        val http = PlayerSources.of(address, headers)
        val item = MediaItem.fromUri(address)
        p.setMediaSource(channelSource(http, item) ?: DefaultMediaSourceFactory(context).setDataSourceFactory(http).createMediaSource(item))
        p.prepare()
        p.playWhenReady = true
        emit(PlayerEngineEvent.State(PlayerEngineState.Loading))
        val at = if (request.live != null) 0.0 else request.start ?: 0.0
        emit(PlayerEngineEvent.Clock(at, at))
    }

    override fun play() = post { exo?.play() }
    override fun pause() = post { exo?.pause() }
    override fun seek(seconds: Double) = post { exo?.seekTo((seconds * 1000).toLong()) }
    override fun setRate(tempo: Float) = post { exo?.setPlaybackSpeed(tempo) }
    override fun setVolume(percent: UByte) = post { exo?.volume = percent.toInt() / 100f }
    override fun setAudioDelay(milliseconds: Int) { audioDelay.wantedMs = milliseconds }
    override fun setSubtitleDelay(milliseconds: Int) = post { subtitleDelayMs = milliseconds; renderers?.subtitleDelayMs = milliseconds }
    override fun setFill(on: Boolean) = post { fill = on; shapeApply() }
    /** Zoom shows the whole picture here: on a 16:9 screen the sides of a film with burnt-in bars already touch the edge (scale 1). */
    override fun setPicture(mode: PlayerPictureMode) = setFill(mode == PlayerPictureMode.FILL)
    override fun place(rect: PlayerRect) {}
    override fun pip(command: PlayerPip) {}
    override fun liveEdge() = post { exo?.seekToDefaultPosition() }

    override fun selectAudio(serverIndex: Int): Boolean {
        if (!groups.containsKey(serverIndex.toLong())) return false
        post { groups[serverIndex.toLong()]?.let { g -> exo?.let { it.trackSelectionParameters = it.trackSelectionParameters.buildUpon().setOverrideForType(TrackSelectionOverride(g.mediaTrackGroup, 0)).build() } } }
        return true
    }

    override fun selectSubtitle(serverIndex: Int): PlayerSubtitleRoute {
        if (serverIndex >= 0 && !groups.containsKey(serverIndex.toLong())) return PlayerSubtitleRoute.UNSUPPORTED
        post {
            val e = exo ?: return@post
            val b = e.trackSelectionParameters.buildUpon()
            if (serverIndex < 0) b.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
            else groups[serverIndex.toLong()]?.let { g -> b.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false).setOverrideForType(TrackSelectionOverride(g.mediaTrackGroup, 0)) }
            e.trackSelectionParameters = b.build()
        }
        return PlayerSubtitleRoute.CUES
    }

    override fun stop(resetDisplay: Boolean) = post { exo?.stop(); StreamForwarder.gemeinsam.letGo(this); openedUrl = null; cuesSet(emptyList()); screen.failed() }

    /** Ends the player for good (the screen is gone). */
    fun release() = post { playerDown(); StreamForwarder.gemeinsam.letGo(this); cuesSet(emptyList()); screen.failed() }
}
