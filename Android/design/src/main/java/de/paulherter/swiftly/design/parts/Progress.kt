// Twin of Parts/Progress.swift: one progress family, the thin bar (on a tile edge, free in a row, quiet on a grey row) and the
// player's time slider. "We change all progress bars like so" means one edit here.
//
// iOS -> Android: the slider's mask is a composable drawn with DstIn over the track (same idea as `.mask`); the touch drag
// decision (8 pt, mostly horizontal) is the same, written with `awaitEachGesture`; VoiceOver's adjustable action is TalkBack's
// `setProgress`; the pointer's hover preview works with a mouse (Chromebook, desktop). Remote mode keeps its drawing for TV.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import kotlin.math.abs

/** Values the progress family needs that no design token names yet. */
object SwiftlyProgressTheme {
    /** The section marks on the time slider are this wide. */
    const val notchWidth = 2f
    /** A touch drag is only taken over once it has moved this far; a mostly vertical one belongs to the system. */
    const val dragDecision = 8f
    /** The time slider jumps this share of the whole (at least [adjustMinStep] seconds) per TalkBack step. */
    const val adjustShare = 1.0 / 20
    const val adjustMinStep = 10.0
}

/** Where the bar stands. */
enum class SwiftlyProgressMode {
    /** Flush with the bottom edge of a tile: square ends, the picture's mask rounds the corners. */
    Tile,
    /** Free in a row (a request, a queue entry, a channel): a capsule on the light track. */
    Bar,
    /** In a grey row (a download): a capsule on the quiet track. */
    Row,
}

object SwiftlyProgressRules {
    fun clamped(share: Float): Float = if (share.isFinite()) share.coerceIn(0f, 1f) else 0f
    /** Four points; on the TV eight, or it is invisible from three metres. */
    fun height(mode: SwiftlyProgressMode, device: SwiftlyDevice): Float =
        SwiftlyTokens.Size.progressHeight * (if (device == SwiftlyDevice.Tv && mode != SwiftlyProgressMode.Row) 2 else 1)
    fun track(mode: SwiftlyProgressMode): Color =
        (if (mode == SwiftlyProgressMode.Row) SwiftlyTokens.Colors.trackQuiet else SwiftlyTokens.Colors.progressTrack).color
}

/**
 * Thin progress bar: the filled part runs from the leading edge in the accent, the rest is the track (the whole length: the
 * track is how long it is, the fill is how far you are). 0..1, clamped.
 */
@Composable
fun SwiftlyProgress(
    share: Float,
    modifier: Modifier = Modifier,
    mode: SwiftlyProgressMode = SwiftlyProgressMode.Bar,
    device: SwiftlyDevice = SwiftlyDevice.current,
) {
    val fill = SwiftlyTokens.Colors.accentSelection.color
    val track = SwiftlyProgressRules.track(mode)
    val shown = SwiftlyProgressRules.clamped(share)
    Canvas(modifier.fillMaxWidth().height(SwiftlyProgressRules.height(mode, device).dp).clearAndSetSemantics { }) {
        if (mode == SwiftlyProgressMode.Tile) {
            // Square ends; the picture's clip rounds the corners.
            drawRect(track)
            drawRect(fill, size = Size(size.width * shown, size.height))
        } else {
            val r = CornerRadius(size.height / 2)
            drawRoundRect(track, cornerRadius = r)
            if (shown > 0f) drawRoundRect(fill, size = Size(size.width * shown, size.height), cornerRadius = r)
        }
    }
}

// MARK: Time slider

/** What the slider tells the app that draws its shape (a capsule, or one piece per chapter). Lengths in points. */
class SwiftlyTimeSliderShape(
    val width: Float,
    /** The played share, 0..1, while dragging or at rest. */
    val share: Float,
    /** Held: the bar grows from 4 to 6 points (with chapters only the piece under the handle). */
    val raised: Boolean,
    /** The curve of the growth; `null` on the pointer, which switches the thickness and does not spring. */
    val animation: AnimationSpec<Float>?,
    /** The bar's thickness at rest and raised: 4 / 6 pt, on the remote 10 / 14 pt. */
    val thin: Float = SwiftlyTokens.Size.track,
    val thick: Float = SwiftlyTokens.Size.trackRaised,
    /** The gap between chapter pieces: as wide as a notch. */
    val gap: Float = SwiftlyProgressTheme.notchWidth,
)

/** Where the slider is used. */
enum class SwiftlyTimeSliderMode {
    /** Finger: a 44 pt hit area that may reach upward; a drag is only taken over when mostly horizontal, a tap jumps. */
    Touch,
    /** Pointer: the preview follows the pointer on hover, not only while dragging; the bar itself stays calm. */
    Pointer,
    /** Remote (TV): the app owns the input and says where the marker is; the slider only draws. */
    Remote,
}

/** What the app tells a remote slider: the target of an open marker, the buffered second, whether it holds focus. */
data class SwiftlyRemoteState(val marker: Double? = null, val buffered: Double? = null, val focused: Boolean = false)

/**
 * Seek bar of the player: 4 pt bar, 6 pt with a handle in the accent while held; the one place in the player where the accent
 * shows. Model-free: the position and the length go in; the app supplies the shape (chapters) as [mask], the snap to section
 * marks, the haptic and the preview above the pointer, and takes the seek out.
 *
 * @param notches section boundaries as a fraction (without those at the two edges).
 * @param snap raw seconds and the width in, the snapped seconds out (`null`: no mark is near).
 * @param hitTop how far the hit area reaches above the slider (never below: the gesture bar is there).
 */
@Composable
fun SwiftlyTimeSlider(
    position: Double,
    duration: Double,
    mode: SwiftlyTimeSliderMode,
    label: String,
    spokenValue: String,
    mask: @Composable (SwiftlyTimeSliderShape) -> Unit,
    onCommit: (Double) -> Unit,
    modifier: Modifier = Modifier,
    notches: List<Float> = emptyList(),
    height: Float = SwiftlyPartsTheme.minTarget,
    hitTop: Float = 0f,
    accent: Color? = null,
    snap: (Double, Float) -> Double? = { _, _ -> null },
    onSnap: () -> Unit = {},
    onActive: (Boolean) -> Unit = {},
    onScrub: (Double) -> Unit = {},
    remote: SwiftlyRemoteState = SwiftlyRemoteState(),
    preview: @Composable (Float) -> Unit = {},
) {
    val density = LocalDensity.current
    val reduce = LocalReduceMotion.current
    val isRemote = mode == SwiftlyTimeSliderMode.Remote
    var width by remember { mutableFloatStateOf(0f) }           // points
    var dragShare by remember { mutableStateOf<Float?>(null) }
    var hoverShare by remember { mutableStateOf<Float?>(null) }
    var snapped by remember { mutableStateOf<Double?>(null) }

    fun fraction(seconds: Double): Float = if (duration > 0) (seconds / duration).coerceIn(0.0, 1.0).toFloat() else 0f
    val thin = if (isRemote) SwiftlyTokens.TV.Size.trackTv else SwiftlyTokens.Size.track
    val thick = if (isRemote) SwiftlyTokens.TV.Size.trackRaisedTv
        else if (mode == SwiftlyTimeSliderMode.Touch) SwiftlyPending.trackTouched else SwiftlyTokens.Size.trackRaised
    val gripSize = if (isRemote) SwiftlyTokens.TV.Size.gripTv else SwiftlyTokens.Size.grip
    val notchSize = if (isRemote) SwiftlyProgressTheme.notchWidth * SwiftlyTokens.TV.factor else SwiftlyProgressTheme.notchWidth

    val restShare = fraction(position)
    val share = if (isRemote) remote.marker?.let(::fraction) ?: restShare else dragShare ?: restShare
    val held = if (isRemote) remote.marker != null else dragShare != null
    val lifted = held || (isRemote && remote.focused)
    val growth: AnimationSpec<Float>? = when (mode) {
        SwiftlyTimeSliderMode.Touch -> motion(SwiftlyMotion.Role.Toggle)
        SwiftlyTimeSliderMode.Remote -> motion(SwiftlyMotion.Role.Select)
        SwiftlyTimeSliderMode.Pointer -> null
    }
    val spec: AnimationSpec<Float> = growth ?: snap()
    val barHeight by animateFloatAsState(if (lifted) thick else thin, spec, label = "sliderBar")
    val handleScale by animateFloatAsState(if (isRemote && !held) 0.4f else 1f, spec, label = "sliderHandleScale")
    val handleAlpha by animateFloatAsState(if (mode != SwiftlyTimeSliderMode.Pointer && !held) 0f else 1f, spec, label = "sliderHandleAlpha")

    fun finish() {
        val target = (dragShare ?: restShare).toDouble() * duration
        snapped = null; dragShare = null; hoverShare = null
        onCommit(target); onActive(false)
    }
    fun set(xPoints: Float) {
        if (width <= 0f || duration <= 0) return
        val raw = (xPoints / width).coerceIn(0f, 1f).toDouble() * duration
        // Close enough to a section mark it stands exactly on it, with one tick on arriving.
        val notch = snap(raw, width)
        if (notch != null) {
            dragShare = (notch / duration).coerceIn(0.0, 1.0).toFloat()
            onScrub(notch)
            if (snapped != notch) { snapped = notch; onSnap() }
        } else {
            dragShare = (raw / duration).toFloat()
            onScrub(raw); snapped = null
        }
    }
    fun seek(seconds: Double) { onScrub(seconds); onCommit(seconds); onActive(false) }

    val track = SwiftlyTokens.Colors.playerTrack.color
    val quiet = SwiftlyTokens.Colors.trackQuiet.color
    val white = SwiftlyPartsTheme.buttonFill
    val bufferedOpacity = SwiftlyTokens.State.playerBufferedOpacity
    val stretchOpacity = SwiftlyTokens.State.playerStretchOpacity
    val hitHeight = height + if (mode == SwiftlyTimeSliderMode.Touch) hitTop else 0f

    Box(
        modifier
            .height(hitHeight.dp)
            .onSizeChanged { width = with(density) { it.width.toDp().value } }
            .semantics {
                contentDescription = label
                stateDescription = spokenValue
                if (!isRemote) {
                    progressBarRangeInfo = ProgressBarRangeInfo(restShare * duration.toFloat(), 0f..duration.toFloat().coerceAtLeast(0f))
                    setProgress { v -> seek(v.toDouble().coerceIn(0.0, duration)); true }
                }
            }
            // Touch and pointer input; the TV app owns the input.
            .then(if (isRemote) Modifier else Modifier.pointerInput(mode, duration, width, position) {
                val decision = with(density) { SwiftlyProgressTheme.dragDecision.dp.toPx() }
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    fun pt(x: Float) = with(density) { x.toDp().value }
                    var adopted: Boolean? = null
                    var origin = 0f
                    if (mode == SwiftlyTimeSliderMode.Pointer) { onActive(true); set(pt(down.position.x)) }
                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        val dx = change.position.x - down.position.x
                        val dy = change.position.y - down.position.y
                        if (change.changedToUp()) {
                            if (mode == SwiftlyTimeSliderMode.Touch && adopted == null) { onActive(true); set(pt(change.position.x)); finish() }
                            else if (mode == SwiftlyTimeSliderMode.Pointer || adopted == true) finish()
                            break
                        }
                        if (mode == SwiftlyTimeSliderMode.Touch) {
                            if (adopted == null) {
                                // Nothing happens until the finger has moved; mostly vertical belongs to the system.
                                if (maxOf(abs(dx), abs(dy)) < decision) continue
                                adopted = abs(dx) > abs(dy)
                                if (adopted == true) { origin = restShare * width; onActive(true) } else break
                            }
                            if (adopted == true) { change.consume(); set(origin + pt(dx)) }
                        } else {
                            change.consume(); set(pt(change.position.x))
                        }
                    }
                }
            })
            .then(if (mode != SwiftlyTimeSliderMode.Pointer) Modifier else Modifier.pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent()
                        if (dragShare != null) continue
                        val p = event.changes.first().position
                        when (event.type) {
                            PointerEventType.Move, PointerEventType.Enter ->
                                hoverShare = if (width > 0) (with(density) { p.x.toDp().value } / width).coerceIn(0f, 1f) else null
                            PointerEventType.Exit -> hoverShare = null
                            else -> Unit
                        }
                    }
                }
            }),
        contentAlignment = Alignment.BottomStart,
    ) {
        Box(Modifier.fillMaxWidth().height(height.dp), contentAlignment = Alignment.CenterStart) {
            // Track, bar and notches at full height, without shape; the corners, gaps and thickness come from the mask.
            Box(Modifier.fillMaxWidth().height(thick.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
                Canvas(Modifier.matchParentSize()) {
                    val w = size.width
                    drawRect(track)
                    if (isRemote && remote.focused) drawRect(quiet)
                    if (isRemote && remote.buffered != null) drawRect(white.copy(alpha = bufferedOpacity), size = Size(w * fraction(remote.buffered), size.height))
                    // At the thickness of the slider, not of the mask: otherwise the bar's end at rest would be a flat arc.
                    val bh = barHeight.dp.toPx()
                    val barW = w * (if (isRemote) minOf(restShare, share) else share)
                    drawRoundRect(white, topLeft = Offset(0f, (size.height - bh) / 2), size = Size(barW, bh), cornerRadius = CornerRadius(bh / 2))
                    // On the remote: the stretch between where the film is and where the marker points.
                    if (isRemote && held) {
                        val th = thick.dp.toPx()
                        drawRoundRect(white.copy(alpha = stretchOpacity), topLeft = Offset(w * minOf(share, restShare), (size.height - th) / 2),
                            size = Size(w * abs(share - restShare), th), cornerRadius = CornerRadius(th / 2))
                    }
                    // Real gaps, last, through everything above: the film shows in them, not a painted colour.
                    val nw = notchSize.dp.toPx()
                    notches.forEach { spot -> cutOut(Offset(w * spot - nw / 2, 0f), Size(nw, size.height)) }
                }
                Box(Modifier.matchParentSize().maskDstIn()) {
                    mask(SwiftlyTimeSliderShape(width, share, lifted, growth, thin, thick, notchSize))
                }
            }
            // Finger: no handle; the bar itself grows under the finger. Pointer while held, remote always.
            if (isRemote || (mode == SwiftlyTimeSliderMode.Pointer && held)) {
                val color = accent ?: SwiftlyTokens.Colors.accentSelection.color
                Canvas(Modifier.matchParentSize()) {
                    val g = gripSize.dp.toPx()
                    val cx = size.width * share
                    val c = Offset(cx, size.height / 2)
                    drawCircle(color.copy(alpha = color.alpha * handleAlpha), radius = g / 2 * handleScale, center = c)
                }
            }
        }
        val shown = dragShare ?: hoverShare
        if (shown != null && mode == SwiftlyTimeSliderMode.Pointer) Box(Modifier.align(Alignment.TopStart)) { preview(shown) }
    }
}

/** Takes away what was drawn here before; needs an offscreen layer around it ([swiftlyCuttable]), or it takes the picture behind too. */
private fun DrawScope.cutOut(topLeft: Offset, size: Size) = drawRect(Color.Black, topLeft, size, blendMode = BlendMode.Clear)

/** Around a bar that has gaps ([swiftlyGap]): the gaps open to what lies behind the bar. */
fun Modifier.swiftlyCuttable(): Modifier = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }

/** A gap as large as this element, through everything drawn before it inside [swiftlyCuttable]. */
fun Modifier.swiftlyGap(): Modifier = drawBehind { cutOut(Offset.Zero, size) }

/** Keeps only what the mask's own alpha covers of what was drawn before it in the same offscreen layer (SwiftUI `.mask`). */
private fun Modifier.maskDstIn(): Modifier = this.drawWithContent {
    drawIntoCanvas { canvas ->
        canvas.saveLayer(androidx.compose.ui.geometry.Rect(0f, 0f, size.width, size.height), Paint().apply { blendMode = BlendMode.DstIn })
        drawContent()
        canvas.restore()
    }
}
