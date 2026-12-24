// Twin of Parts/ZoomTransition.swift: one zoom open for every tile that opens a page. The page grows out of the tapped tile;
// back (button, predictive back gesture) shrinks it into the tile again. iOS uses the system zoom
// (`navigationTransition(.zoom)`): the page is scaled into the tile's frame under a rounded mask and comes up from there.
// Android draws the same thing on the page's own layer: the tile reports where it stands (and keeps a snapshot of its picture,
// like the system zoom's source snapshot); the card is one rect flying straight between the tile's frame and the page's frame,
// one spring. In it the page is scaled to cover the card from the first frame, and the tile's whole picture lies over it and
// fades out early; closing is the same backwards (iOS, measured on the checker's videos: open 0.36 s, close 0.27 s of motion;
// the iOS recording: one rect, source snapshot gone after about two of nineteen frames). (Compose's shared elements need both ends inside one
// AnimatedContent; our tiles live in pages that stay put, and a first try with them stretched the poster across the screen.)
// Under Reduce Motion the page only fades.
//
// Pulling back: dragging the open page down (it must be scrolled to its top) makes it follow the finger, shrinking and rounding its
// corners as the system zoom does. Letting go past a third of the way, or with a downward fling, flies it from where it is into
// its tile; letting go earlier springs it back. The pulled state fades out with the flight's growth, so the card needs no hand-over.
// The back gesture from the screen's edge drags the same card, in both directions (`dragBegin`, `dragTo`).
//
// A flight can be turned round at any moment: back while the page still grows, or a tap on the tile while it flies home. It ends
// with its spring, not on a timer. While the card flies home it takes the touches it covers and nothing else: the page below scrolls
// and opens tiles from the first frame.
//
//   host:         SwiftlyZoomScope { … }                          (once, around everything that holds tiles and pages)
//   tile:         Modifier.swiftlyZoomSource(id, row)              (on the tile's picture)
//                 Modifier.swiftlyZoomPicture(id, row)             (inside it, on the bare picture: the head's stand-in)
//   opened page:  SwiftlyZoomFlight(slot, …).open() / .close { }   (kept by the host as long as the page is on screen)
//   destination:  SwiftlyZoomDestination(flight) { page }          (where the opened page is shown)
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.unit.Velocity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.runtime.DisposableEffect
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.util.lerp
import de.paulherter.swiftly.design.FullDuration
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlin.math.hypot

/** Which tile a title was opened from: the title plus the row it sits in (the same title in two rows = two sources). */
data class SwiftlyZoomSlot(val row: String, val id: String) {
    val key: String get() = "zoom/$row/$id"
}

/** Remembers which tile was touched last, so the page zooms back into that very tile. */
class SwiftlyZoomPick {
    var picked by mutableStateOf<SwiftlyZoomSlot?>(null)
        internal set
    /** The slots whose page is open or flies (their tile hides while the card stands for it, like the iOS source view). */
    internal val away = mutableStateMapOf<SwiftlyZoomSlot, Unit>()
    /** Where each tile stood last, in root coordinates (px). */
    internal val bounds = mutableStateMapOf<SwiftlyZoomSlot, Rect>()
    /** Each tile's picture as last drawn (the system zoom's source snapshot): the closing card and the head stand-in draw it. */
    internal val snapshots = mutableStateMapOf<SwiftlyZoomSlot, GraphicsLayer>()
    /** Each tile's bare picture (no badge, no progress line) as last drawn: the head's stand-in, which never carries the tile's marks. */
    internal val pictures = mutableStateMapOf<SwiftlyZoomSlot, GraphicsLayer>()

    fun note(row: String, id: String) { picked = SwiftlyZoomSlot(row, id) }

    /**
     * The noted tile, once: an open takes it so a later open (from a button, a link) never zooms out of a stale tile. [level] is
     * the page the tap happened on ([LocalSwiftlyZoomLevel]): its tiles registered under it.
     */
    fun take(level: String = ""): SwiftlyZoomSlot? = picked?.let { SwiftlyZoomSlot(zoomRowAt(level, it.row), it.id) }.also { picked = null }
}

internal val LocalSwiftlyZoom = compositionLocalOf<SwiftlyZoomPick?> { null }

/**
 * The page a tile sits on (the host's stack place, e.g. "home/0"). Tiles register under it, so the same title in a row of the
 * same name on two pages are two sources: the Movies grid and the "Similar titles" row of the title page above it both say
 * "grid". With one key, the title page's tiles took over the grid's snapshots and places and took them along when it closed,
 * so the next title opened from the grid had no poster in its card (snapshot null for grid/ra1 after ra0's page).
 */
val LocalSwiftlyZoomLevel = compositionLocalOf { "" }

private fun zoomRowAt(level: String, row: String) = if (level.isEmpty()) row else "$level|$row"

/**
 * The picture of the tile the shown page was opened from, drawn to fill a box (crop, top aligned), or `null` without one.
 * A page's head draws it under its own picture until that has loaded, so the head is never empty in frame 1.
 */
val LocalSwiftlyZoomPicture = compositionLocalOf<(DrawScope.() -> Unit)?> { null }

/**
 * The zoom's spring: iOS measured on the checker's videos (frame difference, 30 fps): opening moves 0.36 s, closing 0.27 s,
 * no visible overshoot. Blur-Labor variant B with these values measured 0.37 s / 0.30 s on the GPU emulator.
 */
/**
 * The flight's curves, fitted to the system zoom's frames (60 fps screen recordings, card width per frame): both are critically
 * damped springs that start part-way, because the system's first drawn frame already stands well into the flight. Opening: natural
 * frequency 16 /s, first drawn frame at 0.19 of the way with the speed a spring started 50 ms earlier would have. Closing:
 * 25 /s, first drawn frame at 0.62 of the way.
 */
private const val openStiffness = 256f
private const val openStart = 0.19f
private const val openStartSpeed = 5.75f
private const val closeStiffness = 625f
private const val closeStart = 0.62f
/**
 * The tile's picture over the growing page: whole and opaque while the card leaves the tile, gone by [posterOutTo] of the way
 * (the system zoom cross-fades its source snapshot out within the first frames: about
 * two of nineteen 60-fps frames). A function of the flight's growth only, so closing is the exact reverse.
 */
private const val posterOutTo = 0.45f
private fun posterShare(grow: Float): Float {
    val t = ((grow - openStart) / (posterOutTo - openStart)).coerceIn(0f, 1f)
    return 1f - t * t * (3f - 2f * t)
}
/** A stand-in picture is drawn into the head only where its shape is near the head's (a portrait poster is not cropped into a landscape head). */
private const val standInAspectLimit = 1.4f
/** The grid behind darkens only slightly while the card flies (the system zoom leaves it nearly bright). */
private const val dimBehind = 0.18f
/** Pulling back: how far the pull shrinks the card per screen height of pull, the corner it takes, and where letting go closes. */
private const val pullShrink = 0.5f
private const val pullCornerDp = 36f
private const val pullCloseShare = 0.2f
private const val pullCloseVelocity = 1800f

@Composable
fun SwiftlyZoomScope(pick: SwiftlyZoomPick = remember { SwiftlyZoomPick() }, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalSwiftlyZoom provides pick, content = content)
}

/** The zoom state of the nearest scope (to note a tap: `swiftlyZoomPick()?.note(row, id)` before opening). */
@Composable
fun swiftlyZoomPick(): SwiftlyZoomPick? = LocalSwiftlyZoom.current

/**
 * Marks a tile as the source of a zoom: it reports its place, keeps a snapshot of its picture and hides while the card flies for it.
 * [stays]: it stands on while its page is open (the sidebar's cover, which the page leaves uncovered).
 */
fun Modifier.swiftlyZoomSource(id: String, row: String = "", stays: Boolean = false): Modifier = composed {
    val pick = LocalSwiftlyZoom.current ?: return@composed this
    val level = LocalSwiftlyZoomLevel.current
    val slot = remember(level, row, id) { SwiftlyZoomSlot(zoomRowAt(level, row), id) }
    val snapshot = rememberGraphicsLayer()
    DisposableEffect(pick, slot, snapshot) {
        pick.snapshots[slot] = snapshot
        onDispose { if (pick.snapshots[slot] === snapshot) pick.snapshots.remove(slot) }
    }
    this.onGloballyPositioned { pick.bounds[slot] = it.boundsInRoot() }
        // The card carries the picture while it flies; the tile is back the moment the card has landed.
        .graphicsLayer { alpha = if (!stays && pick.away.containsKey(slot)) 0f else 1f }
        .drawWithContent {
            snapshot.record { this@drawWithContent.drawContent() }
            drawLayer(snapshot)
        }
}

/** Marks the bare picture inside a zoom source: its snapshot is what the opened page's head shows before its own picture is there. */
fun Modifier.swiftlyZoomPicture(id: String, row: String = ""): Modifier = composed {
    val pick = LocalSwiftlyZoom.current ?: return@composed this
    val level = LocalSwiftlyZoomLevel.current
    val slot = remember(level, row, id) { SwiftlyZoomSlot(zoomRowAt(level, row), id) }
    val layer = rememberGraphicsLayer()
    DisposableEffect(pick, slot, layer) {
        pick.pictures[slot] = layer
        onDispose { if (pick.pictures[slot] === layer) pick.pictures.remove(slot) }
    }
    this.drawWithContent {
        layer.record { this@drawWithContent.drawContent() }
        drawLayer(layer)
    }
}

/** Draws [layer] whole in [card]: as tall as the card, centred across it (a card narrower than the picture cuts its sides only). */
private fun DrawScope.drawPoster(layer: GraphicsLayer, card: Rect) {
    val src = layer.size
    if (src.width <= 0 || src.height <= 0) return
    val f = card.height / src.height
    translate(card.left + (card.width - src.width * f) / 2f, card.top) { scale(f, f, pivot = Offset.Zero) { drawLayer(layer) } }
}

/** Draws [layer] as wide as [card], along its top: a bar's picture keeps to the card's width while the card grows tall. */
private fun DrawScope.drawAcross(layer: GraphicsLayer, card: Rect) {
    val src = layer.size
    if (src.width <= 0 || src.height <= 0) return
    val f = card.width / src.width
    translate(card.left, card.top) { scale(f, f, pivot = Offset.Zero) { drawLayer(layer) } }
}

/** Draws [layer] filling [box] (crop, top aligned) at the origin. */
private fun DrawScope.drawFilling(layer: GraphicsLayer, box: Size) {
    val src = layer.size
    if (src.width <= 0 || src.height <= 0) return
    val f = maxOf(box.width / src.width, box.height / src.height)
    translate((box.width - src.width * f) / 2f, 0f) { scale(f, f, pivot = Offset.Zero) { drawLayer(layer) } }
}

/**
 * **One page's flight between its tile and its place.** The host makes it when a tile opens a page, keeps it with the page and drops
 * the page when [close] says the card has landed. Every call takes over from where the card is, at the speed it has.
 */
@Stable
class SwiftlyZoomFlight(
    val slot: SwiftlyZoomSlot, private val pick: SwiftlyZoomPick, private val scope: CoroutineScope, internal val reduce: Boolean,
) {
    /** 0 = the card sits in the tile, 1 = it fills its place. */
    internal val grow = Animatable(0f)
    /** How far the page has grown out of its tile, for what moves along with it (the page below steps back). */
    val progress: Float get() = grow.value.coerceIn(0f, 1f)
    /** The card is on its way home. */
    var homeward by mutableStateOf(false)
        private set
    /** How far the finger has pulled the open page, in px; the pulled look fades out with the flight's growth. */
    internal var pull by mutableStateOf(Offset.Zero)
        private set
    /** The point of the card that stays under the finger while it shrinks (shares of the card's width and height). */
    internal var pivot = pullPivot
        private set
    /** The page's place, in root coordinates (px). */
    internal var home by mutableStateOf(Rect.Zero)
    /** The page fills its place and nothing moves it. */
    val atRest: Boolean get() = !homeward && grow.value >= 1f && pull == Offset.Zero

    private var flight: Job? = null
    private var springBack: Job? = null
    private var touch = Offset.Zero
    private var pulledBefore = Offset.Zero

    /** The page grows out of its tile, or turns round when it was on its way home. */
    fun open() {
        homeward = false
        if (!reduce) pick.away[slot] = Unit
        val speed = grow.velocity
        flight?.cancel()
        if (pull != Offset.Zero) letGo()
        flight = scope.launch {
            if (reduce) { withContext(FullDuration) { grow.animateTo(1f, SwiftlyMotion.reducedFade()) }; return@launch }
            if (grow.value > 0f) { grow.animateTo(1f, flightSpring(openStiffness), speed); return@launch }
            // The opening waits for the page's first frames: composing and drawing the new page takes one long frame (about 90 ms
            // measured on the GPU emulator), and a flight started before it jumped from the tile to three quarters of the screen
            // in one step, with the half-faded page small in the tile before (round 6, cell 6). Meanwhile the card stands in
            // the tile showing the tile's own picture, which looks like the tile itself.
            repeat(2) { withFrameNanos { } }
            grow.snapTo(openStart)
            grow.animateTo(1f, flightSpring(openStiffness), openStartSpeed)
        }
    }

    /** The card flies home from where it is; [landed] runs once it sits in its tile, unless [open] turned it round before. */
    fun close(landed: () -> Unit) {
        homeward = true
        val speed = grow.velocity
        flight?.cancel()
        springBack?.cancel()
        flight = scope.launch {
            if (reduce) withContext(FullDuration) { grow.animateTo(0f, SwiftlyMotion.reducedFade()) }
            else {
                // Let go from a pull: the flight goes on from where the card is; otherwise its first frame is already under way.
                if (pull == Offset.Zero && grow.value >= 0.99f) grow.snapTo(closeStart)
                grow.animateTo(0f, flightSpring(closeStiffness), speed)
            }
            pick.away.remove(slot)
            landed()
        }
    }

    /** The page is gone without a flight (its stack was emptied): nothing runs on and its tile stands again. */
    fun end() {
        flight?.cancel()
        springBack?.cancel()
        pick.away.remove(slot)
    }

    /** The back gesture has the page at [at] (root coordinates, px): from here on the card hangs on that point. */
    fun dragBegin(at: Offset) {
        springBack?.cancel()
        touch = at
        pulledBefore = pull
        if (pull == Offset.Zero && !home.isEmpty) {
            pivot = Offset(((at.x - home.left) / home.width).coerceIn(0f, 1f), ((at.y - home.top) / home.height).coerceIn(0f, 1f))
        }
    }

    /** The finger is now at [at]: the card follows it one to one. */
    fun dragTo(at: Offset) { pull = pulledBefore + (at - touch) }

    /** Pulls the page down by [by] px (up, below zero, until it is back in its place); returns what it took. */
    internal fun pullDown(by: Float): Float {
        springBack?.cancel()
        if (pull == Offset.Zero) pivot = pullPivot
        val take = maxOf(by, minOf(0f, -pull.y))
        pull = pull.copy(y = pull.y + take)
        return take
    }

    /** Let go before it was enough: the page springs back into its place. */
    fun letGo() {
        springBack?.cancel()
        springBack = scope.launch {
            animate(Offset.VectorConverter, pull, Offset.Zero,
                    animationSpec = spring(dampingRatio = 0.9f, stiffness = Spring.StiffnessMedium)) { v, _ -> pull = v }
        }
    }

    /** The card for a page of [w] by [h] px whose tile stands at [tile] (root coordinates). */
    internal fun card(tile: Rect?, w: Float, h: Float): Rect {
        val f = tile?.translate(-home.left, -home.top) ?: return Rect(0f, 0f, w, h)
        val p = grow.value
        val c = Rect(lerp(f.left, 0f, p), lerp(f.top, 0f, p), lerp(f.right, w, p), lerp(f.bottom, h, p))
        // The pull: the card follows the finger and shrinks about the pivot; it fades with the flight's growth.
        if (pull == Offset.Zero) return c
        val sp = 1f - pullShrink * pulled(w, h)
        val size = Size(c.width * sp, c.height * sp)
        return Rect(Offset(c.left + (c.width - size.width) * pivot.x + pull.x * progress,
                           c.top + (c.height - size.height) * pivot.y + pull.y * progress), size)
    }

    /** How far the page is pulled away, 0 to 1 of the screen, along the pull. */
    internal fun pulled(w: Float, h: Float): Float = hypot(pull.x / w, pull.y / h).coerceIn(0f, 1f) * progress
}

/** Pulled down by its content, the page shrinks about its top centre. */
private val pullPivot = Offset(0.5f, 0f)
/** The spring rests within a thousandth of the way, so the card does not jump the last points into its tile. */
private fun flightSpring(stiffness: Float) = spring(dampingRatio = 1f, stiffness = stiffness, visibilityThreshold = 0.001f)

/**
 * Shows a page on its [flight]: growing out of its tile, filling its place, pulled by the finger, shrinking back into the tile.
 * [onPullDismiss] runs when a pull down on the page's content is let go far enough; `null`: it cannot be pulled. [onReopen] runs on a
 * tap on the tile while the card flies home into it. [bar]: the source is a wide bar (the mini player), not a tile: its picture stays
 * as wide as the card, and [sourceCorner] is its own corner radius.
 */
@Composable
fun SwiftlyZoomDestination(
    flight: SwiftlyZoomFlight, modifier: Modifier = Modifier, onPullDismiss: (() -> Unit)? = null, onReopen: () -> Unit = {},
    bar: Boolean = false, sourceCorner: Float? = null, content: @Composable () -> Unit,
) {
    val pick = LocalSwiftlyZoom.current
    val slot = flight.slot
    val tile = { pick?.bounds?.get(slot) }
    val snapshot = pick?.snapshots?.get(slot)
    // The system zoom's card has large corners (about 13 pt on the phone), more than the tile's own.
    val corner = sourceCorner ?: maxOf(SwiftlyTokens.Radius.tile, 13f)
    val flies by remember(flight, pick) { derivedStateOf { !flight.reduce && pick?.bounds?.containsKey(slot) == true } }
    val pullable = onPullDismiss != null && flies && !flight.homeward
    val dismiss by rememberUpdatedState(onPullDismiss)
    val reopen by rememberUpdatedState(onReopen)
    val connection = remember(flight) {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                // Finger back up while the page is pulled: the pull gives way before the page scrolls.
                if (source != NestedScrollSource.UserInput || flight.pull.y <= 0f || available.y >= 0f) return Offset.Zero
                return Offset(0f, flight.pullDown(available.y))
            }
            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                // What the page could not scroll (already at its top) pulls the page down.
                if (source != NestedScrollSource.UserInput || available.y <= 0f) return Offset.Zero
                return Offset(0f, flight.pullDown(available.y))
            }
            override suspend fun onPreFling(available: Velocity): Velocity {
                if (flight.pull.y <= 0f) return Velocity.Zero
                if (flight.pull.y > flight.home.height * pullCloseShare || available.y > pullCloseVelocity) dismiss?.invoke()
                else flight.letGo()
                return available
            }
        }
    }
    Box(modifier.onGloballyPositioned { flight.home = it.boundsInRoot() }.then(if (pullable) Modifier.nestedScroll(connection) else Modifier)) {
    // The page below dims while the card flies out of it (iOS: the grid goes dark behind the zoom).
    if (flies) Box(Modifier.fillMaxSize().graphicsLayer { alpha = flight.progress * dimBehind }.background(SwiftlyTokens.Colors.baseBlack.color))
    // **One geometry, like the system zoom**: the card is one rect that goes straight from the tile's frame to the page's frame
    // (every edge interpolated by the same growth), with the pull on top. Everything else follows from that rect: the page is
    // scaled to cover it (aspect fill: the larger of the two scales, both growing with the card, so the scale never jumps), the
    // tile's picture stands whole in it and fades out early, the clip is the rect itself. Before that change, width and aspect
    // were interpolated apart and the page swapped between width and height scaling: the card's height went up, down and up
    // again in the first frames and the picture shrank and grew with it (it looked jerky back and forth).
    fun radius(w: Float, h: Float, density: Float): Float =
        maxOf(lerp(corner * density, 0f, flight.grow.value), pullCornerDp * density * minOf(1f, flight.pulled(w, h) * 8f))
    val fliesNow = { flies && !flight.home.isEmpty }
    Box(
        Modifier.fillMaxSize().graphicsLayer {
            // Without a known tile (or under Reduce Motion) the page only fades.
            if (!fliesNow()) { alpha = flight.progress; return@graphicsLayer }
            clip = true
            shape = CardClip(flight.card(tile(), size.width, size.height), radius(size.width, size.height, density))
        },
    ) {
        // The head's stand-in is the tile's bare picture; the card in flight keeps the whole tile.
        val stand = pick?.pictures?.get(slot) ?: snapshot
        val picture: (DrawScope.() -> Unit)? = stand?.let { l -> {
            // Only where the head's shape is near the picture's: a portrait poster is never cropped into a landscape head.
            if (l.size.height > 0 && size.width / size.height <= standInAspectLimit * l.size.width / l.size.height) drawFilling(l, size)
        } }
        // The page, scaled to cover the card: centred across it, from its top (as the system zoom places it).
        Box(Modifier.fillMaxSize().graphicsLayer {
            if (!fliesNow()) return@graphicsLayer
            val c = flight.card(tile(), size.width, size.height)
            val sc = maxOf(c.width / size.width, c.height / size.height)
            transformOrigin = TransformOrigin(0f, 0f)
            scaleX = sc
            scaleY = sc
            translationX = c.left + (c.width - size.width * sc) / 2f
            translationY = c.top
        }) {
            CompositionLocalProvider(LocalSwiftlyZoomPicture provides picture) { content() }
        }
        // Over it: the tile's picture, whole, fading out as the card leaves the tile (and in as it comes home).
        if (flies && snapshot != null) Canvas(Modifier.fillMaxSize().graphicsLayer { alpha = posterShare(flight.grow.value) }) {
            if (posterShare(flight.grow.value) > 0f) {
                val card = flight.card(tile(), size.width, size.height)
                if (bar) drawAcross(snapshot, card) else drawPoster(snapshot, card)
            }
        }
        // **The card flying home takes the touches it covers** (iOS `ClosingShield`): none reaches the page that is leaving, and a tap
        // on the tile it flies into opens the page again. The layer above is cut to the card, so beside it the page below is free.
        if (flight.homeward) Box(Modifier.fillMaxSize().pointerInput(flight) {
            detectTapGestures { at -> if (tile()?.contains(at + flight.home.topLeft) == true) reopen() }
        })
    }
    }
}

/** The card's frame [card] (layer coordinates) with corners of [radius] px: the flying page is cut to it. */
private class CardClip(private val card: Rect, private val radius: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
        Outline.Rounded(RoundRect(card, CornerRadius(radius)))
}
