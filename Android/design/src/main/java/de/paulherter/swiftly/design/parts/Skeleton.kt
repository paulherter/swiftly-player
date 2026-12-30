// Twin of Parts/Skeleton.swift: one loading family, the ring (spinner) and the placeholders in the shape of what is coming. A page
// never draws its own bars or ring. The breathing is one token (`motion.skeleton`, 1.4 s) and stands still under Reduce Motion
// (Android: "Remove animations") and in the gate runs ([LocalSwiftlyLoopsStopped]).
//
// iOS -> Android: the shared CADisplayLink ticker becomes one main-looper clock at 30 Hz that runs only while a placeholder is on
// screen; the spinner turns on the frame clock (full rate). SwiftUI `Text` labels are Strings.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.layout
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlin.math.PI
import kotlin.math.cos

/** Endless loops stand still (the gate runs set it, so two frames of one page can be compared). */
val LocalSwiftlyLoopsStopped = staticCompositionLocalOf { false }

/** When an endless loop may run, and where it stands at a moment in time (seconds). */
object SwiftlyLoop {
    /** A loop runs only while it is wanted, motion is not reduced and the gate switch is not set. */
    fun runs(active: Boolean, reduceMotion: Boolean, stopped: Boolean): Boolean = active && !reduceMotion && !stopped

    /** 0 at the start of a period, 1 at its middle, back to 0 at its end (ease in and out). */
    fun wave(time: Double, period: Double): Double = if (period > 0) 0.5 - 0.5 * cos(2 * PI * time / period) else 0.0

    /** 0 to 1 over each period with eased ends, then a jump back (a pass that starts again). */
    fun pass(time: Double, period: Double): Double {
        if (period <= 0) return 0.0
        val x = (time / period) % 1.0
        val phase = if (x < 0) x + 1 else x
        return 0.5 - 0.5 * cos(PI * phase)
    }

    /** 0 to 1 over each period, evenly (a turn). */
    fun turn(time: Double, period: Double): Double {
        if (period <= 0) return 0.0
        val x = (time / period) % 1.0
        return if (x < 0) x + 1 else x
    }
}

/** The one clock of all placeholders: runs only while at least one is on screen, at a calm rate (a 2.8 s breath needs no 120 Hz). */
internal object SwiftlyLoopTicker {
    private const val beatMillis = 33L
    private val handler = Handler(Looper.getMainLooper())
    private var users = 0
    var time by mutableDoubleStateOf(SystemClock.uptimeMillis() / 1000.0)
        private set

    private val beat = object : Runnable {
        override fun run() {
            if (users == 0) return
            time = SystemClock.uptimeMillis() / 1000.0
            handler.postDelayed(this, beatMillis)
        }
    }

    fun join() { users += 1; if (users == 1) handler.postDelayed(beat, beatMillis) }
    fun leave() { users = maxOf(0, users - 1); if (users == 0) handler.removeCallbacks(beat) }
}

/** What a placeholder draws from: whether its loop runs and the time. Every running placeholder reads the one shared ticker. */
@Composable
internal fun SwiftlyLoopFrame(active: Boolean, content: @Composable (loops: Boolean, time: Double) -> Unit) {
    val loops = SwiftlyLoop.runs(active, LocalReduceMotion.current, LocalSwiftlyLoopsStopped.current)
    if (loops) {
        DisposableEffect(Unit) { SwiftlyLoopTicker.join(); onDispose { SwiftlyLoopTicker.leave() } }
        content(true, SwiftlyLoopTicker.time)
    } else {
        content(false, 0.0)
    }
}

/** Breathes between [low] and full opacity while [active] (the slow breath of a placeholder or a "trying right now" symbol). */
@Composable
fun Modifier.swiftlyBreathing(active: Boolean = true, low: Float = SwiftlyPartsTheme.skeletonLow): Modifier {
    val loops = SwiftlyLoop.runs(active, LocalReduceMotion.current, LocalSwiftlyLoopsStopped.current)
    if (!loops) return this
    DisposableEffect(Unit) { SwiftlyLoopTicker.join(); onDispose { SwiftlyLoopTicker.leave() } }
    // The clock is read in the layer block: a tick redraws the layer, it does not recompose.
    return this.graphicsLayer {
        alpha = low + (1 - low) * SwiftlyLoop.wave(SwiftlyLoopTicker.time, SwiftlyTokens.Motion.skeleton.response.toDouble()).toFloat()
    }
}

// MARK: The ring

/** The loading ring: three quarters of a circle, turning (`motion.spin`). */
@Composable
fun SwiftlySpinner(
    modifier: Modifier = Modifier,
    color: Color = SwiftlyTokens.Colors.textPrimary.color,
    diameter: Float = SwiftlyPartsTheme.spinner,
) {
    val loops = SwiftlyLoop.runs(true, LocalReduceMotion.current, LocalSwiftlyLoopsStopped.current)
    var turn by remember { mutableDoubleStateOf(0.0) }
    LaunchedEffect(loops) {
        if (!loops) { turn = 0.0; return@LaunchedEffect }
        while (true) withFrameNanos { turn = SwiftlyLoop.turn(it / 1e9, SwiftlyTokens.Motion.spin.response.toDouble()) }
    }
    val line = SwiftlyPartsTheme.spinnerLine
    Canvas(modifier.size(diameter.dp).rotate((turn * 360).toFloat()).clearAndSetSemantics { }) {
        val w = line.dp.toPx()
        drawArc(color, startAngle = 0f, sweepAngle = 270f, useCenter = false, topLeft = Offset(w / 2, w / 2),
            size = Size(size.width - w, size.height - w), style = Stroke(w, cap = StrokeCap.Round))
    }
}

// MARK: One placeholder surface

/** A surface in the shape of what comes next. Hidden from speech: the page around it says "loading". */
@Composable
fun SwiftlySkeleton(
    modifier: Modifier = Modifier,
    corner: Float = SwiftlyTokens.Radius.tile,
    fill: Color = SwiftlyTokens.Colors.surfaceControl.color,
) {
    Box(
        modifier.swiftlyBreathing().clip(smoothRoundedShape(corner.dp)).background(fill).clearAndSetSemantics { },
    )
}

/**
 * A faint band of light that passes over placeholder bars, slowly and without a hard edge, drawn only where a bar already is
 * (SrcAtop on an offscreen layer = the SwiftUI `.mask(shapes)`). Reduce Motion: no movement.
 */
@Composable
internal fun Modifier.swiftlySkeletonLight(tint: Color): Modifier {
    val loops = SwiftlyLoop.runs(true, LocalReduceMotion.current, LocalSwiftlyLoopsStopped.current)
    if (loops) DisposableEffect(Unit) { SwiftlyLoopTicker.join(); onDispose { SwiftlyLoopTicker.leave() } }
    return this.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        val moved = if (loops) SwiftlyLoop.pass(SwiftlyLoopTicker.time, SwiftlyPartsTheme.lightPass.toDouble()).toFloat() else 0f
        val band = size.width * SwiftlyPartsTheme.lightWidth
        val start = -band
        val x = start + (size.width - start) * moved
        drawRect(
            Brush.horizontalGradient(listOf(Color.Transparent, tint, Color.Transparent), startX = x, endX = x + band),
            topLeft = Offset(x, 0f), size = Size(band, size.height), blendMode = BlendMode.SrcAtop,
        )
    }
}

// MARK: A bar in the shape of a text line

@Composable
fun SwiftlySkeletonBar(width: Float, height: Float, fill: Color = SwiftlyTokens.Colors.trackQuiet.color, modifier: Modifier = Modifier) {
    SwiftlySkeleton(modifier.width(width.dp).height(height.dp), SwiftlyCorner.coverMini, fill)
}

// MARK: Rows and grid

/** How a placeholder row looks: a plain bar (a card of the list), or the channel row (number gap, logo, three lines). */
enum class SwiftlySkeletonRowKind { Plain, Channel }

/** Rows in the shape of a list. [label] is what TalkBack says for the whole block. */
@Composable
fun SwiftlySkeletonRows(
    kind: SwiftlySkeletonRowKind,
    count: Int,
    label: String,
    modifier: Modifier = Modifier,
    rowHeight: Float = SwiftlyTokens.Size.guideRow,
    gap: Float = 0f,
    corner: Float = SwiftlyTokens.Radius.small,
    fill: Color = SwiftlyTokens.Colors.surfaceControl.color,
    edge: Float = SwiftlyTokens.Spacing.page,
) {
    Column(modifier.semantics(mergeDescendants = true) { contentDescription = label }, verticalArrangement = Arrangement.spacedBy(gap.dp)) {
        repeat(count) {
            when (kind) {
                SwiftlySkeletonRowKind.Plain -> SwiftlySkeleton(Modifier.fillMaxWidth().height(rowHeight.dp), corner, fill)
                SwiftlySkeletonRowKind.Channel -> Row(Modifier.fillMaxWidth().height(rowHeight.dp), verticalAlignment = Alignment.CenterVertically) {
                    Spacer(Modifier.width(SwiftlyPartsTheme.skeletonChannelLead.dp))
                    SwiftlySkeleton(Modifier.size(SwiftlyPartsTheme.skeletonLogo.width.dp, SwiftlyPartsTheme.skeletonLogo.height.dp), SwiftlyTokens.Radius.small, fill)
                    Column(
                        Modifier.padding(start = SwiftlyTokens.Spacing.md.dp, end = edge.dp),
                        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
                    ) {
                        SwiftlySkeleton(Modifier.size(SwiftlyPartsTheme.skeletonTitleWidth.dp, SwiftlyPartsTheme.skeletonTitleHeight.dp), SwiftlyPartsTheme.skeletonLineCorner, fill)
                        SwiftlySkeleton(Modifier.fillMaxWidth().height(SwiftlyTokens.Size.progressHeight.dp), SwiftlyPartsTheme.skeletonBarCorner, fill)
                        SwiftlySkeleton(Modifier.size(SwiftlyPartsTheme.skeletonSubWidth.dp, SwiftlyPartsTheme.skeletonSubHeight.dp), SwiftlyPartsTheme.skeletonLineCorner, fill)
                    }
                }
            }
        }
    }
}

/** Tile widths in minutes per row; fixed so the placeholder does not jump between frames. */
val SwiftlySkeletonGuidePattern: List<List<Int>> =
    listOf(listOf(45, 30, 60, 45), listOf(60, 25, 50, 60), listOf(30, 60, 30, 60), listOf(50, 45, 45, 40), listOf(60, 60, 40, 30), listOf(25, 55, 60, 45))

/** The programme guide before it exists: a ruler, a channel column and tiles whose widths are minutes. */
@Composable
fun SwiftlySkeletonGrid(
    label: String,
    modifier: Modifier = Modifier,
    rows: List<List<Int>> = SwiftlySkeletonGuidePattern,
    perMinute: Float = SwiftlyTokens.Size.guidePointsPerMinute,
    gap: Float = SwiftlyTokens.Spacing.guideGap,
    rowHeight: Float = SwiftlyTokens.Size.guideRow,
    ruler: Float = SwiftlyTokens.Size.guideRuler,
    column: Float = SwiftlyTokens.Size.guideChannelColumn,
    tileCorner: Float = SwiftlyCorner.control,
    fill: Color = SwiftlyTokens.Colors.surfaceControl.color,
) {
    // Wider and taller than the screen, clipped: it never pushes the page's frame apart.
    Box(modifier.clip(androidx.compose.ui.graphics.RectangleShape).semantics(mergeDescendants = true) { contentDescription = label }) {
        Column(
            Modifier.wrapContentSizeUnbounded(),
            verticalArrangement = Arrangement.spacedBy(gap.dp),
        ) {
            Spacer(Modifier.height(ruler.dp))
            rows.forEach { tiles ->
                Row(Modifier.height(rowHeight.dp), horizontalArrangement = Arrangement.spacedBy(gap.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.width(column.dp)) {
                        SwiftlySkeleton(
                            Modifier.padding(start = SwiftlyPartsTheme.skeletonGuideLead.dp)
                                .size(SwiftlyPartsTheme.skeletonGuideLogo.width.dp, SwiftlyPartsTheme.skeletonGuideLogo.height.dp),
                            SwiftlyTokens.Radius.small, fill,
                        )
                    }
                    tiles.forEach { minutes ->
                        SwiftlySkeleton(Modifier.size((minutes * perMinute - gap).dp, rowHeight.dp), tileCorner, fill)
                    }
                }
            }
        }
    }
}

/** Lets the grid be wider than its parent (the SwiftUI still scroll view); the parent's clip cuts it. */
private fun Modifier.wrapContentSizeUnbounded(): Modifier =
    this.then(Modifier.layout { m, c ->
        val p = m.measure(c.copy(minWidth = 0, maxWidth = androidx.compose.ui.unit.Constraints.Infinity, maxHeight = androidx.compose.ui.unit.Constraints.Infinity))
        layout(minOf(p.width, c.maxWidth), minOf(p.height, c.maxHeight)) { p.place(0, 0) }
    })

// MARK: A card (or a stack of cards) before it exists

/** The look of one card of the stack: sizes of the bars where the poster, the two lines and the pill will be. */
data class SwiftlySkeletonCardBars(
    val poster: Size,
    val lines: List<Size>,
    val pill: Size,
    /** Empty room at the trailing end (where the close button will be). */
    val tail: Float,
    val spacing: Float,
    val padding: PaddingValues,
)

/**
 * The card stack before it exists: the same tone, corners, peek and hairline as the real cards, quiet bars where the content
 * will be, a faint light over them. It is laid out by the real, invisible cards on top of it.
 */
@Composable
fun SwiftlySkeletonStack(
    count: Int, cardHeight: Float, shownBehind: Int, peek: Float, corner: Float, fill: Color, barFill: Color,
    depthTone: Color, hairline: Color, light: Color, bars: SwiftlySkeletonCardBars, modifier: Modifier = Modifier, shadow: Boolean = false,
) {
    val behind = maxOf(minOf(count - 1, shownBehind), 0)
    Box(modifier.clearAndSetSemantics { }, contentAlignment = Alignment.TopCenter) {
        (0..behind).reversed().forEach { depth ->
            val shape = smoothRoundedShape(corner.dp)
            val scale = 1f - SwiftlyPartsTheme.skeletonScaleStep * depth
            Box(
                Modifier.fillMaxWidth().height(cardHeight.dp)
                    .offset(y = (depth * peek).dp)
                    .graphicsLayer { scaleX = scale; scaleY = scale; transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0.5f, 1f) }
                    .then(
                        if (shadow && count > 1 && depth < shownBehind)
                            Modifier.shadow(SwiftlyTokens.Spacing.sm.dp, shape, ambientColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyPartsTheme.skeletonShadow), spotColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyPartsTheme.skeletonShadow))
                        else Modifier,
                    )
                    .clip(shape).background(fill)
                    .background(depthTone.times(SwiftlyPartsTheme.skeletonDepthStep * depth))
                    .then(if (depth > 0) Modifier.border(SwiftlyPartsTheme.tabHairline.dp, hairline, shape) else Modifier),
            ) {
                if (depth == 0) SkeletonCardBars(bars, barFill, light)
            }
        }
    }
}

@Composable
private fun SkeletonCardBars(bars: SwiftlySkeletonCardBars, barFill: Color, light: Color) {
    Row(
        Modifier.swiftlySkeletonLight(light).padding(bars.padding),
        horizontalArrangement = Arrangement.spacedBy(bars.spacing.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(bars.poster.width.dp, bars.poster.height.dp).clip(smoothRoundedShape(SwiftlyCorner.coverMini.dp)).background(barFill))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            bars.lines.forEach { Box(Modifier.size(it.width.dp, it.height.dp).clip(CircleShape).background(barFill)) }
        }
        Box(Modifier.size(bars.pill.width.dp, bars.pill.height.dp).clip(CircleShape).background(barFill))
        Spacer(Modifier.width(bars.tail.dp).height(SwiftlyTokens.Size.edgeLine.dp))
    }
}

// MARK: Posters: a tile, a grid and a home row before they exist

/**
 * A poster (or landscape still) with two text lines below it, all as placeholders. One part, two sizes: a given [width]
 * (desktop, touch: 2:3 poster, title bar, shorter second bar) or the TV metrics (`width = null`).
 */
@Composable
fun SwiftlySkeletonPoster(width: Float? = null, landscape: Boolean = false, modifier: Modifier = Modifier) {
    if (width != null) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            SwiftlySkeleton(Modifier.size(width.dp, (width * 1.5f).dp))
            SwiftlySkeleton(Modifier.size(width.dp, SwiftlyPartsTheme.skeletonTitleBar.dp), SwiftlyPartsTheme.skeletonPosterBarCorner)
            SwiftlySkeleton(Modifier.size(SwiftlyPartsTheme.skeletonSecondBar.dp, SwiftlyPartsTheme.skeletonSecondBarHeight.dp), SwiftlyPartsTheme.skeletonPosterBarCorner)
        }
    } else {
        val w = if (landscape) SwiftlyTokens.TV.Metrics.landW else SwiftlyTokens.TV.Metrics.posterW
        val h = if (landscape) SwiftlyTokens.TV.Metrics.landH else SwiftlyTokens.TV.Metrics.posterH
        val bar = SwiftlyTokens.TV.Radius.coverMini / 2
        Column(modifier.width(w.dp)) {
            SwiftlySkeleton(Modifier.size(w.dp, h.dp))
            SwiftlySkeleton(Modifier.padding(top = SwiftlyTokens.TV.Spacing.sm.dp).size((w * 0.8f).dp, SwiftlyTokens.Size.skeletonTvLineH.dp), bar)
            SwiftlySkeleton(Modifier.padding(top = SwiftlyTokens.TV.Spacing.guideCellGap.dp).size((w * 0.4f).dp, SwiftlyTokens.Size.skeletonTvSubH.dp), bar)
        }
    }
}

/** A grid of poster placeholders, as wide as the real one (TV: seven columns). */
@Composable
fun SwiftlySkeletonPosterGrid(modifier: Modifier = Modifier, columns: Int = 7, rails: Int = 2) {
    val count = maxOf(columns, 1)
    val loading = LocalSwiftlyPartLabels.current.loading
    Column(
        modifier.semantics(mergeDescendants = true) { contentDescription = loading },
        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.TV.Spacing.railGap.dp),
    ) {
        repeat(rails) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.TV.Metrics.tileGap.dp)) {
                repeat(count) { SwiftlySkeletonPoster() }
            }
        }
    }
}

/** A title bar and a row of poster placeholders, for the home page (TV). */
@Composable
fun SwiftlySkeletonPosterRail(modifier: Modifier = Modifier, landscape: Boolean = false) {
    val loading = LocalSwiftlyPartLabels.current.loading
    Column(
        modifier.semantics(mergeDescendants = true) { contentDescription = loading },
        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.TV.Spacing.sm.dp),
    ) {
        SwiftlySkeleton(Modifier.size(SwiftlyTokens.Size.skeletonTvBannerW.dp, SwiftlyTokens.Size.skeletonTvBannerH.dp), SwiftlyTokens.TV.Radius.coverMini / 2)
        Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.TV.Metrics.tileGap.dp)) {
            repeat(5) { SwiftlySkeletonPoster(landscape = landscape) }
        }
    }
}
