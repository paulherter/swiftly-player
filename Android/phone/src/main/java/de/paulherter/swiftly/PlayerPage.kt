package de.paulherter.swiftly

import de.paulherter.swiftly.design.SwiftlyVisibility
import androidx.compose.ui.layout.boundsInWindow
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.rustcore.host.CoreWords
import de.paulherter.swiftly.rustcore.legacyEpisodeCardWidth
import de.paulherter.swiftly.rustcore.PlayerStartVeil
import de.paulherter.swiftly.rustcore.PlayerStartVeilEvent
import de.paulherter.swiftly.rustcore.playerMidFailure
import de.paulherter.swiftly.rustcore.playerStartFailure
import de.paulherter.swiftly.rustcore.playerStartTimeoutSeconds
import de.paulherter.swiftly.rustcore.playerStartVeilStep
import de.paulherter.swiftly.rustcore.legacyEpisodeCard
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.rustcore.SubtitleSearchIntent
import de.paulherter.swiftly.rustcore.SubtitleSearchPhase
import de.paulherter.swiftly.rustcore.SubtitleSearchVm
import de.paulherter.swiftly.rustcore.subtitleSearchOffered
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import android.app.Activity
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.flow.first
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ActivityInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.net.Uri
import android.os.SystemClock
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.animation.core.LinearEasing
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.semantics.onClick
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.SwiftlyFadeLayer
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.LocalSwiftlyPageOwnsErrorGlow
import de.paulherter.swiftly.design.parts.SwiftlyBackdropMode
import de.paulherter.swiftly.design.parts.SwiftlyPageBackdrop
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyBadge
import de.paulherter.swiftly.design.parts.SwiftlyBadgeKind
import de.paulherter.swiftly.design.parts.SwiftlyCloseButton
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSkipPill
import de.paulherter.swiftly.design.parts.SwiftlyPlayerNextCard
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSheetBar
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSheetTabs
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSheetTab
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSheetDrop
import de.paulherter.swiftly.design.parts.SwiftlyTile
import de.paulherter.swiftly.design.parts.SwiftlyTileMode
import de.paulherter.swiftly.design.parts.SwiftlyTileSize
import de.paulherter.swiftly.design.parts.SwiftlyTileMetrics
import de.paulherter.swiftly.design.parts.SwiftlyPlayerFullMenu
import de.paulherter.swiftly.design.parts.SwiftlyMenuNavigator
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook
import androidx.compose.foundation.lazy.items
import androidx.compose.ui.layout.onGloballyPositioned
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.request.bitmapConfig
import coil3.toBitmap
import android.content.Intent
import androidx.core.content.ContextCompat
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.text.font.FontFamily
import java.util.Locale
import kotlin.math.roundToInt
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.layout.Layout
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.graphics.asImageBitmap
import android.content.res.Configuration
import androidx.compose.ui.layout.ContentScale
import androidx.compose.foundation.Image

/** What to play and from where (iOS `PlayRequest`). `since == null` starts from the beginning. */
data class PlayRequest(val id: String, val since: Double?,
                       /** The version the user picked when a title has several (`MediaSource.id`); empty = the best one. */
                       val sourceID: String = "",
                       /** The top bar's facts the tapping page already has (`kopf` of the core's page answer, same keys as `playSeed`): the player shows title, meta and the Folgen slot from frame 1 even with no stored copy. */
                       val head: String? = null,
                       /** Rebuilt after process death: the title is loaded at its position and waits for the viewer (`startsPaused`). */
                       val restored: Boolean = false)

/** The request a player rebuilt after process death resumes from (`PlayerActivity.againRecord`); an offset under a second means the start. */
internal fun restoredPlayRequest(id: String, offset: Double, sourceID: String): PlayRequest =
    PlayRequest(id, offset.takeIf { it > 1 }, sourceID, restored = true)

/** Nobody asked for this start (the process was killed and Android rebuilt the player): load it, do not play it. */
internal fun startsPaused(w: PlayRequest): Boolean = w.restored

/** Decoded trickplay sheets are stored as RGB_565 (2 bytes a pixel, video has no alpha). */
internal const val TRICKPLAY_BYTES_PER_PIXEL = 2
/** A tile is never decoded wider than this; the seek preview is smaller than that on every screen. */
internal const val TRICKPLAY_TILE_WIDTH_MAX = 240
/** All sheets in memory together; the newest one always stays. */
internal const val TRICKPLAY_BUDGET_BYTES = 16L * 1024 * 1024

internal fun trickplayBytes(width: Int, height: Int): Long = width.toLong() * height * TRICKPLAY_BYTES_PER_PIXEL

/** The size a whole sheet is decoded at: tiles at most [maxTileWidth] wide, never scaled up. */
internal fun trickplaySheetTarget(detail: TrickplayDetail, maxTileWidth: Int = TRICKPLAY_TILE_WIDTH_MAX): Pair<Int, Int> {
    val full = detail.width * detail.tilesWide to detail.height * detail.tilesUp
    if (detail.width <= maxTileWidth || detail.width <= 0) return full
    val scale = maxTileWidth.toDouble() / detail.width
    return maxOf(1, (full.first * scale).toInt()) to maxOf(1, (full.second * scale).toInt())
}

data class TileRect(val x: Int, val y: Int, val width: Int, val height: Int)

/** Where [tile] sits in a sheet decoded at [decodedWidth] x [decodedHeight] (the decoder may not hit the target exactly). */
internal fun TrickplayDetail.tileRect(tile: TrickplayDetail.Tile, decodedWidth: Int, decodedHeight: Int): TileRect {
    val sx = decodedWidth.toDouble() / (width * tilesWide)
    val sy = decodedHeight.toDouble() / (height * tilesUp)
    val x = minOf((tile.x * sx).toInt(), decodedWidth - 1).coerceAtLeast(0)
    val y = minOf((tile.y * sy).toInt(), decodedHeight - 1).coerceAtLeast(0)
    return TileRect(x, y, minOf((tile.width * sx).toInt().coerceAtLeast(1), decodedWidth - x), minOf((tile.height * sy).toInt().coerceAtLeast(1), decodedHeight - y))
}

/** An insertion-ordered cache that drops the oldest entries while the sum of `sizeOf` is over `limit`; the newest always stays. */
class ByteBudgetCache<K, V>(private val limit: Long, private val sizeOf: (V) -> Long) {
    private val map = LinkedHashMap<K, V>()
    var bytes = 0L; private set
    operator fun get(key: K): V? = map[key]
    operator fun set(key: K, value: V) {
        map.remove(key)?.let { bytes -= sizeOf(it) }
        map[key] = value; bytes += sizeOf(value)
        while (bytes > limit && map.size > 1) { val oldest = map.keys.first(); bytes -= sizeOf(map.remove(oldest)!!) }
    }
    fun clear() { map.clear(); bytes = 0L }
}

/** Result of `Kern.playbackOpen`: the stream URL and the footer lines. */
data class PlayPlan(val url: String, val lossless: Boolean, val method: String, val title: String,
                     val subtitle: String, val next: Boolean,
                     val series: String? = null, val abbreviation: String? = null, val image: String? = null,
                     val fileRow: String? = null,
                     // For the player header (iOS `titleLine`/`metaText`) and the episode layer.
                     val itemId: String = "", val episode: Boolean = false, val seriesIdentifier: String? = null,
                     val seasonIdentifier: String? = null,
                     val headerLine: String = "", val seasonNr: Int? = null, val episodeNr: Int? = null,
                     val secondaryLine: String? = null,
                     /** Section boundaries in seconds, drawn as notches on the seek bar. */
                     val marks: List<Double> = emptyList(),
                     /** Open with the software decoder right away (`PlaybackPlan.softwareDecoder`, MPEG-4 Part 2). */
                     val softwareDecoder: Boolean = false,
                     /** The next episode for the card: name, short code, still image. */
                     val nextEpisode: CardsEpisode? = null,
                     /** Image for the handover card when the still frame is black (`TakeoverModel.cardImageURL`). */
                     val cardImage: String? = null,
                     /** Dolby Vision profile of an unchanged file (0: unknown), otherwise `null` (`PlayerEngine`). */
                     val dolbyVision: Int? = null,
                     /** Codec of the default audio track (`eac3`, `truehd` …); `""` without sound, `null` if unknown. */
                     val audioCodec: String? = null)

/** Manual track choice per series or movie; same keys as `TrackMemory` in the package. */
internal const val AUDIO_JE_TITLE = "tonJeTitel"
private const val UT_JE_TITLE = "utJeTitel"
/** The subtitle offset per title (title id to milliseconds), kept like the track choices. */
private const val UT_OFFSET_JE_TITLE = "utVersatzJeTitel"

/** The header facts of `playSeed` (no stream yet): a plan without a URL, used only for the top bar. */
internal fun playSeedRead(json: String): PlayPlan? = runCatching {
    JSONObject(json).let { o ->
        PlayPlan("", false, "", o.optString("titel"), o.optString("untertitel"), false,
            o.optString("serie").takeIf { !o.isNull("serie") }, null, null, null,
            o.optString("itemId"), o.optBoolean("episode"), o.optString("serieId").takeIf { !o.isNull("serieId") },
            o.optString("staffelId").takeIf { !o.isNull("staffelId") }, o.optString("kopfzeile"),
            if (o.isNull("staffelNr")) null else o.optInt("staffelNr"), if (o.isNull("folgeNr")) null else o.optInt("folgeNr"),
            o.optString("nebenzeile").takeIf { !o.isNull("nebenzeile") })
    }
}.getOrNull()

internal fun playPlanRead(json: String) = JSONObject(json).let { o ->
    PlayPlan(o.getString("url"), o.optBoolean("lossless"), o.optString("methode"), o.optString("titel"),
              o.optString("untertitel"), o.optBoolean("naechste"),
              o.optString("serie").takeIf { !o.isNull("serie") }, o.optString("kuerzel").takeIf { !o.isNull("kuerzel") },
              o.optString("bild").takeIf { !o.isNull("bild") },
              o.optString("dateizeile").takeIf { !o.isNull("dateizeile") },
              o.optString("itemId"), o.optBoolean("episode"), o.optString("serieId").takeIf { !o.isNull("serieId") },
              o.optString("staffelId").takeIf { !o.isNull("staffelId") },
              o.optString("kopfzeile"),
              if (o.isNull("staffelNr")) null else o.optInt("staffelNr"),
              if (o.isNull("folgeNr")) null else o.optInt("folgeNr"),
              o.optString("nebenzeile").takeIf { !o.isNull("nebenzeile") },
              o.optJSONArray("marken")?.let { a -> (0 until a.length()).map { a.getDouble(it) } }.orEmpty(),
              o.optBoolean("softwareDekoder"),
              o.optJSONObject("naechsteFolge")?.let { n ->
                  CardsEpisode(n.getString("id"), n.optString("name"), n.optString("kuerzel"), n.fieldText("bild"))
              },
              if (o.has("kartenbild")) o.fieldText("kartenbild") else null,
              if (o.has("dolbyVision") && !o.isNull("dolbyVision")) o.getInt("dolbyVision") else null,
              if (o.has("audioCodec") && !o.isNull("audioCodec")) o.getString("audioCodec") else null)
}

/** What the delay row shows: text and limits from `Delay` in the package (phone and TV). */
internal data class DelayDisplay(val text: String, val isNull: Boolean, val atStart: Boolean, val atEnd: Boolean)

internal fun delayDisplay(milliseconds: Int): DelayDisplay =
    JSONObject(KernRules.delayState(milliseconds.toLong())).let {
        DelayDisplay(it.getString("text"), it.getBoolean("istNull"), it.getBoolean("amAnfang"), it.getBoolean("amEnde"))
    }

/** Trickplay data for the current playback; same math as `Trickplay` in the package. */
data class TrickplayDetail(val width: Int, val height: Int, val tilesWide: Int, val tilesUp: Int,
                           val count: Int, val interval: Int) {
    data class Tile(val sheet: Int, val x: Int, val y: Int, val width: Int, val height: Int)

    /** n = ms / interval, sheet = n / (columns × rows); see `Trickplay.tile(seconds:)`. */
    fun tile(seconds: Double): Tile? {
        val jeSheet = tilesWide * tilesUp
        if (interval <= 0 || jeSheet <= 0 || count <= 0 || width <= 0 || height <= 0 || !seconds.isFinite()) return null
        val ms = maxOf(seconds, 0.0) * 1000
        val n = minOf((ms / interval).toInt(), count - 1)
        val slot = n % jeSheet
        return Tile(n / jeSheet, (slot % tilesWide) * width, (slot / tilesWide) * height, width, height)
    }
}

private fun trickplayDetailRead(json: String): TrickplayDetail? = JSONObject(json).let { o ->
    if (!o.has("breite")) return null
    TrickplayDetail(o.getInt("breite"), o.getInt("hoehe"), o.getInt("kachelnBreit"), o.getInt("kachelnHoch"),
                    o.getInt("anzahl"), o.getInt("intervall"))
}

/**
 * Loads the seasons and the current season's episodes into the series page's caches (iOS
 * `EpisodesLayer.preload`), so the episode layer is ready on open. Same caches as `SeriesPage.kt`
 * (`app.seriesCache`/`app.episodesCache`), so jumping to the series page loads nothing twice.
 */
internal suspend fun episodesPreload(app: SwiftlyApplication, seriesIdentifier: String, seasonIdentifier: String?) {
    try {
        val series = seriesForPlayer(app, seriesIdentifier)
        val seasons = series.playerSeasons
        if (seasons.isEmpty()) return
        val season = seasons.firstOrNull { it.id == seasonIdentifier } ?: seasons.firstOrNull { it.id == series.selected } ?: seasons.first()
        val episodes = episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(seriesIdentifier, season.id).await() })
        app.episodesCache[season.id] = episodes
    } catch (e: CancellationException) { throw e } catch (_: Exception) {}
}

/**
 * The player's episode strip from the series page's cached rows: without placeholders for missing episodes
 * ("Fehlende Folgen zeigen"), the same rule as the core's `playerEpisodes`, which the player fetches. The player
 * never writes its rows into `app.episodesCache`, so the series page keeps its placeholders. Also used by `tv/TvPlayer.kt`.
 */
internal fun playerStrip(cached: List<Episode>?): List<Episode>? = cached?.filterNot { it.missing }

/** 1:23:45 or 23:45, with tabular digits so the line does not jitter while running. Also used by `tv/TvPlayer.kt`. */
internal fun timeText(seconds: Double): String {
    val s = seconds.coerceAtLeast(0.0).toLong()
    val h = s / 3600
    val m = (s % 3600) / 60
    val r = s % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, r) else "%d:%02d".format(m, r)
}

internal tailrec fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}

/**
 * The playback **mechanics** without any UI: build VLC, open, poll the clock (`Kern.playbackTick`),
 * apply remote commands, set tracks, report to the server, run the media session.
 *
 * Shared by `PlayerPage` (phone) and `tv/TvPlayer.kt` (TV, mirrors tvOS `PlayerScreen`) so the rules
 * exist once. Pure screen concerns (control visibility, swipe gestures, which sheet is open) stay in the
 * composables: that is where phone and TV may differ (input method).
 */
class PlayItem(
    private val app: SwiftlyApplication,
    private val context: Context,
    private val run: CoroutineScope,
    private val jerk: (Jerk) -> Unit = {},
) {
    /** The subtitle look is read when the player page is created; a look that changes later (sync) follows at once. */
    val look = app.settings.subtitleLook
    /** Media3 (ExoPlayer) is the only engine (`PlayerEngine`). */
    val player = PlayerEngine(context, app.isTv, look)
    init {
        player.followLook(app.settings, run)
    }
    val session = MediaSession(context, "Swiftly")

    // MARK: Threads: `PlayerEngine` posts every call to the main thread itself; these helpers only keep the names.

    @Volatile private var removed = false
    /** The player is there and accepts calls. */
    val playerFree: Boolean get() = !removed

    /** Runs the block (the engine marshals to the main thread). `false` if the player is already torn down. */
    private fun onPlayer(was: String, block: () -> Unit): Boolean {
        if (removed) return false
        try { block() } catch (e: Exception) { AppLog.writeOut("[Player] $was gescheitert: ${e.javaClass.simpleName}") }
        return true
    }

    /** Same as `onPlayer`; kept for the many call sites that ran behind a queue before. */
    private fun nowOrAfter(was: String, block: () -> Unit) { onPlayer(was, block) }

    /** Stop the stream. */
    private fun stopNow(reason: String) {
        player.stopMedia3()
    }

    /** Stop from outside (TV: Home, sleep timer) without waiting for a running stop. */
    fun halt() { comeBack.staysStill(); nowOrAfter("Pause") { player.pause() } }

    /** Home paused it ([homePause], TV only): nothing starts the title again until Play. */
    private var homeHeld = false
    /** The stream has to be opened again, which waits for Play while [homeHeld]. */
    private var rebuildOwed = false
    /**
     * **A pause that does not come from the picture's own button** (call, headphones, lock screen, dashboard, handing over). Between a break
     * and the page the engine rests: `isPlaying` is false there although the title goes on once the network is back, so the wish decides.
     */
    private fun quiet() { comeBack.staysStill(); if (player.wantsPlay) player.pause() }
    /** Pause from the lock screen or the dashboard; in a group it stays a request to everyone. */
    private fun pauseAsked() {
        when {
            player.isPlaying -> toggle()
            inGroup -> { comeBack.staysStill(); if (player.wantsPlay && !midFailed) app.rk.syncPlayPleaseToggle(true) }
            else -> halt()
        }
    }
    /** Whether sound comes or would come by itself: playing, waiting for data, or paused only by a short loss of the audio focus. */
    val playsByItself: Boolean get() = player.isPlaying || focusPause || startVeil == PlayerStartVeil.OPENING || (imageFree && !midFailed && player.wantsPlay)
    /** Whether the next press of play/pause pauses (TV). */
    val playsOn: Boolean get() = de.paulherter.swiftly.tv.TvPlayerRules.playsOn(imageFree, running, player.wantsPlay, atFileEnd)
    /** The app is off the screen (TV only, [screenLeft]). */
    private var away = false
    fun screenLeft() { away = true; comeBack.staysStill() }
    /** Back on the screen: whether the title stands paused because of Home. */
    fun screenBack(): Boolean { away = false; return homeHeld }
    /** **Home on TV**: paused until Play. Neither the audio focus nor the network coming back starts it behind the home screen, nor a title still opening. */
    fun homePause() {
        homeHeld = true; focusPause = false; focusGate.userChose()
        // A rebuild on its way waits for Play too: until then nothing is loading.
        if (restoring) { restoring = false; waitsNetwork = false; rebuildOwed = true }
        halt()
    }

    /** Play on exactly here (no step back), e.g. after a held-key seek has jumped. */
    fun playOn() = nowOrAfter("Weiter") { playHere() }
    /** Every way to go on that is not [resume]: a stream owed a new opening gets it now. */
    private fun playHere() { if (rebuildOwed) midAgain() else player.play() }

    var plan by mutableStateOf<PlayPlan?>(null); private set
    /** The top bar's facts (title, meta, episode) from the core's stored copy, there from the first frame; the plan replaces it (`PlayerPage`). */
    var seed by mutableStateOf<PlayPlan?>(null)
    var running by mutableStateOf(false); private set
    var position by mutableDoubleStateOf(0.0); private set
    var duration by mutableDoubleStateOf(0.0); private set
    var imageFree by mutableStateOf(false); private set
    /**
     * **Where the start stands**: opening, picture shown, or failed (error before the first picture, or none within the core's
     * start timeout). One state from the core (`playerStartVeilStep`), not a "failed" flag next to `imageFree`.
     * Failed shows "Das startet nicht" with retry and close (`PlayerPage`, `TvPlayer`).
     */
    var startVeil by mutableStateOf(PlayerStartVeil.OPENING); private set
    private var startedAt = SystemClock.elapsedRealtime()
    /** When "Erneut versuchen" was pressed for this title, null once a title opens afresh. */
    private var retriedAt: Long? = null
    private fun startMoves(event: PlayerStartVeilEvent) {
        val next = playerStartVeilStep(startVeil, event)
        val pressed = retriedAt
        if (event == PlayerStartVeilEvent.RETRY) retriedAt = SystemClock.elapsedRealtime()
        else if (next == PlayerStartVeil.FAILED && startVeil != next && pressed != null) {
            // The refusal can be back within a few frames: the same page stood there again and the button looked dead. The loader shows first.
            val left = retryLoaderLeft(pressed, SystemClock.elapsedRealtime())
            if (left > 0) { run.launch { delay(left); if (retriedAt == pressed) startMoves(event) }; return }
        }
        if (next != startVeil) { AppLog.writeOut("[Player] Start $startVeil -> $next ($event)"); startVeil = next; if (next == PlayerStartVeil.FAILED) screenKeep.failed() }
        cardsSwitch = cardAfterStart(cardsSwitch, next)
    }
    private val opening = TitleOpening()
    /** Counts up when the title is to be opened anew: the player's effect runs [openAndTick] again. */
    val openTry: Int get() = opening.tries
    /**
     * **This device cannot decode the picture and the server gave no conversion.** Both error pages then name that instead of the connection, and
     * "Erneut versuchen" asks the server for a conversion again: the same file would only be refused once more.
     */
    var formatRefused by mutableStateOf(false); private set
    /** "Erneut versuchen": same title, same position, fresh setup (`startNewTry` on Apple). */
    fun startAgain() {
        // The server gave no plan and the tick never ran: ask again from the beginning ([openAndTick]).
        if (opening.again()) {
            AppLog.writeOut("[Player] Öffnen erneut versucht")
            homeHeld = false; hint = null
            startMoves(PlayerStartVeilEvent.RETRY)
            startedAt = SystemClock.elapsedRealtime()
            return
        }
        val p = plan ?: return
        homeHeld = false; rebuildOwed = false
        AppLog.writeOut("[Player] Start erneut versucht")
        startMoves(PlayerStartVeilEvent.RETRY)
        startedAt = SystemClock.elapsedRealtime()
        hint = null
        showsImage[0] = false
        // The core answers "gone" by its time limit alone, and that limit may be over by now: this start is uncovered by a picture or a running
        // clock only. Without this a retry that was refused again ended in a black player instead of its page.
        veilOwed = true
        val converted = p.method == "Transcode"
        val sound = p.audioCodec?.let { EngineChoice.audioMime(it) }
        // Refused again on the new way, the title goes on to the server's conversion by itself (`errorStep`).
        val path = if (converted) RetryPath.Same else retryPath(player.lastError, player.tracksArrived, ffmpegAudioTried || deviceSoundFailures.knows(sound),
            player.ffmpegDecodes(sound), softwareDecoder)
        AppLog.writeOut("[Player] neuer Weg: $path")
        when (path) {
            RetryPath.Same -> {}
            RetryPath.FfmpegSound -> { ffmpegAudioTried = true; player.ffmpegAudioPrefer(true) }
            RetryPath.SoftwarePicture -> softwareDecoder = true
            RetryPath.Device -> { ffmpegAudioTried = false; player.ffmpegAudioPrefer(false); softwareDecoder = p.softwareDecoder }
        }
        if (formatRefused && path != RetryPath.SoftwarePicture) { run.launch { decoderRetry(position) }; return }
        run.launch { mediaOpen(p.url, position.takeIf { it > 1 }) }
    }
    /** The stream broke off after the first picture and nothing brought it back (iOS `phase == .failed`): the page over the last picture, on every device. */
    var midFailed by mutableStateOf(false); private set
    /** Playback gave up after the first picture: the page over the last picture. [comesBack]: it goes on by itself once the server answers. */
    private fun midGivesUp(comesBack: Boolean) {
        AppLog.writeOut("[Player] Wiedergabe abgerissen bei ${lastGoodPoint.toInt()} s")
        comeBack.brokeOff(comesBack)
        midFailed = true
        screenKeep.failed()
    }
    /**
     * **The stream brings no picture any more** (F-283): the engine rests, the time stays where the last picture or the jump was, and the
     * page offers to try again. A clock that ran on without a picture was never played.
     */
    private fun streamGivesUp(reason: String) {
        if (midFailed) return
        AppLog.writeOut("[Netz] $reason: aufgegeben")
        restoring = false; waitsNetwork = false; pictureMissing = false
        val wanted = player.wantsPlay
        pictureWait.rest()
        stopNow("aufgegeben")
        running = false; buffers = false
        position = lastGoodPoint
        midGivesUp(comesBack = wanted)
    }
    private var comeBack = ComeBack()
    private var serverAsked: kotlinx.coroutines.Job? = null
    private fun comeBackDue(): Boolean = comeBack.due(
        if (midFailed) ComeBack.Shown.BROKEN else if (player.isPlaying && !restoring && pictureWait.counts(SystemClock.elapsedRealtime())) ComeBack.Shown.PLAYS
        else ComeBack.Shown.OTHER, SystemClock.elapsedRealtime() / 1000.0)
    /** Whether anyone can be looking: behind a locked screen or another app nothing starts by itself, in the small window it does. */
    private fun watched(): Boolean = (context.activity() as? androidx.lifecycle.LifecycleOwner)?.lifecycle?.currentState
        ?.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED) != false
    /** Once per tick: **a film whose stream broke off plays on where it was once its server answers again** ([ComeBack], F-651). */
    private fun comeBackCheck() {
        val p = plan ?: return
        if (ended[0] || fromSlab() || !comeBackDue() || !watched() || serverAsked?.isActive == true) return
        serverAsked = run.launch {
            val answers = withContext(Dispatchers.IO) { StreamServer.answers(p.url) }
            // Asked again after the answer: meanwhile the viewer may have paused, closed or pressed the button.
            if (!answers || ended[0] || switches || plan !== p || !comeBackDue() || !watched()) return@launch
            comeBack.tried(SystemClock.elapsedRealtime() / 1000.0)
            AppLog.writeOut("[Player] Server antwortet wieder: der Film läuft von selbst weiter ab ${lastGoodPoint.toInt()} s")
            midAgain()
        }
    }
    /** The time that counts while the stream brings nothing: the last picture's, or the jump's. */
    private val timeHeld: Boolean get() = restoring || rebuildOwed || midFailed || (imageFree && !fromSlab() && !pictureWait.counts(SystemClock.elapsedRealtime()))
    /** "Erneut versuchen" on that page: loads again at the last good second (iOS `midRetry`). */
    fun midAgain() {
        val p = plan ?: return
        homeHeld = false; rebuildOwed = false
        AppLog.writeOut("[Player] Wiedergabe erneut versucht ab ${lastGoodPoint.toInt()} s")
        midFailed = false
        hint = null
        if (formatRefused) { run.launch { decoderRetry(lastGoodPoint) }; return }
        // A download has no stream to watch; for a stream the watch clears it once the clock runs again.
        restoring = !fromSlab()
        end[0] = false
        tracksPostLayout = true
        powerGuardBackSet()
        pictureWait.restart(SystemClock.elapsedRealtime(), jump = false)
        run.launch {
            stopNow("Neuversuch")
            app.rk.playbackPoint(lastGoodPoint)
            mediaOpen(p.url, lastGoodPoint.takeIf { it > 1 })
        }
    }
    var offeringArt by mutableStateOf(CoreWords.Angebot.NOBODY); private set
    var offeringPost by mutableStateOf<Double?>(null); private set
    var offerText by mutableStateOf(""); private set
    /**
     * **The overlay without controls** (`OfferingLayer` in the package, stage 3): `nothing`, `button` or
     * `card`. With `card` the countdown runs, `countdown` from 0 to 1.
     */
    var overlay by mutableStateOf(CoreWords.Einblendung.NOTHING); private set
    var countdown by mutableDoubleStateOf(0.0); private set
    var countdownRest by mutableIntStateOf(0); private set
    var countdownLength by mutableDoubleStateOf(7.0); private set
    /** Fill (0..1) of the skip button's countdown with "skip intro and outro automatically"; null without it. */
    var buttonCountdown by mutableStateOf<Double?>(null); private set
    /**
     * **After a seek the card's fill starts over** (`layer.jumped()`, iOS `fillClock = FillClock()`).
     * Counted so the display restarts instead of continuing.
     */
    var fillNew by mutableIntStateOf(0); private set

    // MARK: Next-episode card C: timings and sizes come from the core.

    /** Sizes, springs and timings of the card, for phone or TV (`Kern.episodeCard`). */
    val cardsMetrics: CardsMetrics by lazy { CardsMetrics.read(legacyEpisodeCard(app.isTv), app.isTv) }
    /**
     * **The card is zooming into the picture.** Held from the start so it does not vanish with the offer
     * that the episode change removes (`CardsSwitch`).
     */
    var cardsSwitch by mutableStateOf<CardsSwitch?>(null); private set

    /** After the zoom (or its failure): everything back, no motion. */
    fun cardCleanUp() { cardsSwitch = null }

    /**
     * Applies the UI with the **intended** control visibility (`OfferingLayer.controls`): opening cancels
     * the "next episode" card. "Skip intro" stays six seconds of playback without controls, then only
     * with them. The overlay therefore returns immediately, not on the next tick. On TV focus then
     * goes to the idle surface (`TvPlayer`).
     */
    /**
     * Someone is there (a touch or key): the core's chain of automatic episodes starts again. **Not while the chain is
     * held** ("Schaust du noch?" is on screen): showing the controls or moving focus is not a yes; only Play is ([playPressed]).
     */
    fun present() { if (!chainHeld) app.rk.playbackPresent() }
    /** The core holds the chain of automatic episodes (`schaustDuNoch` of the tick); the player is paused with its controls. */
    var chainHeld by mutableStateOf(false); private set
    /** Bumps once per hold: the TV player moves focus to Play on it. */
    var chainHeldCount by mutableIntStateOf(0); private set
    /** The core says the hint line stays until an answer (`hinweisBleibt`): phone and TV time hints out by this one rule ([HintTimer]). */
    var hintStays by mutableStateOf(false); private set
    /** Bumps when a seek ended the hold (`weiterspielen`): the shells keep their controls up. */
    var holdReleasedCount by mutableIntStateOf(0); private set
    /** The core's word on the held chain, from the tick and from a seek (`jumpReported`): one place for both shells. */
    fun holdAdopt(answer: JSONObject) {
        hintStays = answer.optBoolean("hinweisBleibt")
        if (answer.optBoolean("weiterspielen")) {
            AppLog.writeOut("[Kette] Sprung beendet das Halten, spielt weiter")
            chainHeld = false; hint = null; holdReleasedCount++
            resume()
        }
    }
    /** Play pressed while the chain is held: someone is there, the core lets the held episode hand over. */
    fun playPressed() { if (!chainHeld) return; AppLog.writeOut("[Kette] weiter"); chainHeld = false; hint = null; app.rk.playbackPresent() }
    /** Play as a wish of its own, not a toggle (the TV's OK and its play key). */
    fun playWanted() = playAnswered(chainHeld, handOver = ::playPressed, goOn = ::resume)
    fun controlsChanged(opened: Boolean) {
        present()
        overlay = app.rk.controlsChanged(opened)
    }
    var hint by mutableStateOf<String?>(null)
    var techFixed by mutableStateOf<List<TechRow>>(emptyList()); private set
    var techLive by mutableStateOf<JSONObject?>(null); private set
    var picture by mutableStateOf(pictureMode(app.store.rememberValue("bildformat"), app.store.rememberValue("bildfuellend"))); private set
    // The remembered picture format goes to the engine before the first picture (iOS and tvOS `pictureFormat(PictureModeStore.load())`).
    init { player.pictureSet(picture) }
    /**
     * **Whether VLC is buffering although it should be playing.** Counterpart to `stalls` in
     * `Sources/tvOS/PlayerScreen.swift`: VLCKit on Apple has no `Buffering` event, so tvOS measures the
     * stalled clock. Here the player reports its fill level itself (`MediaPlayer.Event.Buffering`, 0..100),
     * which is more accurate and needs no core data.
     */
    var buffers by mutableStateOf(false); private set
    /**
     * **An episode change is running.** The latch from `EpisodeSwitch` in the package, mirrored here for
     * the spinner so a second press never reaches the core.
     */
    var switches by mutableStateOf(false); private set
    var tempo by mutableFloatStateOf(1f); private set
    var sleepTime by mutableIntStateOf(0); private set
    var sleepEnd by mutableStateOf(false); private set
    var sleepDeadlineMs by mutableStateOf<Long?>(null); private set
    /** Counts expired sleep timers; the page shows its controls then, like `controlsVisible = true` on iOS. */
    var sleepFired by mutableIntStateOf(0); private set
    /**
     * While the slider is dragged, the tick does not overwrite the position; only the phone has this.
     * **Observable**: icons and the center control move out of the way while seeking. As a plain field
     * Compose did not see the change; they only vanished when the tick happened to redraw.
     */
    var atPush by mutableStateOf(false)

    // MARK: Delay: mirrors the "Verzögerung" section of `VLCPlayer.swift`; the rules are in the package
    // (`Delay`, via `Kern.delay…`). Local only: SyncPlay aligns movie time, which the
    // delay does not change.
    /** Milliseconds, always a multiple of the step. */
    var subtitleDelay by mutableIntStateOf(0); private set
    var audioDelay by mutableIntStateOf(0); private set

    /**
     * **The speed and subtitle-offset rows, built by the core** (`LegacyPlayback.menu`, the same builder as `PlayerVm.menu`
     * on the other platforms): the speeds, the step buttons, the texts. Nothing is listed or formatted here.
     */
    fun menu(): de.paulherter.swiftly.rustcore.PlayerMenu = app.rk.menu(tempo, subtitleDelay.toLong())

    /** One step button of the subtitle offset: the core adds, clamps and rounds. Remembered for this title. */
    fun subtitleOffsetStep(stepMs: Int) = subtitleOffsetSet(app.rk.menuOffsetStep(subtitleDelay.toLong(), stepMs).toInt())

    fun subtitleOffsetSet(milliseconds: Int) {
        delaySet(false, milliseconds)
        plan?.itemId?.let { id ->
            app.store.remember(UT_OFFSET_JE_TITLE,
                app.rk.menuOffsetRemember(app.store.rememberValue(UT_OFFSET_JE_TITLE) ?: "{}", id, milliseconds.toLong()))
        }
    }

    /** - (-1) or + (+1) in the audio or subtitle row. While held, the core counts the repeats (`Haltezaehler`). */
    fun delayPush(audio: Boolean, bearing: Int) {
        val steps = app.rk.delayPress(if (audio) "ton" else "untertitel")
        val now = if (audio) audioDelay else subtitleDelay
        delaySet(audio, KernRules.delayShifted(now.toLong(), bearing.toLong(), steps).toInt())
    }

    fun delaySet(audio: Boolean, milliseconds: Int) {
        if (audio) audioDelay = milliseconds else subtitleDelay = milliseconds
        delayCatchUp()
    }

    /**
     * **The delay is applied again whenever Media3 plays something else** (see
     * `Delay` in the package), also after a rebuild. So it is not set once but re-applied whenever
     * VLC reads something else: on change, on "playing" and on the tick.
     */
    private fun delayCatchUp() {
        if (playerFree) player.delaysMedia3Set(audioDelay, subtitleDelay)
    }

    // MARK: Watch together: mirrors `sharedAn`/`inGroup` in `Sources/iOS/PlayerScreen.swift`.

    /**
     * **The token from `Kern.syncPlayConnect`**, set on open when the title is the one the group is
     * watching; `0` means alone. The core uses it to assign ticks, steps and detaching.
     */
    var mark by mutableLongStateOf(0L); private set
    val sharedAn: Boolean get() = mark > 0
    /** In a group, pause, resume and seek go to the server as requests, including keys and remote commands. */
    val inGroup: Boolean get() = sharedAn && app.gemeinsam.value.group != null
    /** **No next episode in a group**, otherwise everyone would advance on their own (iOS `lookUp`). */
    val hasNext: Boolean get() = plan?.next == true && !inGroup

    // MARK: Chapters: mirrors `chapter` in iOS `PlayerScreen`; rules live in the core (`ChapterBar`).
    /**
     * Number of usable chapters in the current version; 0 leaves the bar as a single piece. Also serves
     * as a key so the bar is recomputed after loading.
     */
    var chapterCount by mutableIntStateOf(0); private set
    /** The chapter answer of the open title has arrived (also "none"); until then a film keeps the Kapitel slot of the capsule reserved. */
    var chaptersKnown by mutableStateOf(false); private set

    suspend fun chapterLoad() {
        chapterCount = 0
        chaptersKnown = false
        val n = withContext(Dispatchers.IO) { app.rk.chapterLoad().await() }
        AppLog.writeOut("[Kapitel] " + if (n > 0L) "$n" else "keine")
        chapterCount = n.toInt()
        chaptersKnown = true
    }

    // MARK: Trickplay: seek preview, mirrors `TrickplayImages` in the package.
    var trickplayDetail by mutableStateOf<TrickplayDetail?>(null); private set
    /** Decoded tile sheets at display size under a byte budget (u9b-2); the app clears them on memory pressure. */
    private val trickplaySheets get() = app.trickplaySheets
    private val trickplayUnderRoute = mutableSetOf<Int>()
    /** Counts incoming sheets so the preview redraws. */
    var trickplayState by mutableIntStateOf(0); private set

    suspend fun trickplayLoad() {
        trickplayDetail = null
        trickplayLast = null
        trickplaySheets.clear()
        trickplayUnderRoute.clear()
        val raw = withContext(Dispatchers.IO) { app.rk.trickplayDetail().await() }
        val hasRead = trickplayDetailRead(raw)
        // As in `TrickplayImages.load` on iOS: one line per title, otherwise the log cannot show whether the
        // server has none or the preview just does not arrive.
        AppLog.writeOut("[Trickplay] " + (hasRead?.let { "${it.width}px, ${it.count} Bilder, alle ${it.interval} ms" } ?: "keins"))
        trickplayDetail = hasRead
    }

    /** The tile shown last: it stays while the next sheet is on the way (`TrickplayImages.lastCrop` on iOS). */
    private var trickplayLast: android.graphics.Bitmap? = null

    /** The image for a position, cut from its sheet; while the sheet is on the way the one shown last (`null` before the first). */
    fun trickplayImage(seconds: Double): android.graphics.Bitmap? {
        @Suppress("UNUSED_EXPRESSION") trickplayState
        val detail = trickplayDetail ?: return null
        val tile = detail.tile(seconds) ?: return null
        val sheet = trickplaySheets[tile.sheet] ?: run { trickplayRequest(tile.sheet, detail); return trickplayLast }
        val r = detail.tileRect(tile, sheet.width, sheet.height)
        return runCatching { android.graphics.Bitmap.createBitmap(sheet, r.x, r.y, r.width, r.height) }.getOrNull()?.also { trickplayLast = it }
    }

    private fun trickplayRequest(number: Int, detail: TrickplayDetail) {
        if (!trickplayUnderRoute.add(number)) return
        run.launch {
            val address = withContext(Dispatchers.IO) { app.rk.trickplayAddress(detail.width.toLong(), number.toLong()).await() }
            val image = if (address.isEmpty()) null else runCatching {
                (SingletonImageLoader.get(context).execute(ImageRequest.Builder(context).data(address).allowHardware(false)
                    .bitmapConfig(android.graphics.Bitmap.Config.RGB_565)
                    .size(trickplaySheetTarget(detail).let { (w, h) -> coil3.size.Size(w, h) }).build())
                    as? SuccessResult)?.image?.toBitmap()
            }.getOrNull()
            trickplayUnderRoute.remove(number)
            if (image == null) AppLog.writeOut("[Trickplay] Blatt $number kam nicht (Adresse ${address.isNotEmpty()})")
            if (image != null) {
                trickplaySheets[number] = image
                trickplayState++
            }
        }
    }

    private val showsImage = booleanArrayOf(false)
    private val end = booleanArrayOf(false)
    /** The video surface (`android.widget.FrameLayout`); its still frame goes out as the card on a handover. */
    var videoArea: android.view.View? = null
    /**
     * **This playback comes from a handover** (`VLCPlayerView.handoffFadeIn`): it starts muted
     * under the card and fades the audio in over 0.6 s at the first frame. Applies to exactly one start.
     */
    private var handoffFadeIn = false
    /** Playback is being handed to another device; commands no longer count. */
    private var givesOff = false
    /** VLC reported end of file; the card countdown keeps running there although nothing plays. */
    val atFileEnd: Boolean get() = end[0]
    /** Already reported as "stopped"; otherwise teardown reports it (small window swiped away). */
    private val ended = booleanArrayOf(false)
    private val debugBuild = (context.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0

    val backS: Int get() = app.settings.backSeconds
    val preS: Int get() = app.settings.forwardSeconds

    /** The core's pacing for the tick loop (`tickMs` in its answer): 250 ms while playing, slow while paused or idle. */
    private var tickPace = 250L
    private val tickWake = kotlinx.coroutines.channels.Channel<Unit>(kotlinx.coroutines.channels.Channel.CONFLATED)

    fun installEventListener() {
        networkObserve()
        audioObserve()
        player.onEvents { e ->
            when (e) {
                // **Report pause and resume when the engine reports them**, not on the press, where the previous state was
                // still current (like `VLCPlayerView.runsReported`). The core decides once per change and only for
                // a started title; `Stopped` reports nothing, the end goes through `playbackEnd`.
                // Whoever resumes by hand takes focus back (after a permanent loss).
                PlayerEngine.Event.Playing -> {
                    // The tick is slow while paused and may not have looked at all: the watch starts to count here, not before the pause.
                    standstill.rest(SystemClock.elapsedRealtime())
                    midFailed = false
                    // Played again after the end stayed open (Play restarted it, or a step back went on from there).
                    if (FilmEnd.playingClears(end[0], endShown)) { endShown = false; end[0] = false }
                    running = true; focusFetch(); app.rk.runStateReported(true, pointNow()); delayCatchUp()
                    // Back from idle: the loop wakes at once and the media service returns (the core stopped it).
                    tickPace = 250L; tickWake.trySend(Unit)
                    plan?.let { if (!PlaybackService.wanted()) PlaybackService.an(context, it.title, it.subtitle) }
                    if (handoffFadeIn) nowOrAfter("stumm") { player.volume = 0 }
                }
                PlayerEngine.Event.Paused -> { running = false; standstill.rest(SystemClock.elapsedRealtime()); app.rk.runStateReported(false, pointNow()); tickWake.trySend(Unit) }
                PlayerEngine.Event.Stopped -> running = false
                PlayerEngine.Event.Frame -> { showsImage[0] = true; formatRefused = false }
                is PlayerEngine.Event.Buffering -> buffers = e.percent < 100f
                // **A dropped connection looks like end of file** (mirrors `stateSwitched` on iOS): if the last
                // good position is well before the end, it was a dead stream, not the end.
                PlayerEngine.Event.Ended -> { running = false; if (!teardown("Ende")) { end[0] = true; tickWake.trySend(Unit) } }
                PlayerEngine.Event.Error -> {
                    val code = player.lastError
                    val spot = if (imageFree) pointNow() else position
                    val facts = ErrorFacts(retryPassthrough ?: app.settings.passthrough, imageFree, plan?.dolbyVision, dvFirstFrameFailed,
                        ffmpegAudioTried || deviceSoundFailures.knows(code?.audioMime), code?.audio == true && player.ffmpegDecodes(code.audioMime), plan?.method == "Transcode", switches)
                    when (errorStep(code, facts)) {
                        // Decoded by the device or the FFmpeg extension, before telling the viewer.
                        ErrorStep.PcmOnly -> {
                            retryPassthrough = "off"
                            AppLog.writeOut("[Media3] Ton-Ausgabe ${code?.name}: neuer Versuch ohne Durchreichen")
                            plan?.let { run.launch { mediaOpen(it.url, spot) } }
                            return@onEvents
                        }
                        ErrorStep.BaseLayer -> {
                            dvFirstFrameFailed = true
                            AppLog.writeOut("[Media3] Dekoder lehnt Dolby Vision (Profil ${facts.dolbyVisionProfile}) ab: neuer Versuch mit der Basisschicht")
                            plan?.let { run.launch { mediaOpen(it.url, position) } }
                            return@onEvents
                        }
                        // E-AC-3, AC-3, DTS, TrueHD ..., before or after the first picture (a build without the FFmpeg libraries has none).
                        ErrorStep.FfmpegSound -> {
                            ffmpegAudioTried = true
                            deviceSoundFailures.note(code?.audioMime)
                            player.ffmpegAudioPrefer(true)
                            AppLog.writeOut("[Media3] Ton-Dekoder des Geräts scheitert (${code?.name}, ${code?.audioMime}): neuer Versuch mit FFmpeg")
                            plan?.let { run.launch { mediaOpen(it.url, spot) } }
                            return@onEvents
                        }
                        // Codec, bit depth, picture size, or a sound the extension cannot take either, at the start or later: the core plans it as
                        // a server transcode, once per title (it answers "failed" for the second call). A decoder failure is never a lost
                        // connection (`teardown` below asks the core).
                        ErrorStep.ServerConverts -> {
                            AppLog.writeOut("[Media3] Dekoder lehnt den Titel ab (${code?.name}${if (code?.audio == true) ", Ton" else ""}): neuer Versuch als Umwandlung")
                            formatRefused = code?.audio != true
                            run.launch { decoderRetry(spot) }
                            return@onEvents
                        }
                        ErrorStep.GiveUp -> {}
                    }
                    // The conversion was refused as well: still the format, not the connection.
                    if (pictureRefused(code)) formatRefused = true
                    AppLog.writeOut("[Media3] Fehler ${code?.name ?: "?"}${if (imageFree) "" else " vor dem ersten Bild"}")
                    // A dead stream is rebuilt (`teardown`); otherwise the viewer is told.
                    if (!teardown("Fehler", decoderFailure = code?.decoder == true)) {
                        // Before the first picture the start has failed: the veil says so with a way out.
                        if (!imageFree) startMoves(PlayerStartVeilEvent.ENGINE_ERROR)
                        else if (code?.decoder == true && !code.audio) hint = translated("Dieses Videoformat wird auf diesem Gerät nicht unterstützt.")
                        else midGivesUp(comesBack = code?.decoder != true && player.wantsPlay)
                    }
                }
            }
        }
    }

    private fun pointNow(): Double = if (!playerFree) position else (player.time / 1000.0).takeIf { it > 0 } ?: position

    /**
     * **The activity goes to the background**: report the state immediately with the real play state,
     * since Android does not pause playback then (picture-in-picture, service).
     */
    fun backgroundReport() = app.rk.backgroundReport(pointNow(), !playerFree || !player.isPlaying)

    /** Tear down VLC and the drawing surface; counterpart to `installEventListener`. */
    fun cleanUp() {
        holdBoost = false
        networkSignOut()
        audioSignOut()
        // **Closing means leaving**, without confirmation; the strip offers the way back.
        if (mark > 0) app.rk.syncPlayDetach(mark)
        if (!ended[0]) app.playbackEnd(endPoint())
        // The player closed before the card released it (`HandoffStage.playerDistance`).
        plan?.itemId?.let { Handoff.playerDistance(app, it) }
        // The main thread detaches the surface (as on moving to the background, where VLC keeps playing);
        // stop and release run on the VLC thread behind everything queued there. Afterwards it accepts nothing.
        player.onEvents(null)
        player.detach()
        player.media3Down()
        StreamForwarder.gemeinsam.letGo(this)
        removed = true
    }

    fun installSession() {
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() { if (!player.isPlaying) toggle() }
            override fun onPause() { pauseAsked() }
            override fun onSeekTo(pos: Long) { vault(pos / 1000.0) }
            override fun onFastForward() { vault(position + preS) }
            override fun onRewind() { vault(position - backS) }
            override fun onSkipToNext() { if (hasNext) run.launch { nextEpisode() } }
        })
        session.isActive = true
    }

    fun sessionCleanUp() {
        // The next film may be up already (F-614): notification and lock screen are its own then.
        if (endsMediaSession(app.mediaToken, session.sessionToken)) {
            PlaybackService.from(context)
            app.mediaToken = null
        }
        screenKeep.failed()
        session.isActive = false
        session.release()
    }

    /** The phone's activity sets the flag at launch (no dimming while the film loads); TV starts without it. */
    /**
     * **The screen follows the core's play state, on TV and on the phone.** Set while the film plays, cleared on pause,
     * end, a failed start and close, so the system timeout (or screensaver) may run again. See `ScreenKeep`.
     */
    private val screenKeep = ScreenKeep { an ->
        val window = context.activity()?.window
        if (window != null) {
            if (an) window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            else window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }

    private fun sessionReport() {
        screenKeep.playing(running)
        var actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_FAST_FORWARD or PlaybackState.ACTION_REWIND
        // "Next" only if there is one; "previous" never. Greyed out is more honest than doing nothing.
        if (hasNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
        session.setPlaybackState(PlaybackState.Builder().setActions(actions)
            .setState(if (running) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, (position * 1000).toLong(),
                      if (running) tempo else 0f).build())
    }

    /** Title, series, episode, length and the still image for notification and lock screen. */
    suspend fun metaDataUpdate() {
        val p = plan ?: return
        fun metadata(image: android.graphics.Bitmap?) = MediaMetadata.Builder().apply {
            putString(MediaMetadata.METADATA_KEY_TITLE, p.title)
            p.series?.let { putString(MediaMetadata.METADATA_KEY_ALBUM, it); p.abbreviation?.let { k -> putString(MediaMetadata.METADATA_KEY_ARTIST, k) } }
            if (duration > 0) putLong(MediaMetadata.METADATA_KEY_DURATION, (duration * 1000).toLong())
            image?.let { putBitmap(MediaMetadata.METADATA_KEY_ART, it) }
        }.build()
        session.setMetadata(metadata(null))
        // Notification and lock screen: the service reads title and buttons from the session.
        app.mediaToken = session.sessionToken
        PlaybackService.an(context, p.title, p.subtitle)
        val address = p.image ?: return
        val image = runCatching {
            (SingletonImageLoader.get(context).execute(ImageRequest.Builder(context).data(address).size(600).allowHardware(false).build())
                as? SuccessResult)?.image?.toBitmap()
        }.getOrNull()
        session.setMetadata(metadata(image))
    }

    /**
     * Opens `new` at `since`. `paused` is the core's word for a reload of the same title whose old stream was paused
     * (`SwitchAnswer.Switched.paused`): the new stream is loaded and shown, not started. Every other start plays.
     */
    fun launch(new: PlayPlan, since: Double?, paused: Boolean = false) {
        // The refusal belongs to the plan before: a conversion that loses its connection, or another title, is not told as a format.
        formatRefused = false
        // Another title takes the picture away from a finger that is still down: the hold ends first.
        holdEnd()
        // Delay: the same title or series keeps it, otherwise null (iOS `episodeApply`).
        plan?.let { alt ->
            fun keep(ms: Int) = KernRules.delayForNewTitle(ms.toLong(), alt.itemId, alt.seriesIdentifier.orEmpty(),
                                                                    new.itemId, new.seriesIdentifier.orEmpty()).toInt()
            subtitleDelay = keep(subtitleDelay)
            audioDelay = keep(audioDelay)
            // The speed is not remembered: another title starts at 1x (the engine hears it once).
            if (alt.itemId != new.itemId && tempo != 1f) { tempo = 1f; player.rateSet(1f) }
        }
        // An offset the viewer set for this title wins over the one carried over from the same series.
        app.rk.menuOffsetRemembered(app.store.rememberValue(UT_OFFSET_JE_TITLE) ?: "{}", new.itemId)?.let { subtitleDelay = it.toInt() }
        plan = new
        // [homeHeld] stays: a title whose answer comes after Home is loaded and waits for Play.
        rebuildOwed = false
        // What the core chose, for the live matrix and the Technik view's source (no address: it carries the token).
        AppLog.writeOut("[Plan] ${new.itemId} ${new.method} dv=${new.dolbyVision} hls=${new.url.contains(".m3u8")} from=${since ?: 0.0}")
        run.launch { trickplayLoad() }
        run.launch { chapterLoad() }
        imageFree = false
        startVeil = PlayerStartVeil.OPENING; retriedAt = null
        midFailed = false
        serverAsked?.cancel(); comeBack = ComeBack()
        pictureWait.newTitle(); pictureMissing = false
        startedAt = SystemClock.elapsedRealtime()
        showsImage[0] = false
        buffers = false
        end[0] = false
        position = since ?: 0.0
        since?.takeIf { it > 1 }?.let { app.rk.playbackPoint(it) }
        powerGuardBackSet()
        firstFrameLevel = 0
        // XviD/DivX straight to software: libVLC 3 otherwise hands MPEG-4 Part 2 to MediaCodec (log:
        // "using c2.android.mpeg4.decoder"), like VLC 4 on Apple with VideoToolbox.
        softwareDecoder = new.softwareDecoder
        firstFrameHint = null
        restoring = false
        waitsNetwork = false
        lastGoodPoint = since ?: 0.0
        seenPoint = lastGoodPoint
        veilOwed = false
        handoffFadeIn = Handoff.receives(new.itemId)
        mediaOpen(new.url, since, paused)
        if (handoffFadeIn) { onPlayer("stumm") { player.volume = 0 }; AppLog.writeOut("[Ton] stumm unter der Übergabe-Karte") }
        lookUp(new)
    }

    /**
     * **Next episode and sections after the start**, from disk only; from the server both came with the
     * plan. Offline everything is already there; online the core asks the server
     * (`Kern.playbackLookUp`, mirrors `lookUp(fuer:)` on iOS).
     */
    private fun lookUp(of: PlayPlan) {
        if (!of.url.startsWith("file:")) return
        run.launch {
            val new = runCatching { withContext(Dispatchers.IO) { app.rk.playbackLookUp().await() } }.getOrDefault("")
            app.logWrite()
            if (new.isEmpty() || ended[0]) return@launch
            val p = playPlanRead(new)
            if (plan?.itemId == p.itemId && plan?.url == p.url) plan = p
        }
    }

    /** Build the media and play it, at start and on rebuild after a drop (`newConnect`); `paused`: load it, do not start it. */
    private fun mediaOpen(url: String, since: Double?, paused: Boolean = false) {
        filesPrepare()
        // Behind a proxy, the forwarder (OkHttp) fetches the stream with the user's own headers.
        // Without headers the URL stays as it is.
        StreamForwarder.gemeinsam.hold(this)
        val address = StreamForwarder.gemeinsam.address(url)
        if (address != url) AppLog.writeOut("[Player] Strom ueber den Weiterleiter")
        // On the side, without waiting: how the device reaches the server. Log only (`NetworkProbe`).
        NetworkProbe.start(context, url)
        val dv = plan?.dolbyVision
        // MPEG-4 Part 2 (XviD/DivX): Media3 uses whatever MediaCodec offers (Android's own software decoder included);
        // if there is none, the error handler says so.
        val audioCodec = plan?.audioCodec
        if (audioCodec != null && !PlayerEngine.audioPlayable(context, audioCodec))
            AppLog.writeOut("[Player] Ton $audioCodec: weder Gerät noch FFmpeg-Erweiterung dekodieren ihn, der Titel bleibt womöglich stumm")
        AppLog.writeOut("[Media3] " + (dv?.let { "Dolby Vision (Profil $it)" } ?: "ohne Dolby Vision") + ", Ton ${audioCodec ?: "unbekannt"}")
        val subtitles = files.map { it.index to StreamForwarder.gemeinsam.address(it.address) }
        AppLog.writeOut("[Media3] Untertitel-Dateien ${subtitles.size}: " + subtitles.joinToString { it.first.toString() + "=" + it.second.takeLast(60) })
        val subtitleFormats = files.mapNotNull { f -> f.format?.let { f.index to it } }.toMap()
        files.clear()
        val fireTv = android.os.Build.MANUFACTURER.equals("Amazon", ignoreCase = true)
        val dv7NoDecoder = dv == 7 && !PlayerEngine.dolbyVision7Decodable()
        val dvNoDecoder = PlayerEngine.dolbyVisionBaseLayerNeeded(dv, PlayerEngine.dolbyVisionAnyDecoder())
        val dvOff = (dv == 7 && app.settings.dolbyVision7 == "off") || dv7NoDecoder || dvNoDecoder || dvFirstFrameFailed ||
            (dv != null && dv != 5 && fireTv && app.settings.dolbyAsHdr10Plus)
        if (dvOff) AppLog.writeOut("[Media3] Dolby Vision aus für diesen Titel (Profil $dv): Basisschicht als HDR10" +
            (if (dv7NoDecoder) " · das Gerät hat keinen Profil-7-Dekoder" else if (dvNoDecoder) " · das Gerät hat keinen Dolby-Vision-Dekoder" else if (dvFirstFrameFailed) " · kein Bild mit Dolby Vision" else ""))
        player.media3Configure(retryPassthrough ?: app.settings.passthrough, dvOff, app.settings.bufferLevel, app.settings.multiChannelAudio)
        player.softwarePicturePrefer(softwareDecoder)
        player.openMedia3(address, since, subtitles, subtitleFormats)
        if (paused || homeHeld) player.pause() else player.play()
        // The speed the viewer set (shown in the UI) goes on now.
        if (tempo != 1f) player.rateSet(tempo)
    }

    /** After a sound-output error: the sound mode for this title only (`off` = PCM), `null` = the setting. */
    private var retryPassthrough: String? = null

    /** The Dolby Vision decoder gave no picture for this title: the next try plays the HDR10 base layer. */
    private var dvFirstFrameFailed = false

    /** The FFmpeg extension was already tried for the sound of this title (once; then the core's transcode). */
    private var ffmpegAudioTried = false

    /**
     * **The position for "stopped"**, read before stopping because VLC resets its clock then. Before the
     * first frame the start position applies (iOS: the view's `position`, not VLC's time): VLC still
     * reports 0 there, and going back before loading finished set the server progress to zero
     * (findroid#896). On rebuild after a drop, the last good position.
     */
    private fun endPoint(): Double = closingPoint(when {
        !imageFree -> position
        timeHeld -> lastGoodPoint
        !playerFree -> position
        else -> (player.time / 1000.0).coerceAtLeast(0.0)
    }, duration, broken, seenPoint)

    /** The title stands on a broken stream: it failed, is being rebuilt, or shows nothing of the place it is at. */
    private val broken: Boolean get() = startVeil == PlayerStartVeil.FAILED || midFailed || restoring || (timeHeld && !end[0])

    /** Counts the title as watched for the review question, never after a break. */
    private fun watchedReport(spot: Double) { if (!broken) app.doneWatch(spot, duration) }

    /**
     * **Playback goes to another device** (`handIn` in the `PlayerScreen.swift` of iOS, tvOS and macOS):
     * the position goes to the server at once (the other side waits for it), the picture stays and leaves
     * as a card; closing happens once it is out. `false`: no picture; the player closes as usual.
     */
    private suspend fun handIn(target: String, close: () -> Unit): Boolean {
        if (givesOff) return true
        givesOff = true
        val spot = endPoint()
        ended[0] = true
        watchedReport(spot)
        app.playbackEnd(spot)
        nowOrAfter("Pause") { quiet() }
        val ok = Handoff.handIn(app, context, videoArea, target, plan, Motion.reduced(context)) {
            stopNow("Abgabe")
            close()
        }
        if (!ok) { ended[0] = false; givesOff = false }
        return ok
    }

    /**
     * **"Übergeben an …": the running title goes to the TV** (`handOver(to:)` in the iOS
     * `PlayerScreen`). Paused at once so the TV does not start behind where the phone has got to; if
     * the TV does not take it, it plays on here. Then it leaves like a takeover from the TV.
     */
    suspend fun handOver(target: PlayOutputChoice, close: () -> Unit) {
        if (givesOff) return
        val spot = pointNow()
        val wasRunning = player.wantsPlay && !midFailed
        nowOrAfter("Pause") { quiet() }
        if (!app.playOnHandOver(target, spot)) {
            if (wasRunning) nowOrAfter("Weiter") { if (!player.isPlaying) playHere() }
            return
        }
        if (!handIn(target.name, close)) finish(close)
    }

    /** The end of the file was reported and the player stands there (see the tick); playing again takes it back. */
    var endShown by mutableStateOf(false); private set

    /** What the end of the title must not take away: an open menu or sheet, a marker on the bar (`PlayerIntent.KeepOpen` on Apple). */
    private var keptOpen = false
    fun keepOpen(on: Boolean) {
        if (on == keptOpen) return
        keptOpen = on
        if (!on) tickWake.trySend(Unit)
    }

    /**
     * The title ran out and nothing follows (F-264, the core's rule). [length]: the known length, also of a conversion whose own only
     * grows. A drop makes the engine's clock jump to the end, so a stream counts by its last good point; a file on the device has none.
     */
    private fun closesNow(length: Double): Boolean = end[0] && !givesOff &&
        KernRules.closesAtEnd(if (fromSlab()) pointNow() else lastGoodPoint, length, follows = plan?.next == true, keptOpen = keptOpen || atPush)

    fun finish(close: () -> Unit) {
        val spot = endPoint()
        ended[0] = true
        watchedReport(spot)
        app.playbackEnd(spot)
        stopNow("Schliessen")
        close()
    }

    /** Bumps when another episode took over without the card: the TV player brings its controls up (tvOS `wakeControls`). */
    var switchedCount by mutableIntStateOf(0); private set

    suspend fun nextEpisode(fromCard: Boolean = false) = changeTo("", "Nächste Folge konnte nicht geladen werden.", fromCard = fromCard)

    /**
     * **The card was pressed** (or its countdown ran out): it zooms to the full picture and covers the
     * change (`toNextEpisode(fromCard:)`). `layer.gedrueckt` in the core, then the change.
     */
    fun cardStart() {
        if (switches || cardsSwitch != null) return
        jerk(Jerk.Lightweight)
        app.rk.offeringPressed()
        overlay = CoreWords.Einblendung.NOTHING
        run.launch { nextEpisode(fromCard = true) }
    }

    /**
     * **The offer button was pressed**, in the overlay or in the controls. Seeks past the section or goes
     * to the next episode via the stage-1 change. `false` if nothing is offered.
     */
    fun offeringRun(): Boolean {
        if (offeringArt == CoreWords.Angebot.NOBODY || offerText.isEmpty()) return false
        app.rk.offeringPressed()
        overlay = CoreWords.Einblendung.NOTHING
        val to = offeringPost
        // "Next episode": a light tick to confirm the press (haptics).
        if (offeringArt == CoreWords.Angebot.SKIP && to != null) vault(to) else { jerk(Jerk.Lightweight); run.launch { nextEpisode() } }
        return true
    }

    /** Back or a direction key: closes only the overlay; a countdown is cancelled. `true` if something was open. */
    fun offeringClose(): Boolean {
        if (overlay == CoreWords.Einblendung.NOTHING) return false
        val toward = app.rk.offeringClose()
        overlay = CoreWords.Einblendung.NOTHING
        return toward
    }

    /**
     * Switch to a chosen episode in the running player; mirrors `changeInto` in
     * `Sources/tvOS/PlayerScreen.swift` (from the `Folgenblatt`). Same flow as `nextEpisode`, but with a
     * free ID instead of the queued next episode.
     */
    suspend fun changeInto(id: String) = changeTo(id, "Die Folge konnte nicht geladen werden.")

    /**
     * **Episode choice in the player.** In a group nobody switches alone: it resets the queue and
     * everyone loads the episode, as when creating one (`bitTitle`).
     */
    suspend fun episodeSelect(id: String) {
        if (inGroup) app.rk.syncPlayPleaseTitle(id) else changeInto(id)
    }

    /**
     * **Quality changed: same title, reloaded at the same position.** Mirrors the quality choice in the
     * player on iOS/tvOS/macOS. Unlike `changeTo`: no other title, and the position stays the resume
     * position instead of zero.
     */
    suspend fun qualitySwitch() {
        if (switches || ended[0]) return
        switches = true
        val spot = (if (playerFree) player.time / 1000.0 else position).coerceAtLeast(0.0)
        try {
            val answer = SwitchAnswer.read(withContext(Dispatchers.IO) { app.rk.qualitySwitch(spot).await() })
            app.toStop(answer.pending)
            app.logWrite()
            // Every outcome has a branch (`when` without `else`): the old quality keeps playing on all but the first.
            when (answer) {
                is SwitchAnswer.Switched -> {
                    val new = answer.plan
                    if (new != null && !ended[0]) {
                        val newPlan = playPlanRead(new)
                        // Limit chosen but the original plays: either the file already fits or the server does not
                        // transcode. Say so instead of staying silent.
                        if (!app.settings.alwaysDirectPlay && newPlan.method == "Direct Play") {
                            hint = translated("Läuft in Originalqualität. Der Server wandelt nichts um.")
                        }
                        stopNow("Qualitaet")
                        launch(newPlan, spot, paused = answer.paused)
                    }
                }
                else -> switchOutcomeShow(answer, "Die Folge konnte nicht geladen werden.")
            }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            hint = errorString(context, e)
        } finally {
            switches = false
        }
    }

    /**
     * **The decoder refused the title** (at the start or, for a sound decoder, later): the core plans the same title as a server transcode and
     * the player opens it at the same position. Without a transcode (the server cannot or may not) or after a second
     * refusal the start fails as it would have: the veil offers the way out.
     */
    private var refusedTitle: String? = null
    private suspend fun decoderRetry(at: Double) {
        if (switches || ended[0]) return
        switches = true
        val spot = at.coerceAtLeast(0.0)
        try {
            // Once per title the core turns a refusal into a conversion; after that it knows the title as refused and a new plan asks for one again.
            val answer = SwitchAnswer.read(withContext(Dispatchers.IO) {
                (if (refusedTitle == plan?.itemId) app.rk.qualitySwitch(spot) else app.rk.decoderRetry(spot)).await()
            })
            refusedTitle = plan?.itemId
            app.toStop(answer.pending)
            app.logWrite()
            val new = (answer as? SwitchAnswer.Switched)?.plan?.let { playPlanRead(it) }
            if (new != null && new.method == "Transcode" && !ended[0]) {
                // The transcode brings its own sound: the device decodes it again.
                player.ffmpegAudioPrefer(false)
                stopNow("Dekoder")
                launch(new, spot, paused = (answer as SwitchAnswer.Switched).paused)
            } else {
                AppLog.writeOut("[Media3] Kein Umwandlungsplan: ${if (imageFree) "Wiedergabe" else "Start"} scheitert")
                if (!ended[0]) {
                    if (!imageFree) startMoves(PlayerStartVeilEvent.ENGINE_ERROR)
                    else midGivesUp(comesBack = false)
                }
            }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            hint = errorString(context, e)
        } finally {
            switches = false
        }
    }

    /**
     * **Whatever the core answered to a switch other than "switched"**: logged by its word and shown as a hint, so the
     * viewer never sits in front of the old picture with nothing said. A closed player (`Cancelled`) says nothing: it is gone.
     */
    private fun switchOutcomeShow(answer: SwitchAnswer, failure: String) {
        when (answer) {
            is SwitchAnswer.Switched -> {}
            is SwitchAnswer.Locked -> { AppLog.writeOut("[Wechsel] gesperrt"); hint = translated(failure) }
            is SwitchAnswer.Cancelled -> AppLog.writeOut("[Wechsel] abgebrochen")
            is SwitchAnswer.Failed -> { AppLog.writeOut("[Wechsel] gescheitert"); hint = errorString(context, Exception(answer.error ?: translated(failure))) }
            is SwitchAnswer.Unknown -> { AppLog.writeOut("[Wechsel] unbekannt: ${answer.word}"); hint = translated(failure) }
        }
    }

    /**
     * **The flow lives in the package** (`EpisodeSwitch`, via `Kern.episodeSwitch`): latch, stop and plan
     * side by side, abort on close, stop exactly once; same as iOS, tvOS and macOS.
     *
     * - **The old episode keeps playing until the new one is there.** Before, `player.stop()` stopped it
     *   ahead of the request; if that failed, the player stayed black with no way out. Now the message
     *   comes via `errorString` and the old episode stays.
     * - Closed while the core was planning: `cancelled`, nothing starts. If `switched` arrives after
     *   closing, nothing starts either; closing already reported the stop of the new episode.
     */
    private suspend fun changeTo(id: String, failure: String, since: Double? = null, fromCard: Boolean = false) {
        if (switches || ended[0]) return
        switches = true
        // Chosen on the screen it plays; a card that ran out behind the home screen waits for Play.
        homeHeld = away
        // **From the card: it zooms to the full picture** and covers the change. Not in a group, not for a
        // freely chosen episode. The swap happens only once it covers the picture (`swap`).
        val episode = plan?.nextEpisode
        val zooms = fromCard && id.isEmpty() && !inGroup && episode != null
        if (zooms && episode != null) {
            cardsSwitch = CardsSwitch(episode, SystemClock.elapsedRealtime())
            AppLog.writeOut("[Karte] Start → ${episode.id}")
        }
        val swapOff = if (zooms) SystemClock.elapsedRealtime() + (cardsMetrics.swap * 1000).toLong() else 0L
        offeringArt = CoreWords.Angebot.NOBODY
        overlay = CoreWords.Einblendung.NOTHING
        val spot = endPoint()
        watchedReport(spot)
        try {
            val answer = SwitchAnswer.read(withContext(Dispatchers.IO) { app.rk.episodeSwitch(id, spot).await() })
            app.toStop(answer.pending)
            app.logWrite()
            // Every outcome has a branch (`when` without `else`): the old episode keeps playing on all but the first.
            when (answer) {
                is SwitchAnswer.Switched -> {
                    val new = answer.plan
                    // Swap only once the card covers the picture, otherwise black shows around it.
                    val rest = swapOff - SystemClock.elapsedRealtime()
                    if (rest > 0) delay(rest)
                    if (new != null && !ended[0]) {
                        stopNow("Folgenwechsel")
                        launch(playPlanRead(new), since)
                        if (cardsSwitch == null) switchedCount++
                        cardsSwitch?.let { AppLog.writeOut("[Karte] Tausch nach ${SystemClock.elapsedRealtime() - it.beginning} ms") }
                    } else if (new == null && !ended[0]) {
                        // The core already moved on to the new title; without its plan the old file would keep
                        // playing under the new title's reports (it got marked watched). Never stay silent.
                        AppLog.writeOut("[Wechsel] Kern meldet gewechselt, aber ohne Spielplan")
                        stopNow("Folgenwechsel ohne Plan")
                        hint = errorString(context, Exception(translated(failure)))
                    }
                }
                else -> switchOutcomeShow(answer, failure)
            }
            if (answer !is SwitchAnswer.Switched) cardsSwitch?.let { cardsSwitch = it.copy(failed = true) }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            hint = errorString(context, e)
            cardsSwitch?.let { cardsSwitch = it.copy(failed = true) }
        } finally {
            switches = false
        }
    }

    // MARK: Stream watch: mirrors `VLCPlayer.swift` (iOS/tvOS): network changes and hangs.
    // `:http-reconnect` only acts when the connection breaks. If it stays open and nothing arrives,
    // libVLC waits indefinitely; if it breaks, libVLC reports an end of file and the player closed or
    // advanced to the next episode. The thresholds are decided by `StreamWatch` in the package (via the core).

    /**
     * **The stream is being rebuilt** (iOS `restoring`). The UI then shows "Connection lost", and
     * the tick reports the last good position instead of VLC's time, which sits at the end of the file
     * after a drop.
     */
    var restoring by mutableStateOf(false); private set
    private var lastGoodPoint = 0.0
    /** Where the title last really played; unlike [lastGoodPoint] a jump alone does not move it. */
    private var seenPoint = 0.0
    /** The core's one "loading screen gone" came while the start had failed ([veilLifts]). */
    private var veilOwed = false
    private val standstill = StreamStandstill(
        advice = { stands, bytes, now -> KernRules.streamWatchRat(stands, networkSwitchSince?.let { (now - it) / 1000.0 } ?: -1.0, false,
            (now - lastJump) / 1000.0, bytes) },
        picturesStand = { before, now -> KernRules.streamWatchImagesState(before, now) },
        reconnect = CoreWords.StreamWatchRat.NEW_CONNECT)
    /** Goes on through every rebuild of the stream, which [standstill] does not. */
    private val pictureWait = PictureWait(KernRules::streamGivesUp)
    /** The title should play and no picture comes, whatever the clock says: the loader (`playerWaits`). */
    var pictureMissing by mutableStateOf(false); private set
    private var lastJump = 0L
    private var lastNewLayout = 0L
    private var lastRat = ""
    private var tracksPostLayout = false
    private var networkReachable = true
    private var waitsNetwork = false
    private var networkSwitchSince: Long? = null
    private var lastNetwork: android.net.Network? = null
    private var networkCallback: android.net.ConnectivityManager.NetworkCallback? = null

    private fun powerGuardBackSet() {
        standstill.newStream(SystemClock.elapsedRealtime()); lastRat = ""
        pictureWait.newStream()
        firstFrameRun = 0.0; firstFrameBefore = -1.0; firstFrameWatched = false
    }

    // MARK: First frame: mirrors `VLCPlayer.firstFrameCheck`, rule `FirstFrame` in the package (via the core).
    // `StreamWatch.imagesState` is silent as long as no frame has ever arrived; a stream with a running
    // clock and audio but no first frame therefore stayed black, unreported and without intervention.

    /** What has been tried for this title (`FirstFrame.Level` as a number); per title, not per rebuild. */
    private var firstFrameLevel = 0
    /** Movie time since the last rebuild during which the clock ran. */
    private var firstFrameRun = 0.0
    private var firstFrameBefore = -1.0
    private var firstFrameWatched = false
    /** After the second rescue the title stays on the software decoder, also across a network rebuild. */
    private var softwareDecoder = false
    /** A Dolby Vision decoder and a display with Dolby Vision, asked once per player. */
    private val dolbyVisionHere: Boolean by lazy {
        PlayerEngine.dolbyVisionPossible(context).also { AppLog.writeOut("[Media3] Gerät kann Dolby Vision: $it") }
    }

    /** Picture-in-picture: a missing frame is not the rule's business there. Set by `PlayerPage`. */
    var smallWindow = false
    /** For the tech overlay; `null` as long as no intervention happened. */
    var firstFrameHint by mutableStateOf<String?>(null); private set

    /** Once per tick, only while the clock runs. `true` if rebuilt. */
    private fun firstFrameCheck(): Boolean {
        if (ended[0] || switches || !player.isPlaying) return false
        val spot = player.time / 1000.0
        firstFrameRun += KernRules.firstFrameGrowth(firstFrameBefore, spot)
        firstFrameBefore = spot
        val values = player.counters() ?: return false
        val shown = values.displayedPictures
        if (shown > 0) {
            if (!firstFrameWatched && firstFrameLevel != 0)
                AppLog.writeOut("[Bild] erstes Bild nach Rettung (Stufe $firstFrameLevel) bei ${spot.toInt()} s · Dekoder ${if (softwareDecoder) "Software" else "frei"}")
            firstFrameWatched = true
            return false
        }
        val codec = app.rk.firstFrameVideoCodec()
        val rat = KernRules.firstFrameRat(codec.isNotEmpty(), smallWindow, shown.toInt().toLong(), firstFrameRun, firstFrameLevel.toLong())
        if (rat == CoreWords.FirstFrameRat.NOTHING || rat == CoreWords.FirstFrameRat.WAIT) return false
        AppLog.writeOut("[Bild] kein erstes Bild nach ${firstFrameRun.toInt()} s Laufzeit bei ${spot.toInt()} s · Server $codec" +
            " · dekodiert ${values.decodedVideo}, gezeigt $shown, verloren ${values.lostPictures} · Ton gespielt ${values.playedAbuffers}" +
            " · Dekoder ${if (softwareDecoder) "Software" else "frei"} → $rat")
        if (plan?.dolbyVision != null && plan?.dolbyVision != 5 && !dvFirstFrameFailed) dvFirstFrameFailed = true
        firstFrameLevel = KernRules.firstFrameNext(rat, firstFrameLevel.toLong()).toInt()
        firstFrameHint = KernRules.firstFrameHint(firstFrameLevel.toLong()).ifEmpty { null }
        if (rat == CoreWords.FirstFrameRat.GIVE_UP) return false
        if (rat == CoreWords.FirstFrameRat.SOFTWARE_DECODER) softwareDecoder = true
        val p = plan ?: return false
        AppLog.writeOut("[Netz] kein erstes Bild${if (softwareDecoder) ", jetzt mit Software-Dekoder" else ""} → Strom neu aufbauen bei ${spot.toInt()} s")
        // Like `newConnect`, but at the position where the clock currently is and without a lockout: the
        // rule itself waits out each stage's grace period.
        lastNewLayout = SystemClock.elapsedRealtime()
        // After the first picture of the title a clock without one was not played: the last good point stays.
        val from = if (imageFree) lastGoodPoint else spot
        lastGoodPoint = from
        restoring = true
        tracksPostLayout = true
        powerGuardBackSet()
        end[0] = false
        stopNow("kein erstes Bild")
        app.rk.playbackPoint(from)
        mediaOpen(p.url, from)
        return true
    }

    private fun fromSlab() = plan?.url?.startsWith("file:") != false

    /**
     * **Where the network goes** (iOS `NWPathMonitor` -> `legSwitched`). A change is only noted:
     * a full buffer keeps playing, and the stream is rebuilt only if the picture really stalls. If
     * playback had already stopped without network, it is caught up immediately.
     */
    // MARK: Audio focus and headphones

    /**
     * **Audio focus like any Android player** (findroid#536). libVLC does not request it: a call, an
     * alarm or another app used to play right over the movie. On loss the player pauses; after only a
     * short loss (call, navigation) it resumes by itself. Ducking for an announcement is left to the
     * system (`setWillPauseWhenDucked(false)`).
     */
    private var focusRequest: android.media.AudioFocusRequest? = null
    /** Only a focus loss paused; then regaining resumes, otherwise never. */
    private var focusPause = false
    /** The core's lifecycle machine decides whether a focus pause may end by itself (wall clock, ten-minute limit). */
    private val focusGate = de.paulherter.swiftly.rustcore.AppLifecycle()

    private val filmAudio: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build()

    private fun focusFetch() {
        val manager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        val petition = focusRequest ?: android.media.AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(filmAudio)
            .setWillPauseWhenDucked(false)
            .setOnAudioFocusChangeListener { art ->
                when (art) {
                    AudioManager.AUDIOFOCUS_LOSS -> { focusPause = false; focusGate.userChose(); nowOrAfter("Pause") { quiet() } }
                    // A call while the page "Verbindung unterbrochen" stands: the film does not start into it.
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (midFailed) comeBack.staysStill() else if (playerFree && player.wantsPlay) {
                        focusPause = true
                        focusGate.enteredBackground(true, false, false, de.paulherter.swiftly.rustcore.lifecycleWallNow())
                        player.pause()
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> if (focusPause) {
                        focusPause = false
                        val answer = focusGate.returned(de.paulherter.swiftly.rustcore.lifecycleWallNow())
                        if (answer is de.paulherter.swiftly.rustcore.LifecycleDecision.Play) nowOrAfter("Weiter") { if (!player.isPlaying) playHere() }
                    }
                }
                AppLog.writeOut("[Ton] Audiofokus ${focusName(art)}")
            }.build().also { focusRequest = it }
        runCatching { manager.requestAudioFocus(petition) }
    }

    private fun focusName(art: Int) = when (art) {
        AudioManager.AUDIOFOCUS_GAIN -> "zurueck"
        AudioManager.AUDIOFOCUS_LOSS -> "verloren"
        AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> "kurz verloren"
        AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> "leiser"
        else -> art.toString()
    }

    /**
     * **Headphones unplugged, Bluetooth gone: pause** instead of continuing loudly on the speaker
     * (`ACTION_AUDIO_BECOMING_NOISY`), like any media app.
     */
    private val headerListenerDistance = object : android.content.BroadcastReceiver() {
        override fun onReceive(k: Context?, i: Intent?) {
            if (i?.action != AudioManager.ACTION_AUDIO_BECOMING_NOISY) return
            AppLog.writeOut("[Ton] Ausgang weg, angehalten")
            focusPause = false
            nowOrAfter("Pause") { quiet() }
        }
    }
    private var headerListenerSignedIn = false

    private fun audioObserve() {
        focusFetch()
        if (headerListenerSignedIn) return
        runCatching {
            ContextCompat.registerReceiver(context, headerListenerDistance, android.content.IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                                           ContextCompat.RECEIVER_NOT_EXPORTED)
            headerListenerSignedIn = true
        }
    }

    private fun audioSignOut() {
        focusRequest?.let { a -> runCatching { (context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager)?.abandonAudioFocusRequest(a) } }
        if (headerListenerSignedIn) { runCatching { context.unregisterReceiver(headerListenerDistance) }; headerListenerSignedIn = false }
    }

    private fun networkObserve() {
        if (networkCallback != null) return
        val management = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? android.net.ConnectivityManager ?: return
        val callback = object : android.net.ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: android.net.Network) { run.launch { networkPresent(network) } }
            override fun onLost(network: android.net.Network) { run.launch { networkDistance(network) } }
        }
        if (runCatching { management.registerDefaultNetworkCallback(callback) }.isSuccess) networkCallback = callback
    }

    /**
     * **A network that costs nothing**, for `Prebuffer`: not metered (Wi-Fi, cable) and without data saver
     * for this app. Like `!isExpensive && !isConstrained` on iOS.
     */
    private fun networkFavorable(): Boolean {
        val management = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? android.net.ConnectivityManager ?: return false
        val capable = management.getNetworkCapabilities(management.activeNetwork ?: return false) ?: return false
        return capable.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            && management.restrictBackgroundStatus != android.net.ConnectivityManager.RESTRICT_BACKGROUND_STATUS_ENABLED
    }

    private fun networkSignOut() {
        val callback = networkCallback ?: return
        networkCallback = null
        runCatching { (context.getSystemService(Context.CONNECTIVITY_SERVICE) as? android.net.ConnectivityManager)?.unregisterNetworkCallback(callback) }
    }

    private fun networkPresent(network: android.net.Network) {
        val before = lastNetwork
        lastNetwork = network
        networkReachable = true
        if (waitsNetwork) {
            AppLog.writeOut("[Netz] wieder da → nachholen")
            waitsNetwork = false
            newConnect("Netz zurueck")
            return
        }
        if (before == null || before == network) return
        networkSwitchSince = SystemClock.elapsedRealtime()
        AppLog.writeOut("[Netz] Wechsel — Puffer laeuft weiter")
    }

    private fun networkDistance(network: android.net.Network) {
        if (lastNetwork != null && network != lastNetwork) return
        networkReachable = false
        if (lastGoodPoint > 1 && !fromSlab()) waitsNetwork = true
        AppLog.writeOut("[Netz] kein Weg mehr — vorgemerkt bei ${lastGoodPoint.toInt()} s")
    }

    /** Once per tick, before [streamCheck]: is a picture missing, and for how long? `true` when the player gave up (F-283). */
    private fun pictureCheck(): Boolean {
        val now = SystemClock.elapsedRealtime()
        if (ended[0] || switches || midFailed || fromSlab() || !imageFree || cardsSwitch != null || !(player.isPlaying || (restoring && player.wantsPlay))) {
            pictureWait.rest(); pictureMissing = false
            return false
        }
        val values = player.counters()
        if (pictureWait.look(now, values?.decodedVideo ?: 0L, values?.readBytes ?: 0L, player.playsFromStock)) {
            streamGivesUp("kein Bild seit ${pictureWait.missing(now) / 1000} s")
            return true
        }
        pictureMissing = !pictureWait.counts(now)
        return false
    }

    /**
     * Once per tick (iOS `checkStandstill` + `imageFlow`): if the clock stands although VLC plays, or
     * it runs but no new frame arrives, `StreamWatch` decides whether to rebuild.
     */
    private fun streamCheck() {
        // Before the first frame the stream still seeks its start position; that is not a hang (iOS `firstPoint`).
        val now = SystemClock.elapsedRealtime()
        if (ended[0] || switches || fromSlab() || !imageFree || !player.isPlaying) { standstill.rest(now); return }
        val t = player.time
        val values = player.counters()
        val before = standstill.lastTime
        val look = standstill.look(now, t, values?.readBytes ?: 0L, values?.displayedPictures ?: -1L)
        if (!look.clockRuns) {
            if (look.advice != lastRat && look.advice != CoreWords.StreamWatchRat.NOT_YET) AppLog.writeOut("[Netz] Uhr steht bei ${t / 1000} s → ${look.advice}")
            lastRat = look.advice
            look.reason?.let { newConnect(it) }
            return
        }
        // The clock runs again and pictures come: a rebuild succeeded.
        if (restoring && before > 0 && pictureWait.counts(now)) {
            restoring = false
            AppLog.writeOut("[Netz] wiederhergestellt bei ${t / 1000} s")
            if (tracksPostLayout && player.audioTracksCount > 0) { tracksPostLayout = false; languagesApply() }
        }
        lastRat = ""
        look.reason?.let {
            // Decoded but not shown would be a slow device, not a dead stream: the log has to tell them apart.
            newConnect("$it (dekodiert ${values?.decodedVideo}, gezeigt ${values?.displayedPictures}, verloren ${values?.lostPictures})")
            return
        }
        // Record only what is plausible: after a drop this would otherwise be the end of the file.
        val spot = t / 1000.0
        if (!restoring && pictureWait.counts(now) && (duration <= 0 || spot < duration - 1)) { lastGoodPoint = spot; seenPoint = spot }
    }

    /** VLC reports end or error. `true` if it was a drop and the stream is being rebuilt. */
    private fun teardown(condition: String, decoderFailure: Boolean = false): Boolean {
        if (ended[0] || switches || fromSlab()) return false
        if (midFailed) return true
        // End or error before the jump brought a picture: the page at once, unless the jump went to the very end (F-283).
        if (imageFree && !decoderFailure && pictureWait.jumpOpen && (duration <= 0 || lastGoodPoint < duration - JUMP_END_MARGIN)) {
            streamGivesUp("$condition nach einem Sprung ohne Bild")
            return true
        }
        val freshValue = networkSwitchSince?.let { SystemClock.elapsedRealtime() - it < KernRules.streamWatchNetworkChangeDeadline() * 1000 } ?: false
        // The core decides what counts as a dead stream; a decoder failure never does.
        if (!KernRules.streamErrorIsDeadStream(decoderFailure, lastGoodPoint, duration, imageFree, freshValue)) return false
        AppLog.writeOut("[Netz] Zustand $condition: Strom tot bei ${lastGoodPoint.toInt()} s von ${duration.toInt()} s")
        run.launch { newConnect("Strom abgerissen") }
        return true
    }

    /**
     * **Reopen the stream and seek to the last good position** (iOS `newConnect`). Without network only
     * note it; `networkPresent` catches up. After a change Android reports several times; the 5 s lockout keeps
     * the stream from being rebuilt in a loop and never finishing.
     */
    private fun newConnect(reason: String) {
        val p = plan ?: return
        if (ended[0] || switches || midFailed || fromSlab() || lastGoodPoint <= 1) return
        // Paused, by Home or by the viewer: opened again with Play, never by the network alone.
        if (homeHeld || !player.wantsPlay) { restoring = false; waitsNetwork = false; rebuildOwed = true; AppLog.writeOut("[Netz] $reason, wartet auf Play"); return }
        // Already here: the UI says what is going on, and the tick holds the good position.
        restoring = true
        if (!networkReachable) {
            waitsNetwork = true
            AppLog.writeOut("[Netz] $reason, aber kein Netz — vorgemerkt bei ${lastGoodPoint.toInt()} s")
            return
        }
        val now = SystemClock.elapsedRealtime()
        val wait = 5000 - (now - lastNewLayout)
        if (wait > 0) {
            // After an end or error VLC no longer plays, so the watch does not fire again; without this second
            // attempt the notice would stay forever.
            if (!player.isPlaying) run.launch { delay(wait); if (restoring && !player.isPlaying) newConnect(reason) }
            return
        }
        lastNewLayout = now
        AppLog.writeOut("[Netz] $reason → Strom neu aufbauen bei ${lastGoodPoint.toInt()} s")
        powerGuardBackSet()
        end[0] = false
        // Apply the track choice by `TrackRule` again once the new stream runs; otherwise it brings VLC's
        // own preselection and disabled subtitles came back on by themselves (iOS).
        tracksPostLayout = true
        stopNow("Neuaufbau")
        app.rk.playbackPoint(lastGoodPoint)
        mediaOpen(p.url, lastGoodPoint)
    }

    /**
     * A manual seek from the bar, a key or a remote command. **In a group a request**: the display is
     * already at the target (`jumped(on:)` on iOS); the seek happens when the command comes back.
     */
    fun vault(target: Double) {
        if (inGroup) {
            val z = if (duration > 0) target.coerceIn(0.0, duration) else target.coerceAtLeast(0.0)
            position = z
            app.rk.syncPlayPleaseJump(z)
            return
        }
        jumpReally(target)
    }

    private fun jumpReally(target: Double) {
        lastJump = SystemClock.elapsedRealtime()
        val z = if (duration > 0) target.coerceIn(0.0, duration) else target.coerceAtLeast(0.0)
        nowOrAfter("Sprung") { player.time = (z * 1000).toLong() }
        position = z
        // The jump's target is the point that counts from here on: a rebuild loads there, never at the place left behind. A seek into the
        // last seconds is a seek to the end: the end-of-file event that follows is the end, not a dropped stream.
        lastGoodPoint = z
        if (imageFree) pictureWait.restart(lastJump, jump = true)
        // Immediately with the target position, queued and not awaited; also "seek to" from the dashboard.
        // The core holds the target until VLC is there, and the offer follows it at once.
        val answer = JSONObject(app.rk.jumpReported(z))
        holdAdopt(answer)
        if (answer.has("position")) {
            position = answer.getDouble("position")
            offeringAdopt(answer)
        }
        // The card's countdown restarts after a seek (seeking to the end must not advance immediately).
        if (overlay == CoreWords.Einblendung.CARD) fillNew++
    }

    private fun offeringAdopt(answer: JSONObject) {
        offeringArt = answer.optString("angebot", CoreWords.Angebot.NOBODY)
        offeringPost = if (answer.isNull("nach")) null else answer.getDouble("nach")
        offerText = answer.optString("angebotstext")
        overlay = answer.optString("einblendung", CoreWords.Einblendung.NOTHING)
        countdown = answer.optDouble("countdown", 0.0)
        countdownRest = answer.optInt("countdownRest", 0)
        countdownLength = answer.optDouble("countdownLaenge", 7.0)
        buttonCountdown = if (answer.has("knopfCountdown") && !answer.isNull("knopfCountdown")) answer.getDouble("knopfCountdown") else null
    }

    fun toggle() {
        jerk(Jerk.Medium)
        // Play on a headset or in the notification while the page "Verbindung unterbrochen" stands: another try.
        if (midFailed) { midAgain(); return }
        if (!running) {
            val held = chainHeld
            playPressed()
            if (held) return // see [playAnswered]
        }
        // In a group the button only flips when the command comes back, then for everyone at the same time.
        if (inGroup) { app.rk.syncPlayPleaseToggle(running); return }
        // Reported from VLC's `Playing`/`Paused` (`installEventListener`).
        if (!playerFree) { if (running) halt() else nowOrAfter("Weiter") { player.play() }; return }
        if (player.isPlaying) player.pause() else resume()
    }

    /**
     * **Resume at the viewer's request**, after a long pause a bit back (`PauseJumpBack`, iOS
     * `resume`). The position is set while stopped, then it plays: the first new frame is already the
     * earlier one, and the display takes the target at the same moment. Not before the first frame (the
     * start position is not set yet) and not in a group.
     */
    fun resume() {
        // Held before its first picture: the start gets its full time again.
        if (homeHeld && !imageFree) startedAt = SystemClock.elapsedRealtime()
        homeHeld = false
        if (rebuildOwed) { midAgain(); return }
        // At the end of the film Play starts it over (iOS `CorePlaybackBackend.resume`: `if ended { reload(at: 0) }`); Media3 stands
        // in STATE_ENDED there and a plain play() does nothing.
        FilmEnd.playFrom(end[0])?.let { start ->
            AppLog.writeOut("[Player] Ende: Play spielt von vorn")
            jumpReally(start)
            nowOrAfter("Weiter") { player.play() }
            return
        }
        if (imageFree && !restoring) {
            val target = app.rk.resumeTarget(pointNow(), inGroup || sharedAn)
            if (target >= 0) jumpReally(target)
        }
        nowOrAfter("Weiter") { player.play() }
    }

    fun tempoSet(new: Float) {
        tempo = new
        player.rateSet(new)
    }

    // MARK: Hold to fast-forward (mirrors `CorePlaybackBackend.holdBoost` + `startHold`/`endHold` in `PlayerScreen.swift`; the Android TV player uses the same two functions).

    /** Whether a finger on the picture runs the engine at `HOLD_RATE`; the pill at the top reads this. */
    var holdBoost by mutableStateOf(false); private set
    private var holdEnded = 0L

    /**
     * A tap that comes with the release of a hold is not a tap: it would pop the controls up or pause. True while the
     * hold runs (a child's click fires before the parent sees the release) and for 0.4 s after it.
     */
    fun justHeld() = holdBoost || (holdEnded > 0L && SystemClock.elapsedRealtime() - holdEnded < 400)

    /**
     * Hold on the picture: the engine runs at `HOLD_RATE`. **Straight to the engine, not through `tempoSet`**: the
     * temporary rate must never become the chosen speed (`tempo`: the menu mark, what the core builds the rows from).
     * `blocked` is the reason the screen refuses a hold now (layer, menu, lock, small window, not active), null if none.
     * Returns whether the hold started.
     */
    fun holdStart(blocked: String?, active: Boolean): Boolean {
        if (blocked != null) { AppLog.writeOut("[Player] Halten: abgelehnt, gesperrt ($blocked)"); return false }
        if (holdBoost) return false
        if (!active) { AppLog.writeOut("[Player] Halten: abgelehnt, App nicht aktiv"); return false }
        if (!playerFree || !player.isPlaying) { AppLog.writeOut("[Player] Halten: abgelehnt, spielt nicht"); return false }
        // Already at the hold rate or faster: nothing to boost.
        val chosen = tempo
        if (chosen >= HOLD_RATE) { AppLog.writeOut("[Player] Halten: abgelehnt, Engine"); return false }
        holdBoost = true
        player.rateSet(HOLD_RATE)
        AppLog.writeOut("[Player] Halten: ${HOLD_RATE}x an (gewaehlt ${chosen}x)")
        jerk(Jerk.Lightweight)
        return true
    }

    /** The finger left, or something took the picture away from it: the chosen speed goes on again. */
    fun holdEnd() {
        if (!holdBoost) return
        holdBoost = false
        holdEnded = SystemClock.elapsedRealtime()
        if (playerFree) player.rateSet(tempo)
        AppLog.writeOut("[Player] Halten: aus, zurueck auf ${tempo}x")
    }

    private companion object { const val HOLD_RATE = 2f; const val JUMP_END_MARGIN = 2.0 }

    fun imageFillingSet(new: Boolean) = pictureSet(if (new) de.paulherter.swiftly.rustcore.PlayerPictureMode.FILL else de.paulherter.swiftly.rustcore.PlayerPictureMode.ORIGINAL)

    fun pictureSet(mode: de.paulherter.swiftly.rustcore.PlayerPictureMode) {
        picture = mode
        player.pictureSet(mode)
        app.store.remember("bildfuellend", if (mode == de.paulherter.swiftly.rustcore.PlayerPictureMode.FILL) "1" else "0")
        app.store.remember("bildformat", pictureWord(mode))
    }

    /** The sleep timer lives in the core: this only sends the choice (0 = off) and reads back what the core holds. */
    fun sleepChoose(minutes: Int) { app.rk.sleepSet(minutes.takeIf { it > 0 }); sleepRead() }

    fun sleepEndOfEpisode() { app.rk.sleepEndOfEpisode(tempo); sleepRead() }

    private fun sleepRead() { sleepTime = app.rk.sleepMinutes() ?: 0; sleepEnd = app.rk.sleepIsEnd(); sleepDeadlineMs = app.rk.sleepDeadlineMs() }

    // Tracks: mirrors `VLCPlayerView` in `Sources/Shared/VLCPlayer.swift`.
    // The core decides via `TrackRule`/`TrackMapping`; only libVLC lives here.

    /** An external subtitle file of the episode: Jellyfin index, URL, MD5 of the URL. */
    private class SubtitleFile(val index: Long, val address: String, val attribute: String, val format: String? = null)
    private val files = ArrayDeque<SubtitleFile>()
    /** The file whose track is currently expected, since when, and which subtitle tracks existed before. */
    private var fileLoads: SubtitleFile? = null
    private var fileSince = 0L
    private var tracksPreFile: Set<Int> = emptySet()
    /**
     * **VLC track ID -> identifier as in libVLC 4** (`<md5 of the URL>/spu/<n>`). libVLC 3 does not put the
     * MD5 before the track; the track that appears new after attaching a file is its own.
     */
    private val fileTracks = HashMap<Int, String>()
    /** Jellyfin index -> MD5 of the address, for Media3, which gets the files right when opening. */
    private val fileAttributes = HashMap<Long, String>()
    private var tracksSelected = false

    /** New per episode: fetch the files from the plan and give their signature to the core. None from disk. */
    private fun filesPrepare() {
        files.clear(); fileLoads = null; fileTracks.clear(); fileAttributes.clear(); tracksSelected = false
        val list = runCatching { JSONArray(app.rk.subtitleFiles()) }.getOrNull() ?: return
        for (i in 0 until list.length()) {
            val o = list.getJSONObject(i)
            val address = o.getString("adresse")
            val attribute = java.security.MessageDigest.getInstance("MD5").digest(address.toByteArray(Charsets.UTF_8))
                .joinToString("") { "%02x".format(it) }
            app.rk.subtitleAttributeSet(o.getLong("index"), attribute)
            files.addLast(SubtitleFile(o.getLong("index"), address, attribute, o.optString("format").takeIf { it.isNotEmpty() }))
            fileAttributes[o.getLong("index")] = attribute
        }
    }


    /** The tracks of one kind as JSON for the core, with language, codec and channels from the media where known. */
    private fun tracksJson(audio: Boolean, playableOnly: Boolean = false): String {
        val list = (if (audio) (if (playableOnly) player.audioTracksPlayable else player.audioTracks) else player.spuTracks)?.filter { it.id >= 0 }.orEmpty()
        val details = player.trackDetails()
        val a = JSONArray()
        for (t in list) {
            // With Media3 the track of a file carries its Jellyfin index (`TrackDetail.file`).
            val file = fileTracks[t.id] ?: details[t.id]?.file?.let { i -> fileAttributes[i]?.let { "$it/spu/0" } }
            val m = if (file == null) details[t.id] else null
            a.put(JSONObject().apply {
                put("id", t.id)
                put("kennung", file ?: ((if (audio) "audio/" else "spu/") + t.id))
                put("name", t.name.orEmpty())
                m?.language?.takeIf { it.isNotEmpty() }?.let { put("sprache", it) }
                m?.fourcc?.takeIf { it != 0 }?.let { put("fourcc", it) }
                m?.takeIf { it.audio }?.channels?.takeIf { it > 0 }?.let { put("kanaele", it) }
            })
        }
        return a.toString()
    }

    /**
     * Audio and subtitles by `TrackRule`, once per title when the tracks are known: manual choice per
     * series or movie, settings, server defaults, forced subtitles, otherwise off.
     */
    private fun languagesApply() {
        val e = app.settings
        val answer = JSONObject(app.rk.tracksSelect(
            tracksJson(true, playableOnly = true), tracksJson(false), player.audioTrack.toLong(), e.audioLanguage, e.subtitleLanguage,
            e.subtitleAutomatic, app.store.rememberValue(AUDIO_JE_TITLE) ?: "{}", app.store.rememberValue(UT_JE_TITLE) ?: "{}",
            // The language of the device (not of the app): the start rule takes it after the settings.
            Locale.getDefault().toLanguageTag()))
        if (answer.has("ton") && !answer.isNull("ton")) player.audioTrack = answer.getInt("ton")
        // Actively turn off: the file often brings its own preselection.
        player.spuTrack = answer.optInt("untertitel", -1)
        // The subtitle search's order was part of that choice (`order_subtitle`): once used, it is taken back.
        searchedTitle?.let { id -> app.rk.orderSubtitle(id, null); searchedTitle = null }
        tracksSelected = true
        app.logWrite()
        if (BuildConfig.DEBUG) debugTracks()
    }

    private var debugNextDone = false

    /** Debug builds: log the subtitle table of this title for the live runner and apply its launch extras. */
    private fun debugTracks() {
        fun table() = player.spuTracks?.filter { it.id >= 0 }.orEmpty()
        fun names() = trackList(false).joinToString("|") { "${it.first}:${it.second}" }
        AppLog.writeOut("[Spuren] ${plan?.itemId} untertitel=" + names() + " gewaehlt=${player.spuTrack}")
        run.launch {
            delay(2500)
            // External files arrive after the first table: log it again and apply the choice on the settled table.
            val list = table()
            AppLog.writeOut("[Spuren] spaeter ${plan?.itemId} untertitel=" + names() + " gewaehlt=${player.spuTrack}")
            DebugPlay.subtitle?.let { i -> nowOrAfter("Test-Untertitel") { player.spuTrack = if (i < 0) -1 else list.getOrNull(i)?.id ?: -1 }; AppLog.writeOut("[Spuren] Test: Untertitel $i von ${list.size}") }
            DebugPlay.pauseAt?.let { at -> DebugPlay.pauseAt = null; nowOrAfter("Test-Pause") { player.pause() }; delay(700); vault(at); delay(2000); AppLog.writeOut("[Test] pausiert bei $at") }
            if (DebugPlay.seekTokens.isNotEmpty()) {
                val seeks = DebugPlay.seekTokens; DebugPlay.seekTokens = emptyList(); val gap = DebugPlay.seekGapMs
                run.launch {
                    while (true) { AppLog.writeOut("[SrtProbe] pos=${player.time} cue=" + player.cueText.replace('\n', ' ')); delay(250) }
                }
                delay(4000)
                for (tok in seeks) {
                    val t = if (tok.startsWith("r")) (player.time / 1000.0 + tok.drop(1).toDouble()) else tok.toDouble()
                    AppLog.writeOut("[SrtProbe] seek $t"); vault(t); delay(gap)
                }
                delay(6000)
                AppLog.writeOut("[SrtProbe] done")
            }
            DebugPlay.reload?.let { what ->
                DebugPlay.reload = null
                val before = player.isPlaying
                when (what) {
                    "quality" -> qualitySwitch()
                    "subtitle" -> { AppLog.writeOut("[Test] Untertitel von Hand: Spur ${list.firstOrNull()?.id} von ${list.size}"); subtitleFromHand(list.firstOrNull()?.id ?: -1) }
                }
                delay(4000)
                AppLog.writeOut("[Test] nach $what: vorher spielt=$before, jetzt spielt=${player.isPlaying} laeuft=$running position=${position.toInt()}")
            }
            if (DebugPlay.next && !debugNextDone) {
                debugNextDone = true
                delay(1500); AppLog.writeOut("[Test] naechste Folge"); nextEpisode()
            }
        }
    }

    /** Chosen by hand: applies at once and to the whole series. */
    fun audioFromHand(id: Int) {
        if (serverAudio().isNotEmpty()) { audioFromServerList(id); return }
        player.audioTrack = id
        app.store.remember(AUDIO_JE_TITLE, app.rk.audioFromHand(tracksJson(true, playableOnly = true), id.toLong(), app.store.rememberValue(AUDIO_JE_TITLE) ?: "{}"))
    }

    /** The audio tracks of the server for the open title (empty for a copy on the device: the player's own list then). */
    private fun serverAudio(): List<ServerAudio> = serverAudioRead(app.rk.audioServerList())

    /** The id the audio menu shows as chosen: the server's track index, or the player's id without a server list. */
    fun audioSelectedId(): Int = audioSelectedOf(serverAudio()).takeIf { it >= 0 } ?: if (serverAudio().isEmpty()) player.audioTrack else -1

    /**
     * A row of the server list was picked (`index` is the server's stream index). A track the player holds itself is selected
     * there (Direct Play); any other one is asked of the server and the title reloads at the position, as for a quality change,
     * so a transcode delivers it too.
     */
    private fun audioFromServerList(index: Int) {
        val memory = app.store.rememberValue(AUDIO_JE_TITLE) ?: "{}"
        val playerId = app.rk.audioPlayerTrack(tracksJson(true), index.toLong())
        val decodable = player.trackDetails()[playerId.toInt()]?.supported ?: true
        when (val pick = audioPick(index, playerId, decodable)) {
            is AudioPick.Direct -> {
                player.audioTrack = pick.playerId
                app.store.remember(AUDIO_JE_TITLE, app.rk.audioFromHand(tracksJson(true), pick.playerId.toLong(), memory))
            }
            is AudioPick.Reload -> {
                app.store.remember(AUDIO_JE_TITLE, app.rk.audioReloadOrder(pick.serverIndex.toLong(), memory))
                run.launch { qualitySwitch() }
            }
        }
    }

    /** `-1` means off; that also applies to the whole series, the next episode stays without. */
    fun subtitleFromHand(id: Int) {
        player.spuTrack = id
        app.store.remember(UT_JE_TITLE, app.rk.subtitleFromHand(tracksJson(false), id.toLong(), app.store.rememberValue(UT_JE_TITLE) ?: "{}"))
    }

    /** The title whose reload carries the subtitle search's order (taken back once `languagesApply` has used it). */
    private var searchedTitle: String? = null

    /** The server can search subtitles for this title (Jellyfin, Emby; not Plex, not a downloaded file). */
    fun canSearchSubtitles(): Boolean {
        val account = app.rk.account() ?: return false
        return plan?.itemId?.isNotEmpty() == true && plan?.url?.startsWith("file") != true &&
            runCatching { subtitleSearchOffered(account) }.getOrDefault(false)
    }

    /** The core's search of the running title, asked in the language of the settings. */
    fun subtitleSearchVm(): SubtitleSearchVm? {
        val account = app.rk.account() ?: return null
        val id = plan?.itemId?.takeIf { it.isNotEmpty() } ?: return null
        return runCatching { app.rk.core().subtitleSearchVm(account, Texts.language, id, app.settings.subtitleLanguage) }.getOrNull()
    }

    /**
     * The server has the new track (`index` = its stream index, from the core's search part): order it, then reload the
     * title at the position (the quality path). The core's track rule maps the index to the player's track (`tracksSelect`),
     * so nothing here matches names.
     */
    fun subtitleAdded(index: Long?) {
        val id = plan?.itemId?.takeIf { it.isNotEmpty() }
        if (index != null && id != null) { app.rk.orderSubtitle(id, index); searchedTitle = id }
        run.launch { qualitySwitch() }
    }

    /** Audio "Deutsch · AAC · 5.1", subtitles with format, "Erzwungen", "Hörgeschädigt", "Datei", instead of libVLC's "Track 1 - [English]". */
    fun trackList(audio: Boolean): List<Pair<Int, String>> {
        // Audio: the server's own list, so tracks the device cannot decode are there too (picking one reloads the stream).
        if (audio) serverAudio().takeIf { it.isNotEmpty() }?.let { list -> return list.map { it.index to it.text } }
        val names = runCatching { JSONObject(app.rk.trackNames(tracksJson(true, playableOnly = true), tracksJson(false))) }.getOrNull() ?: return emptyList()
        val a = names.optJSONArray(if (audio) "ton" else "untertitel") ?: return emptyList()
        return (0 until a.length()).map { a.getJSONObject(it) }.map { o ->
            val parts = listOfNotNull(o.getString("text"),
                translated("Erzwungen").takeIf { o.optBoolean("erzwungen") },
                translated("Hörgeschädigt").takeIf { o.optBoolean("hoergeschaedigt") },
                translated("Datei").takeIf { o.optBoolean("datei") })
            o.getInt("id") to parts.joinToString(" · ")
        }
    }

    /** Count only while someone is looking; same tick as `PlaybackTick`, for the same reason. */
    suspend fun techBadgeTick(active: Boolean) {
        if (!active || plan == null) { techLive = null; return }
        fun rows() = JSONArray(app.rk.techFixed(app.settings.techBadgeMeasure)).let { a ->
            (0 until a.length()).map { a.getJSONObject(it).let { o ->
                TechRow(o.fieldText("schluessel")?.let { k -> translated(k) }, o.getString("text"), o.getString("art"), o.optBoolean("kopf"))
            } }
        }
        techFixed = rows()
        // A stored file has no server description: its own tracks, as Media3 reads them, say what plays (the core builds the same rows).
        val slab = plan?.url?.takeIf { it.startsWith("file:") }?.let { java.io.File(Uri.parse(it).path.orEmpty()) }
        if (slab != null) {
            var tracks = if (playerFree) player.fileTracks() else null
            for (i in 0 until 40) { if (tracks != null) break; delay(250); tracks = if (playerFree) player.fileTracks() else null }
            if (tracks != null) { app.rk.fileTracksSet(tracks, slab.length()); techFixed = rows() }
        }
        while (true) {
            // VLC counts in `int`, which overflows past 2 GB; `PlayerEngine.counters` reads it unsigned.
            val values = if (playerFree) player.counters() else null
            if (values != null) {
                techLive = JSONObject(app.rk.techTick(
                    values.readBytes, values.demuxReadBytes, values.displayedPictures, values.lostPictures,
                    values.decodedVideo, values.decodedAudio, values.playedAbuffers, values.lostAbuffers,
                    values.demuxCorrupted, values.demuxDiscontinuity, position, player.isPlaying))
            }
            delay(2000)
        }
    }

    /**
     * **The state for the group, on every display tick** (`bridgeCatchUp` on iOS): title, whether the
     * picture is up and no change is running, the displayed position (after a seek the target, until VLC
     * is there) and whether VLC plays. Between ticks the core advances the position with the clock.
     */
    private fun sharedReport(wish: PlayRequest) {
        val m = mark
        if (m <= 0) return
        app.rk.syncPlayTick(m, plan?.itemId ?: wish.id, imageFree && !switches && !restoring, position, player.isPlaying)
    }

    /**
     * **The group's steps as soon as the session issues them**, at the time it computed, not on the next
     * tick. Ends when the core has detached the player (empty answer).
     */
    private suspend fun stepRun(m: Long) {
        while (true) {
            val raw = runCatching { withContext(Dispatchers.IO) { app.rk.syncPlayStep(m).await() } }.getOrNull()
            if (raw.isNullOrEmpty() || mark != m) return
            val o = JSONObject(raw)
            when (o.optString("art")) {
                // libVLC: `play()` and `pause()` set the state, they do not toggle.
                "weiter" -> nowOrAfter("Weiter") { playHere() }
                "anhalten" -> halt()
                "springen" -> jumpReally(o.optDouble("wert", position))
                // The group watches something else: switch in the open player, from the group's position.
                "laden" -> {
                    val title = o.optString("titel")
                    val since = o.optDouble("wert", 0.0)
                    if (plan?.itemId == title) jumpReally(since)
                    else run.launch { changeTo(title, "Die Folge konnte nicht geladen werden.", since) }
                }
            }
        }
    }

    /**
     * Open, then the tick. Mirrors `observe()` in `Sources/tvOS/PlayerScreen.swift`, with the URL choice
     * (disk before server) and the remote commands from `PlayerPage` that existed before.
     */
    suspend fun openAndTick(wish: PlayRequest, close: () -> Unit) {
        // **If the title belongs to the group, join right away**, before opening, like `onAppear` on iOS.
        // The tick reports "ready" only when the picture is up.
        mark = runCatching { withContext(Dispatchers.IO) { app.rk.syncPlayConnect(wish.id).await() } }.getOrDefault(0L)
        if (mark > 0) run.launch { stepRun(mark) }
        val opened = opening.run({ startMoves(PlayerStartVeilEvent.ENGINE_ERROR) }) {
            // **Disk before any server**; in flight mode a timeout would wait otherwise.
            val slab = app.downloads.file(wish.id)
            val entries = app.downloads.entries(wish.id)
            val answer = if (slab != null && entries != null) {
                val image = app.downloads.imageFile(entries.id).takeIf { it.exists() }?.let { "file://" + it.absolutePath }.orEmpty()
                app.rk.playbackFromTheSlab(entries.json().toString(), slab.absolutePath, image)
            } else {
                // The subtitle look's file switch decides which subtitle files the plan carries.
                app.qualityReport()
                withContext(Dispatchers.IO) { app.rk.playbackOpen(wish.id, wish.sourceID, mark > 0).await() }
            }
            // Rebuilt after process death: the core's chain holds (no automatic episode), and the title waits for the viewer.
            if (startsPaused(wish)) app.rk.playbackScreenLost()
            launch(playPlanRead(answer), wish.since, paused = startsPaused(wish))
        }
        if (!opened) return
        var onlyTime = false
        val closeState = app.playerClose.intValue
        while (true) {
            // The core sets the pace: a paused title is polled slowly, and a play event wakes the loop at once.
            kotlinx.coroutines.withTimeoutOrNull(tickPace) { tickWake.receive() }
            // Account switch or sign-out: this player first, with the stop for the old account.
            if (app.playerClose.intValue != closeState) { finish(close); return }
            // If a stop or open is still queued on the VLC thread, every question to VLC would wait here.
            if (!playerFree) continue
            // **Only the time in between** (mirrors iOS `observe`): in the half-second tick it started late
            // after playing and counted unevenly.
            // At the end every tick is a full one, so the close (or the menu that held it) is not a slow tick late.
            onlyTime = !onlyTime && !end[0]
            if (onlyTime) {
                if (!switches && imageFree && !restoring) {
                    val z = app.rk.displayTime((player.time / 1000.0).coerceAtLeast(0.0), atPush)
                    if (z >= 0 && !atPush) position = z
                }
                sharedReport(wish)
                continue
            }
            // **Commands from the dashboard or another device**; the socket deposits them.
            runCatching { JSONArray(app.rk.remoteCommands()) }.getOrNull()?.let { a ->
                for (i in 0 until a.length()) {
                    val b = a.getJSONObject(i)
                    when (b.optString("art")) {
                        "pause" -> pauseAsked()
                        "weiter" -> if (!player.isPlaying) toggle()
                        "umschalten" -> toggle()
                        // **Another device takes over** (the notice came shortly before): the picture leaves as a card
                        // (`HandoffExit`). Otherwise, dashboard or another app, as usual.
                        "stopp" -> {
                            val target = app.rk.handoffTargetTake()
                            if (target.isNotEmpty() && handIn(target, close)) return
                            finish(close); return
                        }
                        "springen" -> vault(b.optDouble("wert", position))
                        "vor" -> vault(position + preS)
                        "zurueck" -> vault(position - backS)
                        "naechste" -> if (hasNext) nextEpisode()
                        // Mirrors `case .previous: break` in `PlayerScreen.swift` (tvOS/iOS): no effect.
                    }
                }
            }
            app.logWrite()
            // During the change the tick is silent; the old stream's time would already belong to the new episode.
            if (switches) { sharedReport(wish); continue }
            if (!pictureCheck() && !firstFrameCheck()) streamCheck()
            comeBackCheck()
            delayCatchUp()
            val length = (player.length / 1000.0).coerceAtLeast(0.0)
            // During the rebuild the last good position, not VLC's time: after a drop that jumps to the end.
            val reported = if (timeHeld) lastGoodPoint else (player.time / 1000.0).coerceAtLeast(0.0)
            // "Next episode automatically" off: the core offers no card, so nothing advances by itself.
            app.rk.nextAutomaticSet(app.settings.nextAutomatic)
            // **One loading from the press to the running film.** The tracks are chosen as soon as the file names them, still behind the loader:
            // a subtitle track that is on makes the player read from a little earlier, and doing that after the first picture showed the
            // film, then black, then the loader once more.
            if (!imageFree && !tracksSelected && player.tracksArrived && player.audioTracksCount > 0) languagesApply()
            val prepares = !imageFree && player.pictureHidden
            val answer = JSONObject(app.rk.playbackTick(
                if (timeHeld) maxOf(length, duration) else length, reported, showsImage[0] && !prepares, player.isPlaying && !prepares,
                player.audioTracksCount > 0, atPush, app.settings.introOutroAutomatic))
            if (startVeil == PlayerStartVeil.OPENING && !imageFree && !homeHeld &&
                SystemClock.elapsedRealtime() - startedAt > playerStartTimeoutSeconds() * 1000)
                startMoves(PlayerStartVeilEvent.TIMED_OUT)
            val answered = answer.optBoolean("ladeschirmWeg")
            val uncovers = !imageFree && veilLifts(answered, veilOwed, startVeil == PlayerStartVeil.FAILED, showsImage[0] || player.isPlaying)
            veilOwed = (veilOwed || answered) && !uncovers && !imageFree
            if (uncovers) {
                imageFree = true
                startMoves(PlayerStartVeilEvent.PICTURE)
                // From a handover: the card now zooms onto the picture, the audio fades in.
                Handoff.imagePresent(app, plan?.itemId ?: wish.id)
                if (handoffFadeIn) {
                    handoffFadeIn = false
                    run.launch { for (i in 1..12) { delay(50); nowOrAfter("Aufblenden") { player.volume = i * 100 / 12 } } }
                    AppLog.writeOut("[Ton] blendet auf (Übergabe)")
                }
                // The new episode's first frame is up: the card's preview image may fade out.
                cardsSwitch?.takeIf { it.imageSince == null }?.let {
                    val since = SystemClock.elapsedRealtime() - it.beginning
                    cardsSwitch = it.copy(imageSince = since)
                    AppLog.writeOut("[Karte] erstes Bild nach $since ms")
                }
            }
            if (answer.optBoolean("spurenAnwenden") && !tracksSelected) languagesApply()
            // After a seek the core returns the target position until VLC is there.
            if (!atPush && answer.has("position")) position = answer.getDouble("position")
            // A file whose header has no length (a cue-less MKV) reports none: the core's answer then carries the item's known runtime.
            if (!(restoring || midFailed) || length > 0) duration = if (length > 0) length else answer.optDouble("dauer", 0.0).takeIf { it > 0 } ?: length
            // On the page "Verbindung unterbrochen" the server is looked for: no slow tick there.
            tickPace = if (midFailed) 250L else answer.optLong("tickMs", 250L).coerceIn(250L, 10_000L)
            // Paused for the core's idle timeout: the media foreground service ends (it returns on play).
            if (answer.optBoolean("idle")) PlaybackService.from(context)
            if (imageFree && position > 0 && !ended[0]) app.playSlot.playing(wish, PlayRequest(plan?.itemId ?: wish.id, position, if ((plan?.itemId ?: wish.id) == wish.id) wish.sourceID else ""))
            sessionReport()
            // If the card was up, it zooms into the picture on expiry (`toNextEpisode(fromCard: cardBefore)`).
            val cardBefore = overlay == CoreWords.Einblendung.CARD
            // The core's sleep timer ran out: it has cleared its minutes; pause and say so.
            if (answer.optBoolean("schlafAbgelaufen")) {
                halt()
                sleepFired++
                hint = translated("Schlafzeit abgelaufen.")
            }
            sleepRead()
            // The core holds the chain of automatic episodes: pause once and say its one-time line, like Apple.
            holdAdopt(answer)
            val still = answer.optString("schaustDuNoch", "")
            if (still.isEmpty()) chainHeld = false
            else if (!chainHeld) {
                AppLog.writeOut("[Kette] gehalten: $still")
                chainHeld = true; chainHeldCount++
                halt(); hint = still
            }
            if (answer.has("angebot")) offeringAdopt(answer)
            // "Skip intro and outro automatically": the offer shows first (button fill / card countdown); the core
            // reports the press only when that has run out, and closing the offer cancels it.
            if (answer.optBoolean("autoUeberspringen")) { AppLog.writeOut("[Abschnitt] überspringt automatisch"); offeringRun() }
            sharedReport(wish)
            // **Prepare the next episode** while this one still plays; when and over which network is decided
            // by the core (`Prebuffer`): from three minutes before the end, Wi-Fi or cable without data saver.
            if (!switches && app.rk.prebufferDue(position, duration, networkFavorable())) {
                run.launch(Dispatchers.IO) { app.rk.episodePrepare().await(); app.logWrite() }
            }
            // Whether automatic is decided by the core (card, not cancelled; if it counts, it owns this).
            if (answer.optBoolean("weiterschalten")) {
                if (cardBefore) AppLog.writeOut("[Karte] Countdown abgelaufen")
                nextEpisode(fromCard = cardBefore)
            }
            // **A title that ran out with nothing after it closes the player**, back to the page before it, as with the X.
            else if (closesNow(answer.optDouble("dauer", 0.0).takeIf { it > 0 } ?: duration)) {
                AppLog.writeOut("[Player] Ende: nichts folgt, der Player schließt")
                finish(close)
                return
            }
            // A stream that broke off (or a group that still picks) stands on its last picture with the controls. Nothing is reported
            // here: the session stays the core's until the close reports it, so Play and a step back still run through the core.
            else if (FilmEnd.standsAtEnd(end[0], hasNext, endShown, keptOpen || atPush)) endShown = true
        }
    }
}

/**
 * Mirrors `PlayerScreen` in `Sources/iOS/PlayerScreen.swift`.
 *
 * **Decisions live in the package; here only picture and finger.** `PlayItem` (above) holds VLC,
 * the tick and the reports; the TV uses the same piece (`tv/TvPlayer.kt`).
 *
 * - Controls appear fast (`Select`) and leave slowly (`Emphasized`), after 4 s idle; not while paused,
 *   dragging or with a sheet open.
 * - **A tap toggles after 260 ms**; a second one before that seeks and leaves the controls as they
 *   were (toggling at once and reverting flashed on every double tap).
 * - The center pauses, also with hidden controls; whoever taps there means the button.
 * - Two fingers switch hard between fit and fill; a smooth zoom that lands wrong looked more broken
 *   on iOS than a toggle.
 * - The position is read **before** pausing: VLC resets its clock on pause.
 */
@Composable
fun PlayerPage(app: SwiftlyApplication, wish: PlayRequest?, smallWindow: Boolean, imageImage: () -> Boolean, live: LiveStore? = null, close: () -> Unit) {
    val context = LocalContext.current
    val run = rememberCoroutineScope()
    val jerk = rememberJerk()
    // Landscape, hidden system bars and "keep screen on" are set by `PlayerActivity` before the first
    // frame (mirrors `PlayerFrame` on iOS). Set here, the player rotated to landscape only after opening,
    // rotated back once more on close, and the bars flashed on teardown.

    val mediaWork = remember { PlayItem(app, context, run, jerk).also { w -> w.seed = wish?.let { (it.head ?: app.rk.playSeed(it.id).takeIf { s -> s.isNotEmpty() })?.let { j -> playSeedRead(j) } } } }
    // Live mode: the picture is the live store's engine, the menus and the words are the live session's; everything that belongs to a
    // title (seeking, chapters, next episode, progress, segments, preview) stays unused and the title's own engine is never started.
    val isLive = live != null
    var liveFrameSeen by remember { mutableStateOf(false) }
    val liveStandsUp = live != null && live.phase is de.paulherter.swiftly.rustcore.LivePhase.Playing
    LaunchedEffect(liveStandsUp, live?.waitingForPicture) { liveFrameSeen = liveStandsUp && (liveFrameSeen || live?.waitingForPicture == false) }
    val pictureUp = if (live != null) liveStandsUp && (liveFrameSeen || !live.waitingForPicture) else mediaWork.imageFree
    val running = if (live != null) liveStandsUp else mediaWork.running
    val liveRow = live?.playerRow
    val leave: () -> Unit = if (live != null) ({ live.stop(); close() }) else ({ mediaWork.finish(close) })
    // The takeover poll rests while the player is open: the player asks for "Übergeben an …" itself, every few seconds, so a TV
    // that starts Swiftly during the film appears in the menu.
    LaunchedEffect(Unit) { while (true) { app.playTargetsRefresh(); kotlinx.coroutines.delay(5000) } }
    // **Re-attach the video surface** if Android tore it down on moving to the background; otherwise
    // audio kept playing and the picture stayed black until restart.
    val area = remember { arrayOfNulls<android.widget.FrameLayout>(1) }
    val captionArea = remember { arrayOfNulls<android.widget.FrameLayout>(1) }
    @Suppress("DEPRECATION")
    val lifeRun = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    val smallWindowNow by rememberUpdatedState(smallWindow)
    DisposableEffect(lifeRun) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (live != null) {
                // The session runs while the screen is in front or in the small window; it holds when the screen is gone.
                if (event == androidx.lifecycle.Lifecycle.Event.ON_START) { live.visible(true); live.background(false) }
                if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP && !smallWindowNow) { live.visible(false); live.background(true) }
                if (event == androidx.lifecycle.Lifecycle.Event.ON_START && !live.engine.isAttached()) area[0]?.let { live.attach(it) }
                return@LifecycleEventObserver
            }
            if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) mediaWork.backgroundReport()
            if (event == androidx.lifecycle.Lifecycle.Event.ON_START && !mediaWork.player.isAttached()) {
                area[0]?.let { mediaWork.player.attach(it) }
                captionArea[0]?.let { mediaWork.player.attachCaptions(it) }
            }
        }
        lifeRun.addObserver(observer)
        onDispose { lifeRun.removeObserver(observer) }
    }
    var visible by remember { mutableStateOf(true) }
    // A seek ended the hold (the core says `weiterspielen`): playback goes on and the controls stay up.
    LaunchedEffect(mediaWork.holdReleasedCount) { if (mediaWork.holdReleasedCount > 0) visible = true }
    var screenLocked by remember { mutableStateOf(false) }
    var touched by remember { mutableIntStateOf(0) }
    var leap by remember { mutableStateOf<Jump?>(null) }
    var tickBack by remember { mutableIntStateOf(0) }
    var tickPre by remember { mutableIntStateOf(0) }
    /**
     * **One of the three layers**: audio & subtitles, episodes, settings (mirrors `PlayerLayer` on iOS).
     * Full screen above the video; the controls below give way.
     */
    var openLayer by remember { mutableStateOf<String?>(null) }
    /** The last opened layer; stays on close so the title still sits above the episodes while they fade out. */
    var lastOpened by remember { mutableStateOf<String?>(null) }
    val settingsConfig = LocalConfiguration.current
    val portrait = settingsConfig.orientation == Configuration.ORIENTATION_PORTRAIT
    // iOS `narrow`: window under 500 wide, i.e. portrait on a phone.
    val narrow = settingsConfig.screenWidthDp < 500
    val margin = playerEdge(portrait)

    DisposableEffect(mediaWork) {
        if (!isLive) mediaWork.installEventListener()
        onDispose { if (live != null) { live.detach(); mediaWork.session.release() } else mediaWork.cleanUp() }
    }

    DisposableEffect(mediaWork.session) {
        if (!isLive) mediaWork.installSession()
        onDispose { if (!isLive) mediaWork.sessionCleanUp() }
    }
    // Title, series, episode, length and the still image; the image follows, the rest is there at once.
    LaunchedEffect(mediaWork.plan, mediaWork.duration > 0) { if (!isLive) mediaWork.metaDataUpdate() }

    // Tech overlay: the fixed lines once per title, the counted ones every two seconds: fast enough to
    // watch a stutter, slow enough to read the numbers. Runs only while visible: a forgotten counter
    // would itself be the load it measures.
    LaunchedEffect(app.settings.techBadge, mediaWork.plan) { if (!isLive) mediaWork.techBadgeTick(app.settings.techBadge) }

    // Preload the series and the current season as soon as the player shows an episode, so the episode
    // layer is ready on first open (mirrors `EpisodesLayer.preload` on iOS).
    LaunchedEffect(mediaWork.plan?.itemId) {
        val p = mediaWork.plan
        if (p != null && p.episode && p.seriesIdentifier != null) episodesPreload(app, p.seriesIdentifier, p.seasonIdentifier)
    }

    val unfoldLayer: (String) -> Unit = { which -> touched++; lastOpened = which; openLayer = which }
    val layerClose: () -> Unit = { openLayer = null; visible = true; touched++ }

    BackHandler(enabled = openLayer != null) { layerClose() }
    BackHandler(enabled = openLayer == null) { leave() }
    // The core's menus (box under the bar's buttons, and the season button of the Folgen panel).
    val menuSession = remember { PlayerMenuSession() }
    var seasonList by remember { mutableStateOf<List<Season>>(emptyList()) }
    var seasonShown by remember { mutableStateOf<String?>(null) }
    var seasonChosen by remember { mutableStateOf<String?>(null) }
    BackHandler(enabled = menuSession.kind != null) { menuSession.close() }

    // Open, then the tick.
    LaunchedEffect(wish, mediaWork.openTry) { if (wish != null) mediaWork.openAndTick(wish, close) }
    // **Display rate to the film, at most 60 Hz** (`PlayerEngine.displayRateKeep`). Once a second: cheap when
    // nothing changed, and it catches a rebuilt surface (small window, episode change).
    LaunchedEffect(wish) {
        while (!isLive) {
            delay(1000)
            if (mediaWork.playerFree && pictureUp) mediaWork.player.displayRateKeep(
                if (android.os.Build.VERSION.SDK_INT >= 30) runCatching { context.display }.getOrNull() else null)
        }
    }

    val sheetOpen = app.sheet.value != null
    // The overlay follows the intended controls (mirrors `onChange(of: controlsVisible)` on iOS): on
    // open it is already "on", and its first hide does not dismiss "skip recap".
    LaunchedEffect(visible) { if (!isLive) mediaWork.controlsChanged(visible) }
    // Take nothing away while paused, not while seeking, and not while a layer is open (iOS `!layerOpen`).
    // TalkBack: the controls stay (iOS `!voiceOverAn`).
    val assistive = remember(context) {
        (context.getSystemService(Context.ACCESSIBILITY_SERVICE) as? android.view.accessibility.AccessibilityManager)
            ?.isTouchExplorationEnabled == true
    }
    LaunchedEffect(mediaWork.sleepFired) { if (mediaWork.sleepFired > 0) visible = true }
    // A title that stands at its end (broken off, or a group that still picks) brings the controls up; the 4 s hide below never runs
    // then, since nothing plays.
    LaunchedEffect(mediaWork.endShown) { if (mediaWork.endShown) visible = true }
    // A box hanging from a button ("Übergeben an …") keeps the controls it hangs from, like the system menu on iOS
    // (set from inside the player's menu host below).
    var boxOpen by remember { mutableStateOf(false) }
    // The end of the title does not close the player under an open menu or sheet.
    androidx.compose.runtime.SideEffect { mediaWork.keepOpen(openLayer != null || menuSession.isOpen || sheetOpen || boxOpen) }
    LaunchedEffect(visible, running, mediaWork.atPush, sheetOpen, touched, openLayer, menuSession.kind, boxOpen) {
        if (!assistive && visible && running && !mediaWork.atPush && !sheetOpen && openLayer == null && menuSession.kind == null && !boxOpen) { delay(4000); visible = false }
    }
    HintTimer(mediaWork.hint, mediaWork.hintStays || mediaWork.chainHeld) { mediaWork.hint = null }
    LaunchedEffect(leap) { if (leap != null) { delay(700); leap = null } }

    /** Mirrors `scrub` on iOS: button and double tap seek the same, both with feedback at the edge. */
    val scrub: (Int) -> Unit = { bearing ->
        val seconds = if (bearing < 0) mediaWork.backS else mediaWork.preS
        // Light, not medium: a ten-second seek is smaller than lifting the slider.
        jerk(Jerk.Lightweight)
        mediaWork.vault(mediaWork.position + bearing * seconds.toDouble())
        if (bearing < 0) tickBack++ else tickPre++
        // **Tapped repeatedly, it counts up**: +10 s, +20 s, +30 s, while the display of the previous seeks
        // in the same direction is still up.
        val untilFrom = leap?.takeIf { it.bearing == bearing }?.seconds ?: 0
        leap = Jump(bearing, untilFrom + seconds, if (bearing < 0) tickBack else tickPre)
        if (visible) touched++
    }

    // **What is visible when**, the same three questions as on iOS: `scrimPresent` (controls intended,
    // picture up, not in the small window), `controlsPresent` (plus no layer open) and the standing title
    // (controls or episode layer). No controls before the first frame; otherwise they lay over the
    // loading screen, and the title bobbed up and down on an episode change.
    // A menu of the bar covers the screen like a layer: the controls and the title give way (iOS sheet), the season box does not count.
    val layerOpen = openLayer != null || (menuSession.isOpen && menuSession.kind != MenuKind.Seasons)
    mediaWork.smallWindow = smallWindow
    val shown = controlsUpFor(visible, mediaWork.chainHeld)
    val scrimPresent = shown && pictureUp && !smallWindow
    // A broken stream shows its page in the middle: only the top bar stays with it.
    val controlsPresent = scrimPresent && !layerOpen && !mediaWork.midFailed
    // **The top bar (title, meta line, capsule, X) is one thing from the first frame to playback** (mirrors `topBarPresent`):
    // everything in it is known before the stream answers, so it is up over the start veil and simply stays when the
    // picture arrives. Only the centre and the footer wait for the picture (`controlsPresent`).
    val topBarPresent = shown && !smallWindow && !layerOpen && (pictureUp || mediaWork.cardsSwitch == null)
    val titlePresent = topBarPresent && !smallWindow
    // Reduce Motion: the system's zero duration scale would turn every one of these fades into a cut (the controls came back in one
    // frame when a layer closed); they crossfade over `Motion.fadeReduced` at full duration scale (tvOS `controlsFade`).
    val reducedMotion = motionReduced()
    val topBarCoverage by animateAlphaAsState(if (topBarPresent) 1f else 0f, if (reducedMotion) Motion.fadeReduced() else fadeCurve(topBarPresent, layerOpen), reducedMotion, "kopfleiste")
    val scrimCoverage by animateAlphaAsState(if (scrimPresent) 1f else 0f, if (reducedMotion) Motion.fadeReduced() else fadeCurve(scrimPresent, false), reducedMotion, "schleier")
    val controlsCoverage by animateAlphaAsState(if (controlsPresent) 1f else 0f, if (reducedMotion) Motion.fadeReduced() else fadeCurve(controlsPresent, layerOpen), reducedMotion, "steuerung")
    // The captions stand above the bar while the controls show (the core's rule; Apple lifts them the same way).
    val barTop = remember { ControlsTop() }
    if (!isLive) SubtitleClearanceEffect(mediaWork.player, controlsPresent, barTop, layer = layerOpen)
    // The episode change: the picture steps back and comes forward again, the head names the new episode for a moment.
    val arrivals = remember { androidx.compose.runtime.mutableIntStateOf(0) }
    val pictureBack = rememberPlayerChange(!isLive && mediaWork.switches, mediaWork.plan?.itemId, pictureUp, covered = mediaWork.cardsSwitch != null, arrivals)
    val headFlash = rememberHeadFlash(if (isLive) null else mediaWork.plan?.itemId)
    val titleCoverage by animateAlphaAsState(if (titlePresent) 1f else 0f, if (reducedMotion) Motion.fadeReduced() else fadeCurve(titlePresent, layerOpen), reducedMotion, "titel")

    // **The overlay at the bottom right** (mirrors `offeringPresent`/`cardPresent`/`buttonPresent` on iOS): skip shows for
    // the first six seconds of the section, afterwards only with the controls; the "next episode" card
    // with controls closed. While they are open it waits (gone, countdown pauses) and the normal button
    // shows there.
    val offeringPresent = mediaWork.offeringArt != CoreWords.Angebot.NOBODY && mediaWork.offerText.isNotEmpty() && pictureUp && openLayer == null
        && !sheetOpen && !smallWindow && !mediaWork.switches && !mediaWork.atPush
        && (mediaWork.overlay != CoreWords.Einblendung.NOTHING || (controlsPresent && mediaWork.offeringArt == CoreWords.Angebot.NEXT && !app.settings.hideNextButton))
    val cardPresent = mediaWork.cardsSwitch != null || (offeringPresent && mediaWork.overlay == CoreWords.Einblendung.CARD)
    val buttonPresent = offeringPresent && mediaWork.overlay != CoreWords.Einblendung.CARD && mediaWork.cardsSwitch == null
    val cardScrim by animateAlphaAsState(if (cardPresent && mediaWork.cardsSwitch == null) 1f else 0f,
        if (reducedMotion) Motion.fadeReduced() else fadeCurve(cardPresent, false), reducedMotion, "kartenschleier")
    LaunchedEffect(cardPresent) {
        if (mediaWork.cardsSwitch == null) AppLog.writeOut(if (cardPresent) "[Karte] erscheint bei ${mediaWork.position.toInt()} s von ${mediaWork.duration.toInt()} s"
                                                         else "[Karte] geht (abgesagt oder Steuerung)")
    }

    // The hand-over answer: a failure shows the core's sentence for a moment; a sent channel just clears.
    if (live != null) when (val h = live.handoff) {
        is de.paulherter.swiftly.rustcore.LiveHandoffPart.Failed -> LaunchedEffect(h) { mediaWork.hint = h.reason; live.dismissHandoff() }
        is de.paulherter.swiftly.rustcore.LiveHandoffPart.Sent -> LaunchedEffect(h) { live.dismissHandoff() }
        else -> {}
    }
    val plan = mediaWork.plan
    // **The top bar reads the stored copy until the plan lands** (same rule, `playSeed`), so title, meta and the Folgen icon are
    // there from the first frame and nothing in the top band moves when the plan arrives.
    val head = plan ?: mediaWork.seed
    val hasEpisodes = head?.episode == true && head.seriesIdentifier != null
    // **The capsule's slots are final from frame 1**: a film's Kapitel slot (the same glyph) is held while the chapter answer is on its way,
    // since chapters are a property of the file and no page knows them; an episode has the Folgen slot anyway.
    val hasFolgenSlot = hasEpisodes || mediaWork.chapterCount > 0 || (head != null && !mediaWork.chaptersKnown)
    // "Übergeben an …": the TVs in reach, not in a group and not in the small window.
    val handOver = if (!mediaWork.inGroup && !smallWindow && (live == null || live.handoff !is de.paulherter.swiftly.rustcore.LiveHandoffPart.Unavailable)) {
        app.playTargets.value.ifEmpty { if (BuildConfig.DEBUG) DebugPlay.targets.map { PlayOutputChoice("debug-$it", it) } else emptyList() }
    } else emptyList()
    val title = if (liveRow != null) liveRow.now?.title ?: liveRow.channel.name else head?.headerLine?.takeIf { it.isNotEmpty() } ?: head?.title.orEmpty()
    // Which episode, without its name (iOS `metaText`).
    val episodeMark = head?.takeIf { it.episode }?.let {
        if (it.seasonNr != null && it.episodeNr != null) translated("S%lld · F%lld", it.seasonNr, it.episodeNr) else it.subtitle.takeIf { u -> u.isNotEmpty() }
    }
    // Live: the channel and the time left.
    val meta = if (liveRow != null) listOfNotNull(liveRow.channel.number + " " + liveRow.channel.name, liveRow.remainingText).joinToString(" · ")
    else head?.let {
        // An episode reads "S1 · F3 · Episode name" (iOS PlayerScreen.swift:1882 `pillText` = `metaText` + " · " + `item.name`).
        if (it.episode && it.seasonNr != null && it.episodeNr != null)
            listOfNotNull(episodeMark, it.title).filter { s -> s.isNotEmpty() }.joinToString(" · ")
        else if (it.episode) episodeMark
        // A film shows only its title (year, runtime and genre belong to the title page), like iOS `metaText`.
        else null
    }
    // iOS `unten = -10`: the bar's hit area reaches slightly into the safe area, so the visible bar
    // sits just above the gesture bar.
    val footBottom = (margin.bottom + PlayerMetric.bottom).coerceAtLeast(0.dp)
    // The pill row never stands nearer the bottom edge than the title to the top edge; the gesture bar's room counts (iOS `rowBottom`).
    val rowBottom = maxOf(SwiftlyPending.playerRowBottom.dp, headTop(margin) - margin.bottom)
    val rowBlock = PlayerMetric.rowTop + de.paulherter.swiftly.design.parts.SwiftlyPlayerPill.height().dp + rowBottom
    // A title with no line under it on a wide screen (a film outside a group) stands on the buttons' middle, one step larger.
    val soloTitleWide = de.paulherter.swiftly.design.parts.SwiftlyDevice.current != de.paulherter.swiftly.design.parts.SwiftlyDevice.Phone && !narrow && !hasEpisodes &&
        meta == null && !(mediaWork.inGroup && app.gemeinsam.value.group != null)

    var handOverAt by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    // The host of the small boxes (hand over) that hang from a button of the player.
    // The picture under the glass: taken when a menu opens, dropped once it has faded out.
    val glassPicture = remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    // The video's live copy for the small glass on it (buttons, pills, the hand-over box), which blurs it as the iPhone blurs the
    // live picture: taken while the controls or a menu show, about thirty times a second while it plays, four while it stands.
    val livePicture = remember { mutableStateOf<de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture?>(null) }
    // Behind the start's loader the film is already read for its subtitles: the buttons over the loader must not take on its colours.
    val behindLoader = !pictureUp && mediaWork.cardsSwitch == null
    val pictureWanted = (visible || menuSession.isOpen) && !behindLoader
    val veilTop = with(LocalDensity.current) { 200.dp.toPx() }
    val veilBottom = with(LocalDensity.current) { 260.dp.toPx() }
    LaunchedEffect(pictureWanted, behindLoader) {
        if (behindLoader) livePicture.value = null
        if (!pictureWanted) return@LaunchedEffect
        while (true) {
            val engine = live?.engine ?: mediaWork.player
            // The glass reads the picture with the veil on it, as the iPhone's blur reads what lies under the button.
            livePicture.value = engine.glassCopy()?.let { c ->
                de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture(c.image, c.area) { drawPlayerVeil(de.paulherter.swiftly.design.parts.SwiftlyVeilCurve.veil(maxOf(scrimCoverage, cardScrim)), veilTop, veilBottom) }
            }
            // Under a full-screen sheet nothing of this glass shows, and the sheet takes copies of its own.
            val covered = menuSession.isOpen && (menuSession.kind == MenuKind.Tracks || menuSession.kind == MenuKind.Settings)
            delay(if (engine.isPlaying && !covered) 33 else 250)
        }
    }
    androidx.compose.runtime.CompositionLocalProvider(
        de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerBackdrop provides glassPicture,
        de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerPicture provides livePicture,
    ) {
    de.paulherter.swiftly.design.parts.SwiftlyMenuHost(Modifier.fillMaxSize()) {
    // **A swipe across the picture seeks** (iOS `swipeSeekChanged`), shown through the time row's own preview; not in live, not while
    // anything covers the picture. A paused title may be swiped.
    val swipeTarget = remember { mutableStateOf<Double?>(null) }
    val swipeBlocked = isLive || layerOpen || menuSession.isOpen || screenLocked || smallWindow || sheetOpen || boxOpen || mediaWork.cardsSwitch != null
    Box(Modifier.fillMaxSize().background(Color.Black).playerRelativeSeek(swipeBlocked, mediaWork.duration,
        begin = {
            mediaWork.holdEnd()
            visible = true
            jerk(Jerk.Lightweight)
            mediaWork.atPush = true
            touched++
            mediaWork.position
        },
        move = { swipeTarget.value = it },
        end = { to ->
            mediaWork.atPush = false
            jerk(Jerk.Medium)
            mediaWork.vault(to)
            swipeTarget.value = null
            touched++
        },
        cancel = { swipeTarget.value = null; mediaWork.atPush = false; touched++ })) {
        AndroidView(factory = { ctx -> android.widget.FrameLayout(ctx).also {
                        area[0] = it
                        if (live != null) live.attach(it) else { mediaWork.videoArea = it; mediaWork.player.attach(it) }
                    } },
                    modifier = Modifier.fillMaxSize().graphicsLayer {
                        val s = 1f - (1f - SwiftlyPending.playerChangeScale) * pictureBack.value
                        scaleX = s; scaleY = s
                    })
        PlayerArrivalBlur(arrivals.intValue, pictureBack) { mediaWork.player.glassCopy() }
        // The video is a surface no layer effect reaches, so the dimming lies over it.
        Box(Modifier.fillMaxSize().drawBehind { if (pictureBack.value > 0f) drawRect(Color.Black, alpha = SwiftlyPending.playerChangeDim * pictureBack.value) })

        // **Hold on the picture** (iOS `holdFast`): about half a second without moving plays at 2x until the finger leaves;
        // the chosen speed is never touched (`PlayItem.holdStart`). Blocked while anything covers the picture.
        val holdWhy = if (layerOpen || menuSession.isOpen || screenLocked || smallWindow || sheetOpen || !running)
            "layer=$layerOpen menu=${menuSession.isOpen} lock=$screenLocked small=$smallWindow sheet=$sheetOpen running=${running}" else null
        val holdWhyNow by rememberUpdatedState(holdWhy)
        // The hold ends with whatever takes the picture away from the finger: a layer or menu, the lock, a pause, a small window, another title.
        LaunchedEffect(holdWhy) { if (holdWhy != null) mediaWork.holdEnd() }
        LaunchedEffect(mediaWork.plan?.itemId) { mediaWork.holdEnd() }
        DisposableEffect(lifeRun) {
            val leave = androidx.lifecycle.LifecycleEventObserver { _, event -> if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) mediaWork.holdEnd() }
            lifeRun.addObserver(leave)
            onDispose { lifeRun.removeObserver(leave); mediaWork.holdEnd() }
        }

        val windowFocused = androidx.compose.ui.platform.LocalWindowInfo.current.isWindowFocused
        // **Tap areas**, above the picture, below the controls. Mirrors `tapAreas` + `tippen(bearing:)`:
        // **the first tap toggles at once, nothing is reverted.** A second one on the same side within
        // 260 ms seeks and leaves the controls as the first one set them.
        // Live: a tap shows or hides the controls; swipe up = the next channel, down = the previous (the core zaps and debounces).
        if (live != null) {
            val zapBlocked by rememberUpdatedState(layerOpen || menuSession.isOpen || smallWindow)
            Box(Modifier.fillMaxSize()
                .pointerInput(Unit) { detectTapGestures { visible = !visible; touched++ } }
                .pointerInput(live) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            val way = change.position - down.position
                            if (!change.pressed) {
                                // A lift that arrives consumed is the system taking the touch away.
                                if (!change.isConsumed && !zapBlocked) zapSwipe(way.x / density, way.y / density)?.let { live.zap(it) }
                                break
                            }
                            // A moving finger is no tap any more.
                            if (way.getDistance() > viewConfiguration.touchSlop) change.consume()
                        }
                    }
                })
        }
        val edgeSwipe = remember { PlayerEdgeSwipeState() }
        if (!isLive) Box(Modifier.fillMaxSize()
            // Any touch: someone is there, the core's chain of automatic episodes starts again.
            .pointerInput(Unit) { awaitPointerEventScope { while (true) { awaitPointerEvent(PointerEventPass.Initial); mediaWork.present() } } }
            // Keyed on the window's focus: a system prompt over the player takes the finger's lift away from this window, and a hold
            // that waits for it would block every later tap. A focus change restarts the detector, which also ends a running hold.
            .pointerInput(windowFocused) {
                var lastOne = 0L
                var lastPage = 0
                // A running seek chain waits longer for the next tap (iOS `chainTap` 0.5 s, `doubleTap` 0.26 s).
                var inChain = false
                // A tap is over within a third of a second; if the finger moves more than 14 dp it is a swipe.
                val pressDuration = 300L
                val holdAfter = 450L
                val distanceLimit = 14f * density
                fun wasTapped(spot: Offset) {
                    // The release of a hold is not a tap (iOS `justHeld`).
                    if (mediaWork.justHeld()) return
                    val page = if (spot.x < size.width / 2) -1 else 1
                    val now = SystemClock.elapsedRealtime()
                    if (lastOne > 0L && now - lastOne < (if (inChain) 500 else 260) && page == lastPage) {
                        // A chain, not a pair: every further quick tap seeks again.
                        lastOne = now
                        inChain = true
                        if (visible) touched++
                        scrub(page)
                    } else {
                        lastOne = now
                        lastPage = page
                        inChain = false
                        visible = !visible
                        touched++
                    }
                }
                // **One tap or two.** If the finger keeps moving or a second one arrives, it is not a tap.
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    var output = ""
                    val early = withTimeoutOrNull(pressDuration) {
                        while (true) {
                            val e = awaitPointerEvent()
                            if (e.changes.size >= 2) return@withTimeoutOrNull "zwei"
                            val f = e.changes.firstOrNull { it.id == down.id } ?: return@withTimeoutOrNull "weg"
                            if (!f.pressed) return@withTimeoutOrNull if (f.isConsumed) "weg" else "hoch"
                            if ((f.position - down.position).getDistance() > distanceLimit) return@withTimeoutOrNull "weg"
                        }
                        @Suppress("UNREACHABLE_CODE") ""
                    }
                    output = early ?: "gehalten"
                    when (output) {
                        "hoch" -> wasTapped(down.position)
                        "gehalten" -> {
                            // **Hold**: still down and within 12 dp after 0.45 s (iOS `LongPressGesture(0.45, maximumDistance: 12)`).
                            val holdLimit = 12f * density
                            val rest = withTimeoutOrNull(holdAfter - pressDuration) {
                                while (true) {
                                    val e = awaitPointerEvent()
                                    if (e.changes.size >= 2) return@withTimeoutOrNull "zwei"
                                    val f = e.changes.firstOrNull { it.id == down.id } ?: return@withTimeoutOrNull "weg"
                                    if (!f.pressed) return@withTimeoutOrNull if (f.isConsumed) "weg" else "hoch"
                                    if ((f.position - down.position).getDistance() > holdLimit) return@withTimeoutOrNull "bewegt"
                                }
                                @Suppress("UNREACHABLE_CODE") ""
                            }
                            when (rest) {
                                null -> {
                                    val active = lifeRun.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)
                                    if (mediaWork.holdStart(holdWhyNow, active)) {
                                        // Held until the finger leaves; a second finger (pinch) or the system ends it too.
                                        try {
                                            while (true) {
                                                val e = awaitPointerEvent()
                                                if (e.changes.size >= 2) break
                                                val f = e.changes.firstOrNull { it.id == down.id } ?: break
                                                if (!f.pressed) break
                                            }
                                        } finally { mediaWork.holdEnd() }
                                    } else {
                                        // Refused: a long press stays a tap, as before.
                                        val up = waitForUpOrCancellation()
                                        if (up != null) wasTapped(down.position)
                                    }
                                }
                                "hoch", "bewegt" -> {
                                    // Lifted early, or the finger moved: a long press stays a tap.
                                    val up = if (rest == "hoch") down else waitForUpOrCancellation()
                                    if (up != null) wasTapped(down.position)
                                }
                            }
                        }
                    }
                }
            }
            // Pinch switches Original/Fill (iOS `MagnifyGesture`): two fingers only, latched once per gesture,
            // and not in the small window or while a layer is open.
            .pointerInput(layerOpen, smallWindow) {
                if (layerOpen || smallWindow) return@pointerInput
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    var mass = 1f
                    var toggled = false
                    do {
                        val event = awaitPointerEvent()
                        if (event.changes.size >= 2) {
                            mass *= event.calculateZoom()
                            if (!toggled && mass > 1.15f) { mediaWork.imageFillingSet(true); toggled = true }
                            if (!toggled && mass < 0.85f) { mediaWork.imageFillingSet(false); toggled = true }
                        }
                    } while (event.changes.any { it.pressed })
                }
            }
            // Up and down at the edges: brightness left, volume right. Not in live, where up and down change the channel.
            .playerEdgeSwipe(edgeSwipe, enabled = !layerOpen && !menuSession.isOpen && !smallWindow)) {
            PlayerEdgeLine(edgeSwipe)
            // Where the pause button sits, a tap pauses even when it is hidden. Lies under the controls: when
            // visible, the real button catches the tap.
            if (pictureUp && !smallWindow) Box(Modifier.align(Alignment.Center).size(108.dp, 132.dp).onTap {
                // Pausing or resuming from the hidden button also brings the controls back (iOS `togglePlaying`: `controlsVisible = true`, `hideMove()`).
                if (!mediaWork.justHeld()) { mediaWork.toggle(); visible = true; touched++ }
            })
        }

        // **The stream holds** (iOS `holdLayer`): the loader in place of play/pause, after eight seconds with the message.
        val waits = playerWaits(pictureUp, isLive, smallWindow, mediaWork.cardsSwitch != null, mediaWork.restoring, mediaWork.switches,
            mediaWork.running, mediaWork.buffers || mediaWork.pictureMissing) && !mediaWork.midFailed
        val hold = rememberPlayerHold(waits, mayHint = !mediaWork.switches)
        PlayerHoldLayer(hold, below = footBottom + rowBlock + PlayerMetric.bar)

        // `Playerschleier`: flat, pure black at 42 % (`Theme.reason` lifted HDR video on iOS). **While the next
        // episode's card is up it dims the picture** as with open controls, and the card lies in front.
        // The veil as iOS `PlayerScrim` draws it: the flat picture tone plus a band at the top (200) and one at the bottom (260).
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = de.paulherter.swiftly.design.parts.SwiftlyVeilCurve.veil(maxOf(scrimCoverage, cardScrim)) }
            .drawBehind { drawPlayerVeil(1f, 200.dp.toPx(), 260.dp.toPx()) })
        // **The captions above the veil, below the buttons** (r12-r8; `SubtitleOverlay` sits above `scrim` on Apple): inside the video frame they lay
        // under the 42 % veil and came out grey (brightest pixel 148 of 255).
        if (!isLive) CaptionHost(mediaWork.player, captionArea, shown = !behindLoader)

        // **Start veil**: black until VLC has the first frame. Closing works earlier through the real top bar, which is
        // up over this veil (`topBarPresent`); the veil carries no buttons of its own (mirrors `startScrim`). Fades on the landing role, like `firstImagePresent` on iOS.
        // If the card zooms into the picture it covers the change, so no loading screen on top. Above the captions: they come out from under
        // it with the picture, never over a loader still standing.
        PlayerFade(behindLoader, SwiftlyMotion.Role.EmphasizedLand, instantIn = true) {
            Box(Modifier.fillMaxSize().background(Color.Black)) {
                val h = mediaWork.hint
                // The title's picture under the loader (iOS `startScrim`), so a long start is not a black wall. Not for live, not on a failure.
                if (live == null && wish != null && mediaWork.startVeil != PlayerStartVeil.FAILED) PlayerBackdrop(wish.id)
                // **The start failed**: "Das startet nicht" with a way out (`startScrim` on iOS); the top bar's X stays up too.
                val liveFailure = (live?.phase as? de.paulherter.swiftly.rustcore.LivePhase.Failed)?.failure
                if (live != null && liveFailure != null) {
                    // The tune failed: the core's words and a retry (iOS `liveFailure`); a busy tuner offers to end the other stream.
                    val text = live.failureText(liveFailure)
                    val other = live.busy?.candidates?.firstOrNull()
                    PlayerErrorPage(text.text, text.detail.orEmpty(),
                        primaryButton = translated("Erneut versuchen") to { live.retry() },
                        quietButton = translated("Schließen") to leave,
                        secondQuietButton = if (liveFailure is de.paulherter.swiftly.rustcore.LiveTuneFailure.TunerBusy && liveFailure.canEnd && other != null)
                            translated("Anderen Stream beenden") to { live.endOtherSession(other.sessionId) } else null)
                } else if (mediaWork.startVeil == PlayerStartVeil.FAILED) {
                    val failure = remember { playerFailureWords(playerStartFailure(), mediaWork.formatRefused) }
                    PlayerErrorPage(translated(failure.header), translated(failure.text),
                        primaryButton = translated(failure.primary) to { mediaWork.startAgain() },
                        quietButton = translated(failure.quiet) to { mediaWork.finish(close) })
                } else if (h == null) Loader(Modifier.align(Alignment.Center))
                else Text(h, style = Theme.body.copy(textAlign = TextAlign.Center), color = Theme.fontQuiet,
                          modifier = Modifier.align(Alignment.Center).padding(horizontal = 48.dp))
            }
        }

        // **The stream broke off** (iOS `midFailure`): the start's error page with the core's words for it, over the dimmed last picture.
        PlayerFade(!isLive && mediaWork.midFailed && !smallWindow, SwiftlyMotion.Role.Select) {
            val failure = remember { playerFailureWords(playerMidFailure(), mediaWork.formatRefused) }
            Box(Modifier.fillMaxSize().drawBehind { drawPlayerVeil(1f, 200.dp.toPx(), 260.dp.toPx()) }) {
                PlayerErrorPage(translated(failure.header), translated(failure.text),
                    primaryButton = translated(failure.primary) to { mediaWork.midAgain() },
                    quietButton = translated(failure.quiet) to { mediaWork.finish(close) })
            }
        }

        // **The next episode's card** (variant C): in the tree as long as a next episode exists, so entering
        // and leaving springs start from the current state. Fully inside the safe area, narrower on narrow
        // devices (`EpisodeCard.width`); tap starts, the X or a swipe cancels.
        if (!mediaWork.inGroup && !smallWindow && (mediaWork.plan?.nextEpisode != null || mediaWork.cardsSwitch != null)) {
            val edgePage = margin.page
            val edgeBottom = margin.bottom
            // iOS `EpisodeCardView.card`: the glass card (the part's own size) on the right margin of the controls, `playerBottom` above the bottom.
            EpisodeCard(mediaWork, cardPresent, parts = true, card = { w, h, d ->
                val safeWidth = w / d - edgePage.value * 2
                val width = SwiftlyPlayerNextCard.width(safeWidth, PlayerMetric.page.value)
                val height = SwiftlyPlayerNextCard.height
                val x = w / d - edgePage.value - PlayerMetric.page.value - width
                val y = h / d - edgeBottom.value - SwiftlyPending.playerBottom - height
                androidx.compose.ui.geometry.Rect(x * d, y * d, (x + width) * d, (y + height) * d)
            }) { jerk(Jerk.Lightweight); mediaWork.offeringClose() }
        }

        // **The tech overlay.** Information, not a control. **Directly on the movie**: above the veil so it
        // stays readable, but below title, buttons and bar, and so also below the layers. **It slides with the
        // controls**: open, it sits under the title row; closed, it moves to the top edge where that row was.
        // Motion instead of fade, same curve as the controls; with reduced motion it jumps.
        PlayerFade(app.settings.techBadge && !smallWindow && mediaWork.techFixed.isNotEmpty(), SwiftlyMotion.Role.Standard) {
            val reduced = motionReduced()
            val up by animateFloatAsState(if (controlsPresent) 0f else 1f,
                if (reduced) snap() else fadeCurve(controlsPresent, layerOpen), label = "technikschild")
            val distance = with(LocalDensity.current) { (PlayerMetric.button + Theme.tileSpacing).toPx() }
            Box(Modifier.fillMaxSize()
                    .padding(start = margin.page + PlayerMetric.page, top = margin.top + PlayerMetric.top + PlayerMetric.button + Theme.tileSpacing)
                    .offset { IntOffset(0, -(up * distance).roundToInt()) }) {
                TechBadge(mediaWork.techFixed, mediaWork.techLive, { mediaWork.position }, mediaWork.duration,
                              app.settings.techBadgeMeasure, far = false, hint = mediaWork.firstFrameHint)
            }
        }

        // **The controls stay and only fade their opacity** (mirrors `.opacity(controlsPresent ? 1 : 0)` instead
        // of `if`). Before, they were inserted and removed on every tap, and the title above jumped while the
        // rest was still fading. Hidden, they accept no tap.
        val active = controlsPresent
        val iconsPresent = active && !mediaWork.atPush
        val topIcons = topBarPresent && !mediaWork.atPush
        // **Hidden, the bar does not follow the time.** The tick moves `position` every 250 ms; the bar read
        // it even at opacity 0 and the window drew four frames a second over the film. On phones that is
        // what kept the display at its top rate. It reads again as soon as the controls start to appear.
        val barAwake by remember { derivedStateOf { controlsCoverage > 0f || mediaWork.atPush } }
        val barTime = remember { DoubleArray(1) }
        val barPosition: () -> Double = if (barAwake) ({ mediaWork.position.also { barTime[0] = it } }) else ({ barTime[0] })
        // Opacity sits on the single parts: header on `topBarCoverage`, centre, hint and footer on `controlsCoverage`.
        Box(Modifier.fillMaxSize()) {
            // **Center of the screen, not of the safe area**: in landscape there is more room below than above.
            // While seeking the center gives way (the title and the pills under the bar stay).
            // The part has no "enabled": hidden, it is not composed, so it takes no tap (iOS: hittable as long as visible).
            val centerShown by remember { derivedStateOf { controlsCoverage > 0.002f && !mediaWork.atPush } }
            if (centerShown && !isLive) PlayerTransport(mediaWork, narrow, tickBack, tickPre, waiting = hold != PlayerHold.NOTHING,
                modifier = Modifier.align(Alignment.Center).graphicsLayer { alpha = controlsCoverage.coerceIn(0f, 1f) },
                back = { scrub(-1) }, toggle = { mediaWork.toggle() }, forward = { scrub(1) })

            Column(Modifier.fillMaxSize().padding(start = margin.page, end = margin.page, top = margin.top, bottom = footBottom)) {
                // **Header:** title placeholder (`stateTitle` is shown above it), quietly the meta line below;
                // only icons on the right, which give way while seeking. The title stays.
                // The header stands on the menus' grid (iOS `PlayerMetric.headTop`/`headLeading`), so a menu's X lies on this X.
                Box(Modifier.fillMaxWidth().padding(horizontal = headSide(margin)).padding(top = headTop(margin))) {
                Row(Modifier.fillMaxWidth().graphicsLayer { alpha = topBarCoverage.coerceIn(0f, 1f) }, verticalAlignment = Alignment.Top) {
                    PlayerHeadType { Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyPending.playerTitleGap.dp)) {
                        Text(title, style = titleStyle, maxLines = 1, modifier = Modifier.alpha(0f).clearAndSetSemantics {})
                        Box(Modifier.heightIn(min = SwiftlyPending.playerMetaRowHeight.dp)) {
                            // **In a group the group shows here**, where otherwise season and episode or year and runtime
                            // stand. That is state, so accent color.
                            val group = if (mediaWork.inGroup) app.gemeinsam.value.group else null
                            if (group != null) GroupsRow(group.name, app.gemeinsam.value.withWhom, PlayerMetric.meta, Theme.font, SwiftlyTokens.Spacing.xs.dp)
                            else meta?.let { Text(it, style = metaStyle, color = de.paulherter.swiftly.design.SwiftlyPending.playerTitleSub.color.copy(alpha = de.paulherter.swiftly.design.SwiftlyPending.playerTitleSub.alpha), maxLines = 1, overflow = TextOverflow.Ellipsis) }
                        }
                    } }
                    Spacer(Modifier.width(SwiftlyTokens.Spacing.lg.dp))
                    val topShown by remember { derivedStateOf { topBarCoverage > 0.002f && !mediaWork.atPush } }
                    if (topShown) PlayerBarTop(handOver = { handOverAt = it }, close = leave)
                    else Spacer(Modifier.width(playerBarTopWidth()))
                }
                // Under the header, in the middle, outside the layout (iOS: an overlay moved down by 22).
                PlayerHintLine(mediaWork.hint, Modifier.align(Alignment.BottomCenter).offset(y = 22.dp)) { controlsCoverage.coerceIn(0f, 1f) }
                }
                Spacer(Modifier.weight(1f))
                // **The bar across the full width**, time on the left, remaining time on the right (mirrors `footer`).
                val footShown by remember { derivedStateOf { controlsCoverage > 0.002f } }
                Column(Modifier.fillMaxWidth().graphicsLayer { alpha = controlsCoverage.coerceIn(0f, 1f) }) {
                    // The timeline first, the pills under it (iOS `footer`: `titleFooter`, then `buttonRow`).
                    // The live row is as tall as its two lines: held at the bar's height, the line about what comes next squeezed the times down
                    // onto the pills (iOS `liveFooter` has no height of its own either).
                    if (isLive) Box(Modifier.fillMaxWidth().heightIn(min = PlayerMetric.bar).measureControlsTop(barTop)) {
                        // Live: no timeline to grab; the programme's range, how far it is and the time left (the core's channel row).
                        if (footShown) LiveTimeRow(liveRow)
                    } else Box(Modifier.fillMaxWidth().height(PlayerMetric.bar).measureControlsTop(barTop).padding(horizontal = PlayerMetric.page)) {
                        if (footShown) PlayerTimeStrip(app, barPosition, mediaWork.duration, mediaWork.plan?.marks.orEmpty(), mediaWork.chapterCount,
                            preview = { mediaWork.trickplayImage(it) }, shove = { mediaWork.atPush = it; touched++ }, jump = { mediaWork.vault(it) }, swiped = { swipeTarget.value })
                    }
                    // `rowTop`, the pill row, `rowBottom` (iOS `PlayerMetric.rowBlock`).
                    Box(Modifier.fillMaxWidth().height(rowBlock).padding(horizontal = PlayerMetric.page)
                            .padding(top = PlayerMetric.rowTop, bottom = rowBottom)) {
                        // The pill's word is the core's (`playerListLabel`): "Kapitel" for a film, "Folgen" for an episode (iOS PlayerScreen.swift:1734).
                        if (footShown) PlayerBarRow(isLive || hasFolgenSlot,
                            listSymbol = if (isLive) "list.bullet" else "rectangle.stack.fill",
                            listLabel = de.paulherter.swiftly.rustcore.playerListLabel(isLive, hasEpisodes),
                            folgen = { menuSession.close(); unfoldLayer("folgen") },
                            tracks = { menuSession.open(MenuKind.Tracks) }, settings = { menuSession.open(MenuKind.Settings) })
                    }
                }
            }
        }

        // **The offer button**: "Skip intro" / "Next episode" (mirrors `offeringPresent` in
        // `Sources/iOS/PlayerScreen.swift`). **In one place, whether the controls are open or not**: at the
        // right just above the bar, with the same dimensions as the footer. Gone while seeking or with a
        // layer open. Cancel with Back (iOS: two-finger swipe); no X of its own, as on iOS.
        // Back cancels the overlay: the card or the skip button without controls.
        BackHandler(enabled = mediaWork.overlay != CoreWords.Einblendung.NOTHING && offeringPresent && !controlsPresent && mediaWork.cardsSwitch == null) { mediaWork.offeringClose() }
        // The fixed slot at the right end of the pill row; on a narrow window the row has no room beside its three pills, so the
        // pill sits above the timeline there (iOS: `mass.rowBlock + mass.bar + mass.overBar` or `mass.rowBottom`).
        Box(Modifier.fillMaxSize().padding(start = margin.page, end = margin.page,
                bottom = footBottom + (if (narrow) rowBlock + PlayerMetric.bar + PlayerMetric.overBar else rowBottom))
                .padding(horizontal = PlayerMetric.page),
            contentAlignment = Alignment.BottomEnd) {
            // The button, but not while the card is there. It rises 8 dp into its slot and sinks out of it; with a menu open it steps back.
            val slot by animateAlphaAsState(if (buttonPresent) 1f else 0f, if (reducedMotion) SwiftlyMotion.reducedFade()
                else playerEaseOut(if (buttonPresent) SwiftlyPending.playerSlotIn else SwiftlyPending.playerSlotOut), reducedMotion, "slot")
            val stepBack by animateAlphaAsState(if (menuSession.isOpen) 0f else 1f, SwiftlyMotion.spec(SwiftlyMotion.Role.Menu, reduceMotion = reducedMotion), reducedMotion, "slotMenu")
            val slotSeen by remember { derivedStateOf { slot > 0f } }
            // The label stays the last one shown while the button leaves.
            val slotLabel = remember { arrayOf("") }
            if (buttonPresent) slotLabel[0] = mediaWork.offerText
            if (buttonPresent || slotSeen) Box(Modifier.graphicsLayer {
                alpha = (slot * stepBack).coerceIn(0f, 1f)
                translationY = if (reducedMotion) 0f else (1f - slot) * SwiftlyPending.playerSlotRise.dp.toPx()
            }) {
                val skipShare = mediaWork.buttonCountdown
                val seconds = skipShare?.let { kotlin.math.ceil((1 - it) * SKIP_BUTTON_SECONDS).toInt() }
                // The fill runs only with automatic skipping (the core's `knopfCountdown`); without it the button stands full from
                // the start, and the core hides it after its display time and shows it again while the controls are open.
                SwiftlyPlayerSkipPill(slotLabel[0], AppIcons, onClick = { if (buttonPresent) mediaWork.offeringRun() },
                    fill = rememberFillClock(skipShare, running, SKIP_BUTTON_SECONDS),
                    startsIn = seconds?.let { translated("Startet in %lld Sekunden", it) })
            }
        }

        // Feedback while seeking: the same rotation as on the buttons (mirrors `jumpBackMessage`).
        val rememberedJump = remember { arrayOfNulls<Jump>(1) }
        leap?.let { rememberedJump[0] = it }
        PlayerFade(leap != null, SwiftlyMotion.Role.Toggle) {
            rememberedJump[0]?.let { s ->
                Box(Modifier.fillMaxSize().padding(horizontal = margin.page).padding(horizontal = (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg + SwiftlyTokens.Spacing.sm).dp),
                    contentAlignment = if (s.bearing < 0) Alignment.CenterStart else Alignment.CenterEnd) {
                    key(s.bearing, s.tick) { JumpMark(s.bearing, s.seconds) }
                }
            }
        }

        // **What happens in the group, briefly at the top**, so nobody wonders why the movie stands still.
        // Below the X row, above everything except the layers; accepts no tap.
        val event = if (mediaWork.inGroup && !smallWindow) app.gemeinsam.value.event else null
        val rememberedEvent = remember { arrayOfNulls<SharedEvent>(1) }
        event?.let { rememberedEvent[0] = it }
        PlayerFade(event != null, SwiftlyMotion.Role.Standard, Modifier.align(Alignment.TopCenter).zIndex(4f)
                .padding(top = margin.top + PlayerMetric.top + PlayerMetric.button + SwiftlyTokens.Spacing.sm.dp)) {
            rememberedEvent[0]?.let { e -> key(e.id) { GroupsEvent(e) } }
        }
        // A group message (`SyncPlayError`) in the player, where its own messages show.
        val sharedError = app.sharedError.value
        LaunchedEffect(sharedError) { sharedError?.let { mediaWork.hint = it; app.sharedError.value = null } }

        // **The three layers**: full screen above the video, fade on the select role; the controls below give way
        // in the same beat (`fadeCurve`).
        // Reduce Motion: one crossfade layer instead (the transition would take the system's zero scale and cut); the search arrives
        // from the Untertitel & Ton sheet, which fades out on top of it, so it is there at once.
        if (reducedMotion) SwiftlyFadeLayer(!smallWindow && openLayer == "suche", Modifier.fillMaxSize().zIndex(5f), Motion.fadeReduced(), instantIn = true) {
            SubtitleSearchLayer(mediaWork, margin, layerClose)
        } else AnimatedContent(targetState = if (smallWindow) null else openLayer, modifier = Modifier.fillMaxSize().zIndex(5f),
            transitionSpec = { fadeIn(layersCurve) togetherWith fadeOut(layersCurve) }, label = "ebene") { layer ->
            when (layer) {
                "suche" -> SubtitleSearchLayer(mediaWork, margin, layerClose)
                else -> Box(Modifier.fillMaxSize())
            }
        }

        // **Folgen as the full-screen glass** (iOS: the same sheet as the menus, no title of its own, the content draws its head).
        // Mounted while open and while the glass fades out.
        var folgenMounted by remember { mutableStateOf(false) }
        LaunchedEffect(openLayer) { if (openLayer == "folgen") folgenMounted = true else if (folgenMounted) { delay(450); folgenMounted = false } }
        if (folgenMounted && !smallWindow) {
            val folgenNavigator = remember { SwiftlyMenuNavigator() }
            CompositionLocalProvider(LocalSwiftlyMenuLook provides rememberPlayerMenuLook()) {
                Box(Modifier.fillMaxSize().zIndex(5f)) {
                    SwiftlyPlayerFullMenu(isOpen = openLayer == "folgen", navigator = folgenNavigator, close = layerClose, title = if (isLive) translated("Sender") else null,
                        closeLabel = translated("Schließen"), root = {
                    if (live != null) LiveChannelLevel(live) { layerClose() } else {
                    val p = mediaWork.plan
                    val chapterList = remember(mediaWork.chapterCount) { chapterListRead(app.rk.chapterList(mediaWork.position)) }
                    if (p != null && (hasEpisodes || chapterList.rows.isNotEmpty())) EpisodesLayer(app, p.seriesIdentifier.takeIf { hasEpisodes }, p.itemId, p.seasonIdentifier, title, margin,
                        close = layerClose, session = menuSession, chosen = seasonChosen,
                        onSeasons = { list, shown -> seasonList = list; seasonShown = shown },
                        start = { id -> layerClose(); if (id != p.itemId) run.launch { mediaWork.episodeSelect(id) } },
                        chapters = chapterList, preview = { mediaWork.trickplayImage(it) }, jump = { at -> layerClose(); mediaWork.vault(at) },
                        // The season name in the device language comes from the core (the server names its seasons in its own language).
                        seasonLabel = { playerMenus(app, mediaWork, menuSession, handOver, seasonList, seasonShown).episodes.seasonButton?.value?.text() },
                        position = { mediaWork.position }, duration = { mediaWork.duration })
                    }
                    }, pushed = {})
                }
            }
        }

        // "Problem melden" only where Seerr offers it (the core's title menu rule: a connection and the right to report).
        val reportOffered by produceState(false, app.seerrAccess()) { value = !isLive && seerrReportEntry(app) != null }
        // **The menus**: the core builds every level; the box hangs from the button that opened it.
        val menusNow = { if (live != null) liveMenus(app, live, handOver) else playerMenus(app, mediaWork, menuSession, handOver, seasonList, seasonShown) }
        val menuPress: (de.paulherter.swiftly.rustcore.PlayerMenuAction) -> Unit = { a -> if (live != null) livePress(app, live, handOver, a) else playerMenuPress(app, mediaWork, menuSession, run, close, handOver, { seasonChosen = it }, { unfoldLayer("suche") },
            { visible = false; screenLocked = true }, a,
            together = { mediaWork.plan?.let { p -> sharedCreateOpen(app, p.itemId, p.headerLine.takeIf { it.isNotEmpty() } ?: p.title) } },
            report = { mediaWork.plan?.itemId?.let { id -> run.launch { reportIssueOpen(app, id, mediaWork.position) } } }) }
        // **"Übergeben an …" is a small glass box under its button** (iOS: the system menu of the button), over the picture's blurred copy.
        val handOverHost = de.paulherter.swiftly.design.parts.LocalSwiftlyMenuHost.current
        val hostOpen = handOverHost?.isOpen == true
        LaunchedEffect(hostOpen) { boxOpen = hostOpen; if (hostOpen) visible = true }
        val handOverLook = rememberPlayerMenuLook()
        val handOverSheetLook = de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook.current
        LaunchedEffect(handOverAt) {
            val at = handOverAt ?: return@LaunchedEffect
            handOverAt = null
            val built = PlayerMenuSpecs(menusNow(), menuSession.tab, menuSession.handoffBusy, reportOffered, !isLive, mediaWork.sleepDeadlineMs)
                .build(de.paulherter.swiftly.rustcore.PlayerMenuLevel.Handoff, true)
            // The rows of iOS `PlayerRouteRows.items()`: the heading, the small window first (a film, where the device has one), then the
            // devices; the loading and empty words and the note stay in the full menu.
            val smallWindowOffered = !isLive && imageImageAllowed(app.isTv, context.packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_PICTURE_IN_PICTURE))
            val items = buildList<de.paulherter.swiftly.design.parts.SwiftlyMenuItem> {
                for (row in built.spec.rows) when (row) {
                    is RowSpec.Section -> {
                        add(de.paulherter.swiftly.design.parts.SwiftlyMenuHeader(row.text))
                        if (smallWindowOffered) add(de.paulherter.swiftly.design.parts.SwiftlyMenuEntry(translated("Bild im Bild"), "pip.fill") { imageImage() })
                    }
                    is RowSpec.Device -> add(de.paulherter.swiftly.design.parts.SwiftlyMenuEntry(row.name, "tv", enabled = row.enabled) {
                        built.actions[row.id]?.let { menuPress(it) }
                    })
                    else -> {}
                }
            }
            // The box hangs over the picture's blurred copy: taken first, then the box opens (so it never shows without).
            (live?.engine ?: mediaWork.player).snapshot {
                glassPicture.value = it?.asImageBitmap()
                handOverHost?.showPopup(androidx.compose.ui.geometry.Rect(at.left, at.top, at.right, at.bottom), items, null, handOverLook, handOverSheetLook, covers = true)
            }
        }
        // Tracks, settings and hand over: the full-screen glass of the design parts; the season list stays the anchored box.
        // The subtitle search stands on the same copy: it opens from the menu, so the copy stays while it is up.
        val searchUp = openLayer == "suche"
        de.paulherter.swiftly.design.parts.RunPlayerBackdrop(menuSession.isOpen || searchUp, glassPicture,
            playing = { (live?.engine ?: mediaWork.player).isPlaying }) { first -> (live?.engine ?: mediaWork.player).sheetPicture(first) }
        androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerBackdrop provides glassPicture) {
        if (!smallWindow) PlayerSheetMenus(menuSession, menusNow, canReport = reportOffered, canLock = !isLive, press = menuPress,
            sleepDeadlineMs = { mediaWork.sleepDeadlineMs }, subtitleLook = { app.settings.subtitleLook })
        }
        if (!smallWindow) PlayerSeasonMenu(menuSession, menusNow, press = menuPress)
        // **The "2×" pill while the hold runs** (iOS `holdPill`): the same capsule as the time over the scrubber preview, at the
        // top centre. Only a label: nothing to hit, the finger is still on the picture.
        HoldPill(mediaWork.holdBoost, Modifier.align(Alignment.TopCenter).zIndex(4f).padding(top = margin.top + SwiftlyTokens.Spacing.sm.dp))
        // **Screen lock** (iOS `screenLocked`): above everything, fades in on the select role; unlocking takes it away at once.
        if (screenLocked) PlayerAppear(SwiftlyMotion.Role.Select, Modifier.zIndex(30f)) {
            PlayerLockOverlay(unlock = { screenLocked = false })
        }
        LaunchedEffect(menuSession.isOpen, menuSession.kind) {
            menuSession.tracksArrived = { mediaWork.player.tracksArrived }
            menuSession.pictureShown = { mediaWork.player.picturesShown }
            if (menuSession.isOpen && menuSession.kind != null) {
                if (live != null) liveTrackMarks(live, menuSession)
                else { menuSession.audioSelected = mediaWork.audioSelectedId(); menuSession.subtitleSelected = mediaWork.player.spuTrack }
            }
        }

        // **The standing title** (mirrors `stateTitle`). With the episode layer it lies above and stays,
        // also during its fade-out (`lastOpened`). With the other layers it lies below and disappears
        // with the meta line. One line, truncated with "…".
        Row(Modifier.fillMaxWidth().zIndex(3f)
                .padding(start = margin.page, end = margin.page, top = margin.top)
                .padding(horizontal = headSide(margin)).padding(top = headTop(margin))
                .graphicsLayer { alpha = (if (smallWindow) titleCoverage else maxOf(titleCoverage, headFlash.value)).coerceIn(0f, 1f) }) {
            PlayerHeadType { Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyPending.playerTitleGap.dp)) {
                if (soloTitleWide) Box(Modifier.height(SwiftlyTokens.Size.playerGlass.dp), contentAlignment = Alignment.CenterStart) {
                    Text(title, style = titleStyle.copy(fontSize = (titleStyle.fontSize.value + PlayerMetric.soloTitleStep).sp), color = Theme.font,
                         maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else Text(title, style = titleStyle, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                // The episode that just started, while the real meta line is not up.
                val flashes by remember(headFlash) { derivedStateOf { headFlash.value > 0f } }
                if (flashes) episodeMark?.let {
                    Text(it, style = metaStyle, color = SwiftlyPending.playerTitleSub.color.copy(alpha = SwiftlyPending.playerTitleSub.alpha), maxLines = 1,
                         overflow = TextOverflow.Ellipsis, modifier = Modifier.graphicsLayer { alpha = (1f - topBarCoverage).coerceIn(0f, 1f) })
                }
            } }
            // Room for the icon row so the title gets the same width as in the header.
            Spacer(Modifier.width(SwiftlyTokens.Spacing.lg.dp + playerBarTopWidth()))
        }
    }
    }
    }
}

// MARK: Dimensions and curves: mirrors `Playermass` in `Sources/iOS/PlayerLayers.swift` (iPhone values).

/** All player dimensions in one place, shared with the layers so their X sits exactly on the player's X. */
private object PlayerMetric {
    /** Left and right margin, inside the safe area: the phone's on the tablet too (iOS `PlayerMetric.page`, `pad` is never set). */
    val page = Theme.edgeNarrow
    val top = SwiftlyPending.playerTop.dp
    /** Above the bottom safe area (iOS `Playermass.bottom`, 0 on the phone). */
    val bottom = 0.dp
    /** Hit area of the icon buttons. */
    val button = 44.dp
    /** Distance of the skip pill above the bar. */
    val overBar = 20.dp
    /** Height of the time row, i.e. the slider's hit area. */
    val bar = 44.dp
    /** The gap over the pill row under the timeline (`playerTimelineLift` - `playerBottom` - `playerGlass`). */
    val rowTop = (SwiftlyPending.playerTimelineLift - SwiftlyPending.playerBottom - SwiftlyTokens.Size.playerGlass).dp
    /** Indent of the rows on a layer. */
    val inset = 10.dp
    /** The line of a group under the title. */
    val meta = 12.sp
    /** By this much a title without a line under it grows on a wide screen (iOS `soloTitleWide`). */
    const val soloTitleStep = 4
}

/**
 * **The player uses the same type scale as the rest.** It had a second one (19 bold / 14 / 13), which
 * was removed on Apple and not yet here. Title 20, detail 12, time 13. **Bold only on the page
 * title**; the player title is a bar row, not a page title.
 */
private val titleStyle = Theme.rail
/** The head's title and line keep their size under the system's text size (iOS `.font(.app(size:))`, `bodyDefault` fixed): they stand on the icons' row. */
@Composable
private fun PlayerHeadType(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides androidx.compose.ui.unit.Density(density.density, 1f), content = content)
}
/** The line under the title is the body size on the iPhone (`barLine`: `bodyDefault`, fixed), not the small one. */
private val metaStyle = Theme.body

/**
 * **The player's safe area**: what remains after `.ignoresSafeArea(edges: mass.topSkip)` on iOS.
 * Horizontally the cutout, **equal on both sides** (in landscape the iPhone's safe area is symmetric;
 * indenting only one side left the header crooked). At the top only in portrait, at the bottom the
 * gesture bar.
 *
 * Always the values **without visibility**: the system bars are hidden in the player and come in
 * briefly on swipe. With the visible values, header and bar jumped each time.
 */
private data class Rand(val page: Dp, val top: Dp, val bottom: Dp)

/** The header's grid beyond the window margin: what is left of the menus' `side` and `top` (`rememberPlayerHeaderEdges`) after [margin]. */
@Composable
private fun headSide(margin: Rand): Dp = (de.paulherter.swiftly.design.parts.rememberPlayerHeaderEdges().side - margin.page.value).coerceAtLeast(0f).dp

@Composable
private fun headTop(margin: Rand): Dp = (de.paulherter.swiftly.design.parts.rememberPlayerHeaderEdges().top - margin.top.value).coerceAtLeast(0f).dp

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun playerEdge(portrait: Boolean): Rand {
    val density = LocalDensity.current
    val bearing = LocalLayoutDirection.current
    val cutout = WindowInsets.displayCutout
    val page = maxOf(cutout.getLeft(density, bearing), cutout.getRight(density, bearing))
    val top = if (portrait) maxOf(cutout.getTop(density), WindowInsets.statusBarsIgnoringVisibility.getTop(density)) else 0
    val bottom = WindowInsets.navigationBarsIgnoringVisibility.getBottom(density)
    return with(density) { Rand(page.toDp(), top.toDp(), bottom.toDp()) }
}

/** Fading in: the select role (iOS `Motion.select`), a spring, so a second tap need not wait. */
private val fadeUp: FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Select, visibilityThreshold = 0.001f)
/** Fading out: the emphasized role (iOS `Motion.sheet`), unhurried, no overshoot. */
private val fadeTo: FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Emphasized, visibilityThreshold = 0.001f)
/** `PlayerScreen.layersCurve`, the select role: the layers and, while one opens, the controls. */
private val layersCurve: FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Select, visibilityThreshold = 0.001f)

/** `PlayerScreen.kurve(present:layer:)`: fast in, unhurried out; if a layer takes the place, in the layer's beat. */
private fun fadeCurve(present: Boolean, layer: Boolean) = if (present) fadeUp else if (layer) layersCurve else fadeTo

/** A seek to display: direction, seconds and a counter so two seeks in a row animate again. */
private data class Jump(val bearing: Int, val seconds: Int, val tick: Int)

// MARK: Building blocks

/** A start that failed: the status page on the red top glow, which spans the whole width behind it (iOS `PlayerErrorGround`). */
@Composable
private fun PlayerErrorPage(title: String, text: String, primaryButton: Pair<String, () -> Unit>, quietButton: Pair<String, () -> Unit>,
                            secondQuietButton: Pair<String, () -> Unit>? = null) {
    Box(Modifier.fillMaxSize()) {
        SwiftlyPageBackdrop(SwiftlyBackdropMode.Error)
        CompositionLocalProvider(LocalSwiftlyPageOwnsErrorGlow provides true) {
            // Three buttons on a phone held sideways are nearly as tall as the screen: the page then keeps to the room below the
            // top bar (iOS `PlayerErrorPlace`); a shorter one stands in the middle of the screen.
            val sideways = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE && LocalConfiguration.current.screenHeightDp < 480
            val head = if (sideways && secondQuietButton != null) headTop(playerEdge(false)) + PlayerMetric.button + SwiftlyTokens.Spacing.xs.dp else 0.dp
            Box(Modifier.padding(horizontal = SwiftlyTokens.Spacing.xl.dp).padding(top = head)) {
                EmptyState(Glyph.Warning, title, text, primaryButton = primaryButton, quietButton = quietButton, secondQuietButton = secondQuietButton,
                    mode = SwiftlyStatusMode.Error)
            }
        }
    }
}

/** Feedback while seeking (mirrors `Sprungmarke`): 108 round, black 45 %, icon 32, "10 s" below. */
@Composable
private fun JumpMark(bearing: Int, seconds: Int) {
    var rotated by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { rotated = 1 }
    val bounce = de.paulherter.swiftly.design.parts.rememberPlayerBounce(rotated)
    Column(Modifier.size(SwiftlyPending.playerSeekDisc.dp).clip(CircleShape).background(SwiftlyPending.scrimPicture.color),
        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Symbol(if (bearing > 0) Glyph.FastForward else Glyph.Rewind, 32.dp, Modifier.graphicsLayer { scaleX = bounce(); scaleY = bounce() },
               color = Color.White, strength = Strength.Medium)
        // With sign because it counts up: +10 s, +20 s, +30 s.
        Text((if (bearing < 0) "−" else "+") + translated("%lld s", seconds), style = Theme.tile.copy(fontFeatureSettings = "tnum"), color = Color.White)
    }
}

/**
 * Mirrors `Sources/Shared/Loader.swift`: an arc in the accent over its quiet full ring, one turn per `motion.spin`, linear; it stands
 * still with Reduce Motion. [size] is the ring's middle line, as a stroke on a SwiftUI `Circle` lies.
 */
@Composable
internal fun Loader(modifier: Modifier = Modifier, size: Dp = 34.dp, strength: Dp = 3.dp) {
    val turn: State<Float> = if (motionReduced()) remember { mutableFloatStateOf(0f) } else rememberInfiniteTransition(label = "loader")
        .animateFloat(0f, 360f, infiniteRepeatable(tween((SwiftlyTokens.Motion.spin.response * 1000).roundToInt(), easing = LinearEasing)), label = "turn")
    Canvas(modifier.size(size).graphicsLayer { rotationZ = turn.value }) {
        val s = strength.toPx()
        drawCircle(Theme.accent.copy(alpha = LOADER_TRACK), style = Stroke(s))
        drawArc(Theme.accent, 0f, 0.22f * 360f, useCenter = false, style = Stroke(s, cap = StrokeCap.Round))
    }
}

private const val LOADER_TRACK = 0.18f // Loader.swift, the ring behind the arc

/** Dimensions of the chapter bar (iOS `Zeitregler`): gap as wide as a notch; no piece gets narrower. */
internal object ChapterMass { const val gap = 2.0; const val minWidth = 8.0 }

/** One piece of the bar: share from/to and its frame in dp, computed in the core (`ChapterBar`). */
internal class ChapterPiece(val from: Double, val until: Double, val x: Float, val width: Float)

internal class ChapterBarsShape(val pieces: List<ChapterPiece>, val snap: List<Double>)

internal fun chapterBarRead(json: String): ChapterBarsShape = JSONObject(json).let { o ->
    val s = o.getJSONArray("stuecke"); val f = o.getJSONArray("fang")
    ChapterBarsShape(
        List(s.length()) { i -> s.getJSONArray(i).let { ChapterPiece(it.getDouble(0), it.getDouble(1), it.getDouble(2).toFloat(), it.getDouble(3).toFloat()) } },
        List(f.length()) { f.getDouble(it) })
}

// MARK: The three layers: mirrors `PlayerLayers.swift` on iOS.

/**
 * **Base of every layer:** the picture blurred under the glass of the menus (iOS: a blur and a black step), accepts every tap (does
 * nothing with it) so nothing below seeks. The video is a surface no blur can read: without the running copy of its picture it is only dark.
 */
@Composable
private fun LayersReason() {
    val taps = Modifier.pointerInput(Unit) { detectTapGestures { } }
    de.paulherter.swiftly.design.parts.SwiftlyPlayerGlassBackdrop(de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerBackdrop.current, taps)
}

/** Header row of a layer: the X, exactly on the player's X. */
@Composable
private fun LayersHeader(margin: Rand, close: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = headSide(margin)).padding(top = headTop(margin)), horizontalArrangement = Arrangement.End) {
        SwiftlyCloseButton(translated("Schließen"), AppIcons, close)
    }
}

/**
 * The series' episodes, the same rows as on the series page (`EpisodesRow`, `SeasonHeader`). The title
 * sits exactly where it sat in the player (`stateTitle`, does not fade); the season picker takes
 * the place of the meta line. List preloaded (`episodesPreload`): on open it is already there, with the
 * current episode in the middle; only a season change fades over.
 */
@Composable
private fun EpisodesLayer(app: SwiftlyApplication, seriesId: String?, runningId: String, seasonIdentifier: String?, title: String, margin: Rand,
                        close: () -> Unit, session: PlayerMenuSession, chosen: String?, onSeasons: (List<Season>, String?) -> Unit,
                        start: (String) -> Unit, chapters: ChapterList = ChapterList.none, preview: (Double) -> android.graphics.Bitmap? = { null },
                        jump: (Double) -> Unit = {}, seasonLabel: () -> String? = { null },
                        /** Where the running title is and how long it is: its tile's bar and "Noch … Min." follow the picture. */
                        position: () -> Double = { 0.0 }, duration: () -> Double = { 0.0 }) {
    // Series: Folgen (+ Kapitel when the file has chapters); film: Kapitel only (the core's `PanelTab` rule).
    val seriesIdentifier = seriesId.orEmpty()
    val hasEpisodes = seriesId != null
    var tab by remember { mutableStateOf(if (hasEpisodes) FolgenTab.Episodes else FolgenTab.Chapters) }
    // Mirrors `passendeStaffel(toward:)`: the current episode's season, not the one last chosen on the series page.
    fun matching(list: List<Season>, remembered: String?) =
        list.firstOrNull { it.id == seasonIdentifier }?.id ?: list.firstOrNull { it.id == remembered }?.id ?: list.firstOrNull()?.id
    val preloaded = remember(seriesIdentifier) { app.seriesCache[seriesIdentifier] }
    var seasons by remember(seriesIdentifier) { mutableStateOf(preloaded?.playerSeasons.orEmpty()) }
    var selected by remember(seriesIdentifier) { mutableStateOf(preloaded?.let { matching(it.playerSeasons, it.selected) }) }
    // The rows by season, and the season whose row stands: a chosen season keeps the old row until its episodes are there. `null` until
    // the first row, which stands at once; only a change of season fades over.
    val rows = remember(seriesIdentifier) { mutableStateMapOf<String, List<Episode>>() }
    var rowSeason by remember(seriesIdentifier) {
        mutableStateOf(selected?.takeIf { s -> playerStrip(app.episodesCache[s])?.takeIf { it.isNotEmpty() }?.also { rows[s] = it } != null })
    }
    fun show(season: String, list: List<Episode>) { rows[season] = list; rowSeason = season }
    val run = rememberCoroutineScope()

    // **Reload after a change to watch state** (tile menu): the check mark on the image and the swipe row
    // should be right at once, not on the next open of the layer.
    suspend fun episodesRefresh() {
        val g = selected ?: return
        try {
            val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, g).await() })
            if (selected == g) show(g, f)
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }

    /** The server gave no list this time; what shows is an earlier one, and the layer asks again. */
    var seasonsMissing by remember(seriesIdentifier) { mutableStateOf(false) }
    suspend fun load() {
        try {
            val s = seriesForPlayer(app, seriesIdentifier)
            seasons = s.playerSeasons; seasonsMissing = s.seasonsMissing
            if (selected == null || seasons.none { it.id == selected }) selected = matching(seasons, s.selected)
            val g = selected ?: return
            if (rows[g].isNullOrEmpty()) playerStrip(app.episodesCache[g])?.takeIf { it.isNotEmpty() }?.let { show(g, it) }
            val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, g).await() })
            if (selected == g) show(g, f)
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    LaunchedEffect(seriesIdentifier) {
        if (!hasEpisodes) return@LaunchedEffect
        load()
        for (wait in seasonsAskedAgain) { if (seasons.isNotEmpty() && !seasonsMissing) break; delay(wait); load() }
    }

    LaunchedEffect(seasons, selected) { onSeasons(seasons, selected) }
    fun chooseSeason(new: String) {
        if (new == selected) return
        selected = new
        playerStrip(app.episodesCache[new])?.let { show(new, it) }
        run.launch {
            try {
                val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, new).await() })
                if (selected == new) show(new, f)
            } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
    }
    LaunchedEffect(chosen) { chosen?.let { chooseSeason(it) } }

    // **Folgen as the sheet's content** (iOS `PlayerSheet` `sheetContent`): the head holds Folgen | Kapitel as a switch (only where
    // the title has chapters) and the season button beside it (only with more than one season); the row of tiles stands right under it.
    val tabs = buildList { if (hasEpisodes) add(FolgenTab.Episodes); if (chapters.rows.isNotEmpty() || !hasEpisodes) add(FolgenTab.Chapters) }
    fun tabLabel(t: FolgenTab) = translated(if (t == FolgenTab.Episodes) "Folgen" else "Kapitel")
    val nowLabel = translated("Läuft")
    // The whole panel stands in the room the glass leaves, no scrolling of the sheet (PlayerLayers.swift:993 `sheetRoom`).
    val sheetRoom = maxOf(0f, de.paulherter.swiftly.design.parts.LocalSwiftlyMenuMaxHeight.current - de.paulherter.swiftly.design.parts.LocalSwiftlyMenuBottomInset.current)
    Column(Modifier.fillMaxWidth().height(sheetRoom.dp)) {
        // A sideways phone: the gap under the head shrinks so the cards keep a size worth tapping (`sheetTight`).
        SwiftlyPlayerSheetBar(Modifier.padding(bottom = (if (sheetRoom < 330f) SwiftlyTokens.Spacing.railTitle else SwiftlyPending.playerSheetHeaderGap).dp)) {
            if (tabs.size > 1) SwiftlyPlayerSheetTabs(tabs.map { SwiftlyPlayerSheetTab(it.name, tabLabel(it)) }, tab.name, pick = { id -> tab = FolgenTab.valueOf(id) })
            else Text(tabLabel(tab), style = de.paulherter.swiftly.design.parts.partFont(SwiftlyPending.playerSheetTitle), color = Theme.font, maxLines = 1)
            PlayerFade(tab == FolgenTab.Episodes && seasons.size > 1, SwiftlyMotion.Role.Select) {
                SwiftlyPlayerSheetDrop(seasonLabel() ?: (seasons.firstOrNull { it.id == selected } ?: seasons.firstOrNull())?.name.orEmpty(),
                    onClick = { session.open(MenuKind.Seasons) },
                    modifier = Modifier.onGloballyPositioned { session.anchors[MenuKind.Seasons] = it.boundsInWindow() })
            }
        }
        PlayerCrossfade(tab, SwiftlyMotion.Role.Toggle, Modifier.weight(1f).fillMaxWidth()) { shownTab ->
        if (shownTab == FolgenTab.Chapters) {
            PanelStrip(focus = chapters.rows.indexOfFirst { it.current }.takeIf { it >= 0 }, count = chapters.rows.size, lines = 1, overview = null,
                       modifier = Modifier.fillMaxSize()) { width ->
                items(chapters.rows, key = { it.index }) { c ->
                    // The running chapter is larger like the running episode (PlayerLayers.swift:1240).
                    val tileWidth = width * (if (c.current) RUNNING_GROWTH else 1f)
                    Box {
                        SwiftlyTile(SwiftlyTileMode.Landscape, SwiftlyTileSize.Phone, c.heading(chapters.numberTitle), subtitle = c.startText,
                                    width = tileWidth, look = rememberTileLook(), onClick = { jump(c.start) }) {
                            preview(c.start)?.let { Image(it.asImageBitmap(), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) }
                        }
                        if (c.current) RunningMark(tileWidth, nowLabel)
                    }
                }
            }
        } else {
            // A new season's row fades over the old one (`Theme.reveal` in `episodesLoad(seasonSwitched:)`).
            rowSeason?.let { season -> PlayerCrossfade(season, SwiftlyMotion.Role.Standard, Modifier.fillMaxSize()) { shownSeason ->
            val episodes = rows[shownSeason].orEmpty()
            val running = episodes.firstOrNull { it.id == runningId }
            // The running episode's description under the row (PlayerLayers.swift:996 `runningOverview`).
            val overview = running?.overview?.trim()?.takeIf { it.isNotEmpty() }
            PanelStrip(focus = episodes.indexOfFirst { it.id == runningId }.takeIf { it >= 0 }, count = episodes.size, lines = 2, overview = overview,
                       modifier = Modifier.fillMaxSize()) { width ->
                items(episodes, key = { it.id }) { f ->
                    val menu = tilePressMenu(TileMenuRequest(f.id, f.title, "Episode", f.image, landscape = true, f.subline,
                                                             inPlayer = true, afterwards = { run.launch { episodesRefresh() } }))
                    val ongoing = f.id == runningId
                    val tileWidth = width * (if (ongoing) RUNNING_GROWTH else 1f)
                    // "3. Name" (PlayerLayers.swift:1068 `sheetEpisodeName`), then the length, or "Noch … Min." where it was left
                    // (the running one at the picture's position), PlayerLayers.swift:1199-1201.
                    val header = f.number?.let { "$it. ${f.name.ifEmpty { f.title }}" } ?: f.name.ifEmpty { f.title }
                    val minutes = f.runtimeMin?.let { translated("%d Min.", it) } ?: f.subline
                    val line = when {
                        ongoing -> remainingWords(duration().takeIf { it > 0 } ?: f.runtimeMin?.times(60.0), position()) ?: minutes
                        f.watched -> minutes
                        else -> f.remainingTime ?: minutes
                    }
                    val share = if (ongoing) duration().takeIf { it > 0 }?.let { (position() / it).toFloat() } else if (f.watched) null else f.progress?.toFloat()
                    Box {
                        SwiftlyTile(SwiftlyTileMode.Landscape, SwiftlyTileSize.Phone, header, subtitle = line, progress = share,
                                    badge = if (f.watched) de.paulherter.swiftly.design.parts.SwiftlyTileBadge.Watched else null,
                                    width = tileWidth, look = rememberTileLook(), onClick = { start(f.id) }, menu = menu) {
                            ServerPicture(model = f.image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        }
                        if (ongoing) RunningMark(tileWidth, nowLabel)
                    }
                }
            }
            } }
        }
        }
    }
}

/** The running card is the larger one (PlayerLayers.swift:1194, `* 1.16`). */
private const val RUNNING_GROWTH = 1.16f

/** "Noch 4 Min." / "Noch 1 Std. 5 Min.": the core counts (`rule_remaining`), the words are the catalogue's (TitleDetails.swift:138). */
internal fun remainingWords(total: Double?, since: Double): String? {
    val r = de.paulherter.swiftly.rustcore.ruleRemaining(total, since) ?: return null
    return when {
        r.hours == 0L -> translated("Noch %d Min.", r.minutes)
        r.minutes == 0L -> translated("Noch %d Std.", r.hours)
        else -> translated("Noch %d Std. %d Min.", r.hours, r.minutes)
    }
}

/**
 * **The row of the sheet, edge to edge** (PlayerLayers.swift:1007 `sheetStrip`): the row reaches over the sheet's side margins
 * ([LocalSwiftlyMenuBleed]) and gives them back as content padding, so cards slide to the screen's edge. Every card the same size, as
 * large as the room leaves after the captions and the description (260 at most); the running one stands first, the one before it cut
 * at the left edge.
 */
@Composable
private fun PanelStrip(focus: Int?, count: Int, lines: Int, overview: String?, modifier: Modifier = Modifier,
                       tiles: androidx.compose.foundation.lazy.LazyListScope.(Float) -> Unit) {
    val bleed = de.paulherter.swiftly.design.parts.LocalSwiftlyMenuBleed.current
    val menuRoom = de.paulherter.swiftly.design.parts.LocalSwiftlyMenuMaxHeight.current - de.paulherter.swiftly.design.parts.LocalSwiftlyMenuBottomInset.current
    val state = rememberLazyListState(initialFirstVisibleItemIndex = focus ?: 0)
    val density = LocalDensity.current
    // On a large screen the row stands in the middle of the room under the head, not at its top (`swiftlySheetCentred`).
    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = if (sheetCentred()) Alignment.CenterStart else Alignment.TopStart) {
        val roomHeight = if (constraints.hasBoundedHeight) maxHeight.value else menuRoom
        // Picture, the caption's lines and the description must fit under the head (PlayerLayers.swift:1012-1016).
        val caption = if (lines == 2) 46f else 28f
        val below = if (overview == null) 0f else 54f + SwiftlyTokens.Spacing.md
        val width = minOf(260f, maxOf(120f, (roomHeight - caption - below) * 16f / 9f))
        val viewport = maxWidth.value + 2 * bleed
        // Where the running card lands (`firstSpot` = UnitPoint(x: 0.04)): first in the row, a little in, the card before it cut.
        val inset = 0.04f * (viewport - 2 * bleed - width * RUNNING_GROWTH)
        LaunchedEffect(focus, count, width) {
            val index = focus ?: return@LaunchedEffect
            state.scrollToItem(index, -with(density) { inset.dp.roundToPx() })
        }
        Column(verticalArrangement = Arrangement.spacedBy(SwiftlyPending.playerStripCaptionGap.dp)) {
            LazyRow(
                Modifier.layout { m, c ->
                    // Over the sheet's margins on both sides (`.frame(width: room + 2 * bleed).offset(x: -bleed)`).
                    val extra = (2 * bleed).dp.roundToPx()
                    val p = m.measure(c.copy(minWidth = c.maxWidth + extra, maxWidth = c.maxWidth + extra))
                    layout(c.maxWidth, p.height) { p.place(-extra / 2, 0) }
                }, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(),
                state = state, contentPadding = PaddingValues(horizontal = bleed.dp),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.Top,
            ) { tiles(width) }
            if (overview != null) Text(overview, style = de.paulherter.swiftly.design.parts.partFont(SwiftlyPending.playerSheetRowText), color = SwiftlyPending.playerSheetDim.color,
                                       maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 560.dp).padding(top = SwiftlyTokens.Spacing.md.dp))
        }
    }
}

/** "▶ Läuft" on the running card and a ring around its picture, in the accent colour (PlayerLayers.swift:1218 `runningMark`). */
@Composable
private fun RunningMark(width: Float, label: String) {
    val shape = smoothRoundedShape(SwiftlyTileMetrics.radius(SwiftlyTileMode.Landscape, SwiftlyTileSize.Phone).dp)
    Box(Modifier.size(width.dp, (width * 9f / 16f).dp).border(2.dp, Theme.accent, shape)) {
        Row(Modifier.padding(SwiftlyPending.playerTileNowInset.dp)
                .height(20.dp).background(Theme.accent, CircleShape).padding(horizontal = SwiftlyTokens.Spacing.sm.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically) {
            val ink = SwiftlyPending.playerTileNowInk.color
            Symbol(Glyph.Play, SwiftlyPending.playerTileNowGlyph.dp, color = ink)
            Text(label, style = de.paulherter.swiftly.design.parts.partFont(SwiftlyPending.playerTileNow), color = ink, maxLines = 1)
        }
    }
}

/** Length of the skip button's countdown (`OfferingLayer.buttonDuration`). */
const val SKIP_BUTTON_SECONDS = 6.0

/**
 * **The card's fill as one continuous motion** (following it tick by tick stuttered); counterpart to
 * `FillClock` in the package. Running: linear from the current state to full over the remaining
 * time. Stopped: holds exactly there. Resumed: from there, never backwards. Without a card null.
 */
@Composable
fun continuousFill(share: Double?, running: Boolean, length: Double): Float {
    val value = remember { androidx.compose.animation.core.Animatable(0f) }
    val present = share != null
    LaunchedEffect(present, running) {
        if (!present) { value.snapTo(0f); return@LaunchedEffect }
        if (!running) { value.stop(); return@LaunchedEffect }
        val since = maxOf(value.value, (share ?: 0.0).toFloat())
        value.snapTo(since)
        val rest = ((1f - since) * length * 1000).toInt().coerceAtLeast(1)
        // A countdown is time, not decoration: it keeps running under "Remove animations" (`FillClock` reads the clock).
        withContext(de.paulherter.swiftly.design.FullDuration) { value.animateTo(1f, tween(rest, easing = LinearEasing)) }
    }
    return value.value
}

/** A fixed line of the tech overlay from `Kern.techFixed`: name quiet, value bright; `header` is the delivery. */
data class TechRow(val name: String?, val text: String, val art: String, val header: Boolean)

/**
 * **The tech overlay**, mirrors `TechBadge` in Sources/Shared. Top left, accepts nothing.
 *
 * **Only what a viewer wants to know**: delivery, reason, picture, audio, subtitles, file and buffer
 * are core lines and always shown; the loss line only if something was lost. Position, demuxer,
 * display, run, decoder and stream counters appear only in measuring mode (`techBadgeMeasure`,
 * via a start extra). Beyond the core lines [Kappliste] takes lines only while 55 % of the offered
 * height suffices: drop rather than scroll, the overlay takes no input.
 *
 * Font of the scale (`small`, tabular digits) instead of monospace; background `reason` at 0.78, no
 * border. `far`: the TV, 420 wide, spacing 7, padding 20/16, corner `cornerSmall`.
 * "Late" is missing: libVLC on Android does not count late frames; a zero would be a lie.
 *
 * Not `private`: `tv/TvPlayer.kt` shows the same overlay in the same place.
 */
@Composable
fun TechBadge(fixed: List<TechRow>, live: JSONObject?, position: () -> Double, duration: Double, measure: Boolean, far: Boolean,
                  modifier: Modifier = Modifier, hint: String? = null) {
    val digits = "tnum"
    val font = Theme.small.copy(fontFeatureSettings = digits)
    val headerFont = Theme.tile.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = digits)
    val spacing = if (far) 7.dp else 4.dp
    fun comma(x: Double, set: Int = 1) = String.format(Locale.getDefault(), "%.${set}f", x)
    val rows = mutableListOf<Pair<Boolean, @Composable () -> Unit>>()
    fun kern(z: @Composable () -> Unit) { rows += true to z }
    fun rest(z: @Composable () -> Unit) { rows += false to z }
    @Composable fun measureRow(text: String, conspicuous: Boolean) {
        if (conspicuous) Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            Symbol(Glyph.Warning, 10.dp, color = Theme.warning)
            Text(text, style = font, color = Theme.warning)
        } else Text(text, style = font, color = Theme.fontQuiet)
    }
    @Composable fun detail(name: String, value: String, conspicuous: Boolean = false) {
        if (conspicuous) measureRow("$name $value", true)
        else Text(buildAnnotatedString {
            withStyle(SpanStyle(color = Theme.fontQuiet)) { append(name) }
            withStyle(SpanStyle(color = Theme.font)) { append(" $value") }
        }, style = font)
    }
    // **If no frame ever arrived, that goes under the header** (mirrors `TechBadge.swift`, `FirstFrame` in
    // the package). After header and transcode reason, before "Bild", like on Apple.
    val hintPre = fixed.indexOfFirst { !it.header && it.name != null }.let { if (it < 0) fixed.size else it }
    fun hintRow() = hint?.let { h -> kern { Text(h, style = font, color = Theme.warning,
        maxLines = if (measure) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis) } }
    fixed.forEachIndexed { i, z ->
        if (i == hintPre) hintRow()
        when {
            z.header -> kern { Text(z.text, style = headerFont, color = if (z.art == CoreWords.InfoArt.GOOD) Theme.accent else Theme.warning) }
            z.name == null -> kern { Text(z.text, style = font, color = Theme.warning, maxLines = if (measure) Int.MAX_VALUE else 2,
                                          overflow = TextOverflow.Ellipsis) }
            else -> kern { detail(z.name, z.text) }
        }
    }
    if (hintPre == fixed.size) hintRow()
    live?.let { w ->
        // **Buffer: seconds of reserve and what arrives**, one line. KiB only when measuring.
        val seconds = w.fieldNumber("vorratSekunden")
        val parts = buildList {
            seconds?.let { add("${comma(it)} s") }
            if (measure) add("${w.optLong("vorratKiB")} KiB")
            w.fieldText("eingang")?.let { add("${translated("Eingang")} $it") }
        }
        if (parts.isNotEmpty()) kern { detail(translated("Puffer"), parts.joinToString(" · "), (seconds ?: Double.MAX_VALUE) < 2) }
        val discarded = w.optLong("verworfen"); val audioDistance = w.optLong("tonVerloren")
        val loss = discarded > 0 || audioDistance > 0
        if (measure || loss) rest { measureRow("${translated("Verworfen")} $discarded · ${translated("Ton weg")} $audioDistance", loss) }
    }
    if (measure) {
        if (duration > 1) rest { measureRow("${translated("Stelle")} ${timeText(position())} / ${timeText(duration)}", false) }
        live?.let { w ->
            // A hairline: above it the file, below it what counts up while playing.
            rest { Box(Modifier.padding(vertical = spacing / 2).width(if (far) 260.dp else 150.dp).height(1.dp).background(Theme.margin)) }
            val should = w.fieldNumber("soll")
            w.fieldText("demuxer")?.let { rest { measureRow("${translated("Demuxer")} $it", false) } }
            val shows = w.fieldNumber("zeigt")
            rest { measureRow("${translated("Zeigt Ø")} ${shows?.let { comma(it) } ?: "—"} fps · ${translated("Gezeigt")} ${w.optLong("gezeigt")}",
                             shows != null && should != null && shows < should - 2) }
            val run = w.fieldNumber("lauf")
            rest { measureRow("${translated("Lauf")} ${run?.let { "${(it * 100).roundToInt()} %" } ?: "—"}", (run ?: 1.0) < 0.97) }
            val decoded = w.fieldNumber("dekodiert")
            rest { measureRow("${translated("Dekodiert Ø")} ${decoded?.let { comma(it) } ?: "—"} fps",
                             decoded != null && should != null && decoded < should - 2) }
            val broken = w.optLong("beschaedigt"); val jumps = w.optLong("spruenge")
            rest { measureRow("${translated("Beschädigt")} $broken · ${translated("Sprünge")} $jumps", broken > 0 || jumps > 0) }
        }
    }
    val form = smoothRoundedShape(if (far) Theme.cornerSmall else Theme.corner)
    Box(modifier.clip(form).background(Theme.reason.copy(alpha = 0.78f))
            .padding(horizontal = if (far) 20.dp else 12.dp, vertical = if (far) 16.dp else 10.dp)
            .width(if (far) 420.dp else 260.dp)
            .clearAndSetSemantics { contentDescription = fixed.joinToString(", ") { listOfNotNull(it.name, it.text).joinToString(" ") } }) {
        TruncatedList(spacing, if (measure) null else 0.55f, rows.map { it.first }) { rows.forEach { it.second() } }
    }
}

/**
 * **A column with a maximum height that drops rows instead of scrolling** (mirrors `TruncatedList`). Core
 * lines always stay; it takes the others from the top while they fit in `share` of the offered
 * height, and stops at the first that no longer fits. The order is the ranking.
 */
@Composable
private fun TruncatedList(spacing: Dp, share: Float?, kern: List<Boolean>, content: @Composable () -> Unit) {
    Layout(content) { parts, constraints ->
        val limit = if (share != null && constraints.hasBoundedHeight) constraints.maxHeight * share else Float.POSITIVE_INFINITY
        val padding = spacing.roundToPx()
        val free = constraints.copy(minWidth = 0, minHeight = 0, maxHeight = Constraints.Infinity)
        var sum = 0; var full = false
        val state = parts.mapIndexed { i, t ->
            val g = t.measure(free)
            val new = sum + (if (sum == 0) 0 else padding) + g.height
            if (!kern.getOrElse(i) { false } && (full || new > limit)) { full = true; null } else { sum = new; g }
        }
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else state.maxOfOrNull { it?.width ?: 0 } ?: 0
        layout(width, sum) {
            var y = 0
            state.forEach { g -> if (g != null) { g.place(0, y); y += g.height + padding } }
        }
    }
}


/** "Untertitel suchen …" (a row of the core's Ton & Untertitel menu): the core's subtitle search as a layer. */
@Composable
private fun SubtitleSearchLayer(mediaWork: PlayItem, margin: Rand, close: () -> Unit) {
    val vm = remember { mediaWork.subtitleSearchVm() }
    if (vm == null) LaunchedEffect(Unit) { close() }
    else SubtitleSearchPanel(vm, margin, back = close) { index -> mediaWork.subtitleAdded(index); close() }
}

/** The core's `SubtitleSearchPart` drawn as it is: language chips, then the rows of the phase (`SubtitleSearchPanel` on iOS). */
@Composable
private fun SubtitleSearchPanel(vm: SubtitleSearchVm, margin: Rand, back: () -> Unit, added: (Long?) -> Unit) {
    val part = rememberSubtitleSearch(vm, added)
    Box(Modifier.fillMaxSize()) {
        LayersReason()
        val inset = PlayerMetric.inset
        Column(Modifier.fillMaxSize().padding(start = margin.page, end = margin.page, top = margin.top)
                .padding(horizontal = PlayerMetric.page).padding(top = PlayerMetric.top + PlayerMetric.button),
            verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            Text(part.title, style = titleStyle, color = Theme.font, modifier = Modifier.padding(horizontal = inset).semantics { heading() })
            Row(Modifier.padding(horizontal = inset), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                part.languages.forEach { l ->
                    Text(l.label, style = Theme.listTitle, color = if (l.selected) Theme.font else Theme.fontQuiet, maxLines = 1,
                         modifier = Modifier.clip(CircleShape)
                             .background(if (l.selected) SwiftlyPending.chipSelectedOnPicture.color else Color.Transparent)
                             .pressRow { vm.send(SubtitleSearchIntent.Search(l.value)) }
                             .padding(horizontal = SwiftlyTokens.Spacing.md.dp, vertical = SwiftlyTokens.Spacing.xs.dp).semantics { this.selected = l.selected })
                }
            }
            Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())
                    .padding(bottom = margin.bottom)) {
                when (part.phase) {
                    SubtitleSearchPhase.IDLE, SubtitleSearchPhase.LOADING ->
                        de.paulherter.swiftly.design.parts.SwiftlySpinner(Modifier.align(Alignment.CenterHorizontally).padding(top = SwiftlyTokens.Spacing.xl.dp))
                    SubtitleSearchPhase.RESULTS, SubtitleSearchPhase.DOWNLOADING -> part.rows.forEach { r ->
                        Row(Modifier.fillMaxWidth()
                                .pressRow { if (part.phase != SubtitleSearchPhase.DOWNLOADING) vm.send(SubtitleSearchIntent.Download(r.id)) }
                                .padding(horizontal = inset, vertical = SwiftlyTokens.Spacing.sm.dp),
                            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.railTitle.dp), verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(r.title, style = Theme.listTitle, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(r.sourceLine, style = Theme.small, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (r.metaLine.isNotEmpty()) Text(r.metaLine, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            de.paulherter.swiftly.design.parts.SwiftlySpinner(Modifier.alpha(if (r.busy) 1f else 0f))
                        }
                    }
                    else -> Text(part.message.orEmpty(), style = Theme.listTitle, color = Theme.fontQuiet,
                                 modifier = Modifier.padding(horizontal = inset).padding(top = SwiftlyTokens.Spacing.lg.dp))
                }
            }
        }
        Box(Modifier.padding(start = margin.page, end = margin.page, top = margin.top)) { LayersHeader(margin, back) }
    }
}

/**
 * **The "2×" pill while a hold runs** (iOS `AppParts.holdBadge`), shared by phone and TV: the shared badge over the picture. Only a
 * label: nothing to hit. The caller places it (top centre); the TV brings its own [label].
 */
@Composable
fun HoldPill(shown: Boolean, modifier: Modifier, label: @Composable () -> Unit = {
    SwiftlyBadge(SwiftlyBadgeKind.Glass, "2×", icon = { Symbol(Glyph.DoubleSpeed, SwiftlyTokens.TypeScale.labelTile.size.dp, color = Theme.font, filled = true) })
}) {
    val fade: FiniteAnimationSpec<Float> = Motion.select()
    SwiftlyVisibility(shown, modifier, enter = fadeIn(fade), exit = fadeOut(fade)) {
        Box(Modifier.clearAndSetSemantics {}) { label() }
    }
}

/** The one line under the top bar (a hint of the player), at the controls' opacity; the caller places it. */
@Composable
internal fun PlayerHintLine(hint: String?, modifier: Modifier = Modifier, alpha: () -> Float) {
    hint?.let {
        Text(it, style = Theme.small.copy(textAlign = TextAlign.Center), color = Theme.font,
             modifier = modifier.fillMaxWidth().padding(horizontal = PlayerMetric.page).graphicsLayer { this.alpha = alpha() })
    }
}

/** The held chain's Play hands over to the next episode (the core's next tick); VLC must not replay the ended one. */
internal fun playAnswered(chainHeld: Boolean, handOver: () -> Unit, goOn: () -> Unit) { if (chainHeld) handOver() else goOn() }

/** Whether the controls (and so the hint line) are up: the held chain ("Schaust du noch?") keeps them up until Play. */
internal fun controlsUpFor(visible: Boolean, chainHeld: Boolean): Boolean = visible || chainHeld

/** A hint goes after [ms] (the phone five seconds, the TV four), unless the core says it stays (`hinweisBleibt`: the held chain's question). Phone and TV both use this. */
@Composable
internal fun HintTimer(hint: String?, stays: Boolean, ms: Long = 5000, clear: () -> Unit) {
    LaunchedEffect(hint, stays) { if (hint != null && !stays) { delay(ms); clear() } }
}


/**
 * The player's veil as iOS `PlayerScrim` draws it, over a window of this size: the flat picture tone plus a band at the top
 * ([top] px, 200 dp) and one at the bottom ([bottom] px, 260 dp), all at [alpha]. The bands come in px because a recorded
 * layer's scope has no density of its own to ask. Drawn by the veil over the video and into the glass's copy of the picture.
 */
internal fun androidx.compose.ui.graphics.drawscope.DrawScope.drawPlayerVeil(alpha: Float, top: Float, bottom: Float) {
    if (alpha <= 0f) return
    val pending = de.paulherter.swiftly.design.SwiftlyPending
    drawRect(pending.scrimPicture.color.copy(alpha = pending.scrimPicture.alpha * alpha))
    drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(
        0f to pending.scrimBandTop.color.copy(alpha = pending.scrimBandTop.alpha * alpha),
        pending.scrimBandHold to pending.scrimBandTop.color.copy(alpha = pending.scrimBandTop.alpha * alpha), 1f to Color.Transparent,
        startY = 0f, endY = top), size = androidx.compose.ui.geometry.Size(size.width, top))
    drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(
        0f to Color.Transparent, pending.scrimBandKnee to pending.scrimBandBottomKnee.color.copy(alpha = pending.scrimBandBottomKnee.alpha * alpha),
        1f to pending.scrimBandBottom.color.copy(alpha = pending.scrimBandBottom.alpha * alpha),
        startY = size.height - bottom, endY = size.height),
        topLeft = androidx.compose.ui.geometry.Offset(0f, size.height - bottom), size = androidx.compose.ui.geometry.Size(size.width, bottom))
}
