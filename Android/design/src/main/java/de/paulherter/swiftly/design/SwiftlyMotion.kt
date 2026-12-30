// Twin of SwiftlyMotion.swift: every motion of the parts comes from one role, as a spring with the SwiftUI values.
package de.paulherter.swiftly.design

import androidx.compose.animation.Animatable as ColorAnimatable
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.key
import androidx.compose.ui.MotionDurationScale
import kotlinx.coroutines.withContext
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

object SwiftlyMotion {
    /**
     * How close a scale must be before its spring counts as arrived. Compose ends a spring at a distance of 0.01 when nothing else is
     * said: a third of a press (0.97 to 1), and more than a whole section switch (0.995 to 1), which would then jump.
     */
    const val ScaleThreshold = 0.0002f

    /** **The support page and its hint** (twin of `SwiftlyMotion.Support`). Springs carry the SwiftUI response and damping. */
    object Support {
        /** The look wheel settling on an icon, also from a throw (stiffness 190, damping 25). */
        val wheel = MotionToken(0.456f, 0.907f)
        /** The wheel's icons spreading from one pile when the page opens. */
        val spread = MotionToken(0.56f, 1f)
        /** The hint's five icons rising out of the card's edge. */
        fun <T> deal(): FiniteAnimationSpec<T> = easeOut(0.42f)
        /** Words and buttons of the thank-you page rising under the ticket (the ticket itself runs on `SwiftlyTicketTime`). */
        fun <T> ticketWords(): FiniteAnimationSpec<T> = tween(600, easing = CubicBezierEasing(0.165f, 0.84f, 0.44f, 1f))
        /** The page's light taking the ticket's next colour. */
        fun <T> ticketGlow(wait: Int): FiniteAnimationSpec<T> = tween(300, wait, CubicBezierEasing(0.42f, 0f, 0.58f, 1f))
        /** The offer making room for the thank-you page. */
        fun <T> turn(): FiniteAnimationSpec<T> = easeOut(0.24f)
        /** How long the pile stands before it opens (a card has to be seen first), and the wheel's under an arriving sheet. */
        const val dealWait = 240L
        const val spreadWait = 160L
    }

    enum class Role {
        Instant, Quick, Toggle, Press, Select, Leap, Standard, Section, Emphasized, EmphasizedLand, Sheet, Pop, Menu, PressPop,
        /** TV: focus moving (lift, scale, focus white). Seen tens of times a minute, so short and without overshoot (`motion.tv-focus`). */
        Focus,
    }

    fun token(role: Role): MotionToken = with(SwiftlyTokens.Motion) {
        when (role) {
            Role.Instant -> instant
            Role.Quick -> quick
            Role.Toggle -> toggle
            Role.Press -> press
            Role.Select -> select
            Role.Leap -> leap
            Role.Standard -> standard
            Role.Section -> section
            Role.Emphasized -> emphasized
            Role.EmphasizedLand -> emphasizedLand
            Role.Sheet -> sheet
            Role.Pop -> spring
            Role.Menu -> menu
            Role.PressPop -> pressPop
            Role.Focus -> tvFocus
        }
    }

    /** The reduced-motion fade: ease-out over `motion.reduced` (SwiftlyPending.curveEaseOut). */
    fun <T> reducedFade(): FiniteAnimationSpec<T> = tween((SwiftlyTokens.Motion.reduced.response * 1000).toInt(), easing = CubicBezierEasing(0.23f, 1f, 0.32f, 1f))

    /** An ease-out of a length a part's metric names (the gift's ring): the twin of `SwiftlyMotion.easeOut(_:)`. */
    fun <T> easeOut(seconds: Float): FiniteAnimationSpec<T> = tween((seconds * 1000).toInt(), easing = CubicBezierEasing(0.23f, 1f, 0.32f, 1f))

    /** The reduced fade of one role: its own `reduced` length where the token names one (`motion.tv-focus` 0.1 s), else [reducedFade]. */
    fun <T> reducedFade(role: Role): FiniteAnimationSpec<T> {
        val seconds = if (role == Role.Focus) SwiftlyLook.Motion.tvFocus.reduced?.response else null
        return if (seconds == null) reducedFade() else tween((seconds * 1000).toInt(), easing = CubicBezierEasing(0.23f, 1f, 0.32f, 1f))
    }

    /** A bar that follows a value: a linear glide of the standard role's length, so it never brakes on an update. */
    fun <T> glide(): FiniteAnimationSpec<T> = tween((SwiftlyTokens.Motion.standard.response * 1000).toInt(), easing = LinearEasing)

    fun <T> spec(role: Role, exit: Boolean = false, reduceMotion: Boolean = false, visibilityThreshold: T? = null): FiniteAnimationSpec<T> =
        if (reduceMotion) reducedFade(role) else token(role).spec(exit, visibilityThreshold)
}

/** Reduce Motion: on Android the system "Remove animations" (animator duration scale 0) setting; it follows a change while the app is open. */
val LocalReduceMotion = staticCompositionLocalOf { false }

@Composable
@ReadOnlyComposable
fun <T> motion(role: SwiftlyMotion.Role, exit: Boolean = false): FiniteAnimationSpec<T> = SwiftlyMotion.spec(role, exit, LocalReduceMotion.current)

/**
 * True while a layer or sheet is fading out: the focus look of the controls in it (white pill, lift) stays as it was until the fade has
 * taken them away. Focus has already moved to the button that opened it, and without the hold the pill went out in one frame
 * (measured, Reduce Motion and normal motion alike) while its list was still fully there.
 */
val LocalFocusHold = androidx.compose.runtime.compositionLocalOf { false }

/** Runs with the duration scale 1: the system's "Remove animations" sets it to 0, which turns every tween into a jump. */
object FullDuration : MotionDurationScale { override val scaleFactor = 1f }

/**
 * An alpha that follows [target] with [spec]. With Reduce Motion on, the system has set every animator duration to 0 and a plain
 * `animateFloatAsState` would cut at once; the one reduced crossfade (`SwiftlyMotion.reducedFade`, `Motion.orFade`) is the only motion
 * that must still be seen, so it runs at full duration scale.
 */
@Composable
fun animateAlphaAsState(target: Float, spec: FiniteAnimationSpec<Float>, reduce: Boolean, label: String): State<Float> {
    if (!reduce) return animateFloatAsState(target, spec, label = label)
    val value = remember { Animatable(target) }
    LaunchedEffect(target) { withContext(FullDuration) { value.animateTo(target, spec) } }
    return value.asState()
}

/** A colour that follows [target] with [spec]; under Reduce Motion the reduced fade is really seen, as in [animateAlphaAsState]. */
@Composable
internal fun animateToneAsState(target: Color, spec: FiniteAnimationSpec<Color>, label: String): State<Color> {
    if (!LocalReduceMotion.current) return animateColorAsState(target, spec, label = label)
    val value = remember { ColorAnimatable(target) }
    LaunchedEffect(target) { withContext(FullDuration) { value.animateTo(target, spec) } }
    return value.asState()
}

/** True in the composition in which a press ends: what changes then runs out with `Role.Press`, whatever its own role is. */
@Composable
internal fun justReleased(pressed: Boolean): Boolean {
    var before by remember { mutableStateOf(pressed) }
    LaunchedEffect(pressed) { before = pressed }
    return before && !pressed
}

/**
 * **A full-screen layer under Reduce Motion** (the plain `AnimatedVisibility` / `AnimatedContent` take the system's zero duration
 * scale and cut, 1 frame in, 1 frame out): it crossfades over [spec] at full duration scale, mounted while [visible] and while it fades.
 *
 * - [instantIn]: arrives at once, for a layer that takes the place of a sheet which fades out on top of it (the sheet's fade is the
 *   one visible motion, two fades at once would let the picture show through in between).
 * - [holdMs]: an exiting layer first stays fully opaque for this long, then fades; for a sheet that arrives on top of it
 *   (the layer is the card that stays up, the sheet crossfades over it, as on tvOS, where only the content changes).
 * - [standsAtOnce]: what is there in the very first composition stands at once, as in `AnimatedVisibility`; only a change fades.
 */
@Composable
fun SwiftlyFadeLayer(
    visible: Boolean,
    modifier: Modifier = Modifier,
    spec: FiniteAnimationSpec<Float> = SwiftlyMotion.reducedFade(),
    instantIn: Boolean = false,
    holdMs: Long = 0,
    standsAtOnce: Boolean = false,
    content: @Composable () -> Unit,
) {
    val alpha = remember { Animatable(if (standsAtOnce && visible) 1f else 0f) }
    LaunchedEffect(visible) {
        withContext(FullDuration) {
            if (visible) { if (instantIn) alpha.snapTo(1f) else alpha.animateTo(1f, spec) }
            else { if (holdMs > 0) delay(holdMs); alpha.animateTo(0f, spec) }
        }
    }
    if (visible || alpha.value > 0f) Box(modifier.graphicsLayer { this.alpha = if (instantIn && visible) 1f else alpha.value }) { content() }
}

/**
 * Content that comes and goes with a movement of its own ([enter], [exit]). Under Reduce Motion the movement is the one reduced fade
 * instead, and it is really seen: `AnimatedVisibility` takes its duration scale from the system, which has set it to 0.
 */
@Composable
fun SwiftlyVisibility(
    visible: Boolean, modifier: Modifier = Modifier, enter: EnterTransition, exit: ExitTransition, content: @Composable () -> Unit,
) {
    if (LocalReduceMotion.current) SwiftlyFadeLayer(visible, modifier, standsAtOnce = true, content = content)
    else AnimatedVisibility(visible, modifier, enter, exit) { content() }
}

/** How far a row's focus surface and shadow may reach past the sides of a fold, and its shadow past top and bottom (dp). */
private const val foldOverhang = 24f
private const val foldShadow = 4f

/**
 * A fold that opens under its row or button (iOS `withAnimation(Theme.reveal)` around an `if`): the content stands in its place and
 * fades in while the room for it grows downwards, and the same back. The one fold of phone, tablet and TV.
 *
 * Compose's own clip of a growing size stays on for good and would cut what reaches past the content's sides (the white focus surface
 * and the shadow of a TV row). So it is off, and the fold clips by itself: at the room it has below, with [foldOverhang] at the sides.
 */
@Composable
fun SwiftlyFold(open: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) = SwiftlyVisibility(
    open,
    modifier.drawWithContent {
        val side = foldOverhang.dp.toPx(); val edge = foldShadow.dp.toPx()
        clipRect(-side, -edge, size.width + side, size.height + edge) { this@drawWithContent.drawContent() }
    },
    enter = fadeIn(SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)) +
        expandVertically(SwiftlyMotion.spec(SwiftlyMotion.Role.Standard), expandFrom = Alignment.Top, clip = false),
    exit = fadeOut(SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)) +
        shrinkVertically(SwiftlyMotion.spec(SwiftlyMotion.Role.Standard), shrinkTowards = Alignment.Top, clip = false),
    content = content,
)

/** Runs [block] so that a reduced fade in it is really seen (see [animateAlphaAsState]); without Reduce Motion it just runs. */
suspend fun withReducedFadeSeen(reduce: Boolean, block: suspend () -> Unit) {
    if (reduce) withContext(FullDuration) { block() } else block()
}

/**
 * A crossfade of the content for [target] (iOS `.id(x).transition(.opacity)`): the leaving content fades out as the new fades in.
 * Compose's own `Crossfade` cuts under Reduce Motion (the system's zero duration scale), so there it is the one reduced fade at full scale.
 */
@Composable
fun <T> SwiftlyCrossfade(
    target: T, modifier: Modifier = Modifier, label: String = "crossfade", role: SwiftlyMotion.Role = SwiftlyMotion.Role.Select,
    /** The curve of a place that has one of its own; `null` is the role's. */ curve: FiniteAnimationSpec<Float>? = null,
    content: @Composable (T) -> Unit,
) {
    if (!LocalReduceMotion.current) { androidx.compose.animation.Crossfade(target, modifier, animationSpec = curve ?: motion<Float>(role), label = label, content = content); return }
    var shown by remember { mutableStateOf(listOf(target)) }
    val alpha = remember { Animatable(1f) }
    LaunchedEffect(target) {
        if (shown.last() == target) return@LaunchedEffect
        shown = listOf(shown.last(), target)
        alpha.snapTo(0f)
        withContext(FullDuration) { alpha.animateTo(1f, SwiftlyMotion.reducedFade()) }
        shown = listOf(target)
    }
    Box(modifier) {
        shown.forEachIndexed { i, t ->
            key(t) { Box(Modifier.graphicsLayer { this.alpha = if (shown.size < 2) 1f else if (i == 0) 1f - alpha.value else alpha.value }) { content(t) } }
        }
    }
}

/**
 * The place of the one mark behind or under the chosen entry (the thumb of the segments, the line of the page tabs), in pixels.
 * iOS draws it with `matchedGeometryEffect`: it stands right from the first frame and glides only when the choice changes.
 */
@Stable
internal class GlidingMark<ID> {
    private val start = Animatable(0f)
    private val width = Animatable(0f)
    private var placed by mutableStateOf(false)
    private var chosen: ID? = null
    private var gliding = false

    /** Start and width now. Before the first measuring has been taken over, the measured place itself. */
    fun now(target: Pair<Float, Float>): Pair<Float, Float> = if (placed) start.value to width.value else target

    suspend fun move(to: ID, target: Pair<Float, Float>, spec: FiniteAnimationSpec<Float>) {
        // Not a new choice: the row was laid out anew (rotation, a longer word). The mark goes along at once, unless it is on its way.
        if (!placed || (chosen == to && !gliding)) {
            start.snapTo(target.first)
            width.snapTo(target.second)
            placed = true
            chosen = to
            return
        }
        chosen = to
        gliding = true
        coroutineScope {
            launch { start.animateTo(target.first, spec) }
            launch { width.animateTo(target.second, spec) }
        }
        gliding = false
    }
}

/** The mark of a row whose entry [chosen] was measured at [target] (`null`: not measured yet). */
@Composable
internal fun <ID> rememberGlidingMark(chosen: ID, target: Pair<Float, Float>?, role: SwiftlyMotion.Role): GlidingMark<ID> {
    val mark = remember { GlidingMark<ID>() }
    val spec = motion<Float>(role)
    val reduce = LocalReduceMotion.current
    LaunchedEffect(chosen, target) {
        if (target == null) return@LaunchedEffect
        if (reduce) withContext(FullDuration) { mark.move(chosen, target, spec) } else mark.move(chosen, target, spec)
    }
    return mark
}
