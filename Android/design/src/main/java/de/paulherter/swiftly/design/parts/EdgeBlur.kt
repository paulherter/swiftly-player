// Twin of Parts/EdgeBlur.swift: the soft veil under the status bar (page headers) and over the bottom edge (tab bar).
// iOS stacks 8 masked system blurs; Android draws one progressive blur (Haze) from the same token (radius at the edge,
// fading to none over the token height) and lays the same tone stops over it.
package de.paulherter.swiftly.design.parts

import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.animation.core.Easing
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.unit.dp
import kotlin.math.pow
import de.paulherter.swiftly.design.BlurToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyLook
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateAlphaAsState
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazeProgressive
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.hazeBlur

enum class SwiftlyEdge { Top, Bottom }
enum class SwiftlyEdgeMode { Phone, Large }

/**
 * The page's blur source. A page frame marks its scrolling content with `Modifier.hazeSource(state)` and provides the
 * state here; every veil, bar and glass in that frame blurs what lies under it. `null`: no blur, tone only (previews).
 */
val LocalSwiftlyHaze = compositionLocalOf<HazeState?> { null }

/**
 * The blur sources of the pages that are on screen, topmost last. A sheet or menu hangs at the app's root, outside every page's
 * source, so it blurs what the top page registered here (iOS blurs whatever lies behind the sheet).
 */
class SwiftlyHazeStack {
    private val items = androidx.compose.runtime.mutableStateListOf<HazeState>()
    val top: HazeState? get() = items.lastOrNull()
    internal fun push(state: HazeState) { items.add(state) }
    internal fun remove(state: HazeState) { items.remove(state) }
}

/** Provided by [SwiftlyMenuHost]; `null` without a host. */
val LocalSwiftlyHazeStack = androidx.compose.runtime.staticCompositionLocalOf<SwiftlyHazeStack?> { null }

/** A page frame calls this with the state it marks its content with, so sheets over the page can blur it. */
@Composable
fun SwiftlyRegisterPageHaze(haze: HazeState) {
    val stack = LocalSwiftlyHazeStack.current
    androidx.compose.runtime.DisposableEffect(stack, haze) {
        stack?.push(haze)
        onDispose { stack?.remove(haze) }
    }
}

/**
 * The veil a glass disc stands under (the header's back and share buttons, a sheet header's close button). iOS blurs the screen
 * as it is drawn, so a button under the header veil blurs content that the veil's tone has already darkened; Haze blurs the page
 * source without the veil, and bright content passing under the button glowed through its glass (round 6: the back button turned
 * pink over pink posters, the profile sheet's X got a white glare). The glass lays the veil's tone at its own height over its
 * blur. [strength]: the veil's strength (0…1, read in the draw phase); [edgePx]: where the veil's screen edge lies, in root px
 * (its top for [SwiftlyEdge.Top], its bottom for [SwiftlyEdge.Bottom]: the floating search field over the tab bar's veil).
 */
class SwiftlyGlassVeil(
    val strength: () -> Float, val edgePx: () -> Float = { 0f }, val mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone,
    val edge: SwiftlyEdge = SwiftlyEdge.Top,
)

val LocalSwiftlyGlassVeil = compositionLocalOf<SwiftlyGlassVeil?> { null }

object SwiftlyEdgeFade {
    /** A veil's visible tone at [t] (0 = edge, 1 = clear) for [strength]: the stops of [toneBrush] and the top veil's fade-in. */
    fun toneAt(edge: SwiftlyEdge, t: Float, strength: Float, mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone): Float {
        val stops = token(edge, mode).tone.map { it.at to (if (edge == SwiftlyEdge.Top && it.at <= 0.26f) 1f else it.alpha) }
        if (stops.isEmpty()) return 0f
        val x = t.coerceIn(0f, 1f)
        val tone = when {
            x <= stops.first().first -> stops.first().second
            x >= stops.last().first -> stops.last().second
            else -> stops.zipWithNext().first { x >= it.first.first && x <= it.second.first }.let { (a, b) ->
                val f = if (b.first > a.first) (x - a.first) / (b.first - a.first) else 0f
                a.second + (b.second - a.second) * f
            }
        }
        return if (edge == SwiftlyEdge.Top) tone * (strength * 3f).coerceIn(0f, 1f) else tone
    }

    /**
     * The light the iOS material leaves over a dark page (systemUltraThinMaterialDark carries a light layer; the tone's stops are
     * lightened under it, so over bright content the sum is the design's darkness). Measured on the iPhone simulator, the empty
     * band of the veil over the page ground (10 of 255): 12 at the top edge, 11 at the bottom edge, flat from the edge to about
     * half the height, gone by 0.6. Android has no material; this sheen is laid over the tone instead, per edge, so the band
     * lands on the same levels (the Android pass lifts the band about 1.2 times the sheen level; the bottom band needs none).
     */
    fun materialSheen(edge: SwiftlyEdge): Brush {
        val c = if (edge == SwiftlyEdge.Top) sheenTop else sheenBottom
        val stops = arrayOf(0f to c, 0.45f to c, 0.62f to SwiftlyTokens.Colors.baseWhite.color.copy(alpha = 0f), 1f to SwiftlyTokens.Colors.baseWhite.color.copy(alpha = 0f))
        return Brush.verticalGradient(*(if (edge == SwiftlyEdge.Top) stops else stops.map { (1f - it.first) to it.second }.reversed().toTypedArray()))
    }
    private val sheenTop = SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyTokens.State.edgeSheenTop)
    private val sheenBottom = SwiftlyTokens.Colors.baseWhite.color.copy(alpha = 0f)

    fun token(edge: SwiftlyEdge, mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone): BlurToken = when {
        edge == SwiftlyEdge.Top && mode == SwiftlyEdgeMode.Phone -> SwiftlyTokens.Blur.barTop
        edge == SwiftlyEdge.Top -> SwiftlyTokens.Blur.headFadeLarge
        else -> SwiftlyTokens.Blur.barBottom
    }

    /** The reference iPhone's status bar and the extra reach of the phone's top veil (see `SwiftlyEdgeBlur`). */
    val referenceStatusBar: Dp get() = IphoneStatusBar
    val extraReach: Dp get() = VeilExtraReach

    /**
     * The page reach ([LocalSwiftlyTopVeilReach]) of a page that keeps [ownBar] of room above its title row (a wide window's search row):
     * the veil then runs as far under system bar and own room together as it does under the reference phone's bar, and over the
     * header's own [rows]. `SwiftlyEdgeBlur` already shortens the veil by a short status bar; that share is taken back here.
     */
    fun ownBarReach(statusBar: Dp, ownBar: Dp, rows: Dp = Dp.Zero): Dp =
        statusBar + ownBar - IphoneStatusBar - (statusBar + VeilExtraReach - IphoneStatusBar).coerceAtMost(Dp.Zero) + rows

    fun height(edge: SwiftlyEdge, mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone): Dp = token(edge, mode).height.dp

    /** The tone stops, from the screen edge (0) to clear (1), as a vertical brush running top to bottom. */
    fun toneBrush(edge: SwiftlyEdge, tone: Color, mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone, strength: Float = 1f): Brush {
        // Differs from iOS: the stacked system blurs there darken the status bar band on their own, so nothing ever shows through;
        // here the blur adds no tone, so the first stops of the top veil (the status bar band) stand at full tone.
        val stops = token(edge, mode).tone.map { (it.at) to tone.copy(alpha = ((if (edge == SwiftlyEdge.Top && it.at <= 0.26f) 1f else it.alpha) * strength).coerceIn(0f, 1f)) }
        val ordered = if (edge == SwiftlyEdge.Top) stops else stops.map { (1f - it.first) to it.second }.reversed()
        return Brush.verticalGradient(*ordered.toTypedArray())
    }
}

/**
 * Haze's blur radius for an iOS sigma. On Android 13+ Haze draws a progressive blur with its own shader, which blurs with
 * sigma = radius / 2 (haze-utils ProgressiveBlurRenderEffect.kt, `sigma = max(radius / 2.0, 1.0)`); the token radius is the
 * iOS sigma of the top layer (iOS aims each layer at a measured sigma, `SwiftlyBlurCalibration`), and the stacked layers add
 * a few percent in quadrature. Measured in the Blur-Labor (step edge, GPU emulator): radius 32 gave 0.45-0.5x the iOS
 * sigma at every height; 68 (= 32 x 2.125) gives 0.95-1.0x for t 0.15-0.5.
 */
private const val HazeRadiusPerIosSigma = SwiftlyLook.Calibration.androidHazePerIosSigma

/**
 * How much further down the top veil runs on a page whose header carries more rows than the title (Live TV: chips, time rail,
 * status line), as `swiftlyTopVeilReach` on Apple. The whole ramp stretches, so the blur still has no edge.
 */
val LocalSwiftlyTopVeilReach = compositionLocalOf { Dp.Zero }

/** The status bar of the reference iPhone (17 Pro, 402 x 874 pt), which the top veil's height of 210 was drawn with. */
private val IphoneStatusBar = SwiftlyTokens.Size.iphoneStatusBar.dp
/**
 * Extra reach of the phone's top veil so its fade under the title matches the iPhone's. Measured on the Start page scrolled
 * (poster under "Home", transmission against the unveiled poster, from the status bar's bottom): with 10 dp the veil stood
 * 0.07-0.08 darker than the iPhone's at 60-110 dp below the status bar; 4 dp closes that to under 0.03.
 */
private val VeilExtraReach = SwiftlyTokens.Size.veilExtraReach.dp

/**
 * The blur radius along the veil, as iOS builds it (Parts/EdgeBlur.swift `layerBlur` + `layerMask`): layer k blurs
 * radius / 2^(n-1-k) and its mask ends at (n-k)/n of the height, so the radius halves every height/n from the edge.
 * A linear ramp (Haze's default) blurs far too much in the middle of the veil: headings passing under it got a soft halo,
 * where on iOS they stay sharp and only dim. [fromEdgeAtStart]: the screen edge is the gradient's start (top veil).
 */
private class FromEdgeDecay(private val token: BlurToken, private val fromEdgeAtStart: Boolean) : Easing {
    override fun transform(fraction: Float): Float {
        val fromEdge = if (fromEdgeAtStart) fraction else 1f - fraction
        val floor = 2f.pow(-token.layers.toFloat())
        val radiusShare = (2f.pow(-token.layers * fromEdge) - floor) / (1f - floor) // 1 at the edge, 0 at the clear end
        // Intensity runs start -> end along the gradient: at the edge it is the large end, so map the share onto "how far from start".
        return if (fromEdgeAtStart) 1f - radiusShare else radiusShare
    }
}

/**
 * The edge veil. [strength] follows the scroll for the top veil (0 at rest over a hero, 1 once content runs under it).
 * The bottom veil is the tab bar's ground: it hangs [SwiftlyTokens.Size.blurBarBottomDrop] below the bar's top.
 */
@Composable
fun SwiftlyEdgeBlur(
    edge: SwiftlyEdge,
    modifier: Modifier = Modifier,
    strength: Float = 1f,
    tone: Color = SwiftlyTokens.Colors.surfaceBase.color,
    mode: SwiftlyEdgeMode = SwiftlyEdgeMode.Phone,
    extraHeight: Dp = Dp.Zero,
    /** Shade and blur in step with [strength], for a veil that comes by time and not under a finger (iOS `SwiftlyTopVeil(together:)`). */
    together: Boolean = false,
) {
    val token = SwiftlyEdgeFade.token(edge, mode)
    // The TV's dp are half the tokens' points, and it has no status bar to make up for: the veil hangs from the edge at its full length.
    val tv = SwiftlyDevice.current == SwiftlyDevice.Tv
    val unit = if (tv) 0.5f else 1f
    val haze = LocalSwiftlyHaze.current
    // **A cold start draws no veil until the first content frame stands** ([SwiftlyVeilGate]), then it comes up once. Held it is not zero
    // but a hair, so the blur exists and draws once under the plain ground: its first use in a process is a hitch.
    val calm = LocalReduceMotion.current
    val arrival = animateAlphaAsState(if (SwiftlyVeilGate.open) 1f else SwiftlyPending.veilWarm,
        if (calm) SwiftlyMotion.reducedFade() else SwiftlyTokens.Motion.blurIn.spec(), calm, label = "veil")
    // **The phone's top veil hangs from the screen edge with the iPhone's status bar in it** (EdgeBlur.swift `top`:
    // `ignoresSafeArea`, height 210 from the edge; the reference iPhone 17 Pro has a 62 pt status bar). Android's status bar is
    // shorter, so the header and the content start higher while the veil still ran 210 down: the fade reached about 40 dp deeper
    // under the title (round 6, cell 2: "Next episode" ~100 dp under the title still grey, white on the iPhone). The ramp ends the
    // same distance below the status bar as on the iPhone; a veil that does not start at the screen top (a sheet's header) keeps it.
    // Round 7, cell 2 (a1z1-120, 50 dp status bar): anchored at the status bar alone, a poster scrolled under "Home" kept 2-3 levels
    // more light than on the iPhone at every distance below the title (20-60 dp: 31/36/44/54 against 28/34/41/51). 10 dp more
    // reach brings it to the iPhone's within a level or two (29/33/40/48), measured on the emulator against sheet 02.
    val statusTop = androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    var atScreenTop by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(true) }
    val reach = if (edge == SwiftlyEdge.Top && mode == SwiftlyEdgeMode.Phone && atScreenTop && !tv) (statusTop + VeilExtraReach - IphoneStatusBar).coerceAtMost(Dp.Zero) else Dp.Zero
    val pageReach = if (edge == SwiftlyEdge.Top) LocalSwiftlyTopVeilReach.current else Dp.Zero
    val height = (token.height * unit).dp + extraHeight + pageReach + reach
    var m = modifier.fillMaxWidth().height(height)
    if (edge == SwiftlyEdge.Top) m = m.onGloballyPositioned { atScreenTop = it.positionInRoot().y < 1f }
    if (haze != null && strength > 0f) {
        val s = strength
        val here = arrival.value
        m = m.hazeBlur(
            input = HazeInput.Sources(haze),
            style = HazeBlurStyle {
                blurRadius((token.radius * unit).dp * HazeRadiusPerIosSigma)
                colorEffects(emptyList())
                progressive(
                    if (edge == SwiftlyEdge.Top) HazeProgressive.verticalGradient(easing = FromEdgeDecay(token, fromEdgeAtStart = true), startIntensity = (if (together) s else s * s) * here, endIntensity = 0f)
                    else HazeProgressive.verticalGradient(easing = FromEdgeDecay(token, fromEdgeAtStart = false), startIntensity = 0f, endIntensity = here),
                )
            },
        )
    }
    Box(m) {
        Box(
            Modifier.matchParentSize()
                .graphicsLayer { alpha = (if (edge != SwiftlyEdge.Top) 1f else if (together) strength else (strength * 3f).coerceAtMost(1f)) * arrival.value }
                .background(SwiftlyEdgeFade.toneBrush(edge, tone, mode))
                .background(SwiftlyEdgeFade.materialSheen(edge)),
        )
    }
}

/** The bottom veil placed as the tab bar's ground: the fade hangs out above the bar, the opaque part runs off the edge. */
@Composable
fun SwiftlyBottomVeil(modifier: Modifier = Modifier, tone: Color = SwiftlyTokens.Colors.surfaceBase.color) {
    SwiftlyEdgeBlur(SwiftlyEdge.Bottom, modifier.offset(y = SwiftlyTokens.Size.blurBarBottomDrop.dp), tone = tone)
}
