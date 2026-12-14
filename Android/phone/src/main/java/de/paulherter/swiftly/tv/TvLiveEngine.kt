package de.paulherter.swiftly.tv

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.view.SurfaceView
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import de.paulherter.swiftly.rustcore.PlayerEngine
import de.paulherter.swiftly.rustcore.PlayerEngineEvent
import de.paulherter.swiftly.rustcore.PlayerEngineState
import de.paulherter.swiftly.rustcore.PlayerLoad
import de.paulherter.swiftly.rustcore.PlayerPictureMode
import de.paulherter.swiftly.rustcore.PlayerPip
import de.paulherter.swiftly.rustcore.PlayerRect
import de.paulherter.swiftly.rustcore.PlayerSubtitleRoute
import de.paulherter.swiftly.rustcore.PlayerTrack

/**
 * **The core's engine for Live TV on Android TV: Media3 behind the `PlayerEngine` seam** (the Apple twin is
 * `CoreAetherPort` + `PlayerEngineDriver`). Commands arrive on any thread and return at once; they run on the main
 * thread. Everything the engine learns goes back as `PlayerEngineEvent`s through [events]; nothing is decided here
 * (titles, retries, failure texts are the core's). Track ids are the player's own running numbers: the core's
 * `selectAudio`/`selectSubtitle` indices are the ids sent with the `Tracks` event.
 */
class TvLiveEngine(private val context: Context) : PlayerEngine {
    /** Receives every event (set once, before the first load). */
    @Volatile var events: (PlayerEngineEvent) -> Unit = {}
    /** The picture surface: the screen puts this view into the layout. */
    val surface = SurfaceView(context)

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

    private val listener = object : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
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
            emit(PlayerEngineEvent.VideoSize(size.width * size.pixelWidthHeightRatio.toDouble(), size.height.toDouble()))
        }

        override fun onPlayerError(error: PlaybackException) {
            de.paulherter.swiftly.AppLog.writeOut("[LiveTV] player error ${error.errorCodeName}")
            emit(PlayerEngineEvent.LoadFailed(attempt.toUInt(), error.message ?: error.errorCodeName, error.errorCodeName))
        }

        override fun onTracksChanged(tracks: Tracks) {
            groups.clear()
            val audio = mutableListOf<PlayerTrack>(); val subs = mutableListOf<PlayerTrack>()
            var activeAudio: Long? = null; var activeSub: Long? = null
            var next = 0L
            for (g in tracks.groups) {
                if (g.type != C.TRACK_TYPE_AUDIO && g.type != C.TRACK_TYPE_TEXT) continue
                val f = g.getTrackFormat(0)
                val id = next++
                groups[id] = g
                val t = PlayerTrack(id, f.sampleMimeType ?: "", f.language, f.label ?: "", f.channelCount.coerceAtLeast(0).toLong(),
                    f.selectionFlags and C.SELECTION_FLAG_DEFAULT != 0, f.selectionFlags and C.SELECTION_FLAG_FORCED != 0)
                if (g.type == C.TRACK_TYPE_AUDIO) { audio += t; if (g.isSelected) activeAudio = id } else { subs += t; if (g.isSelected) activeSub = id }
            }
            emit(PlayerEngineEvent.Tracks(audio, subs, activeAudio, activeSub))
        }
    }

    private fun player(): ExoPlayer = exo ?: ExoPlayer.Builder(context).setMediaSourceFactory(DefaultMediaSourceFactory(context)).build().also { p ->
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
        if (openedUrl != request.url) { attempt = 0; openedUrl = request.url }
        attempt += 1
        first = false
        de.paulherter.swiftly.AppLog.writeOut("[LiveTV] engine load attempt=$attempt live=${request.live != null} at=${android.net.Uri.parse(request.url).let { it.host + ":" + it.port + it.path }}")
        val p = player()
        val headers = request.headers.associate { it.name to it.value }
        val http = DefaultHttpDataSource.Factory().setUserAgent("Swiftly").setAllowCrossProtocolRedirects(true).setDefaultRequestProperties(headers)
        p.setMediaSource(DefaultMediaSourceFactory(context).setDataSourceFactory(http).createMediaSource(MediaItem.fromUri(request.url)))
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
    override fun setAudioDelay(milliseconds: Int) {}
    override fun setSubtitleDelay(milliseconds: Int) {}
    override fun setFill(on: Boolean) = post {
        exo?.videoScalingMode = if (on) C.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING else C.VIDEO_SCALING_MODE_SCALE_TO_FIT
    }
    /** Zoom (cutting burnt-in bars) is not on Android yet: only the fill mode crops. */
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

    override fun stop(resetDisplay: Boolean) = post { exo?.stop(); openedUrl = null }

    /** Ends the player for good (the screen is gone). */
    fun release() = post { tick?.let { main.removeCallbacks(it) }; exo?.release(); exo = null }
}
