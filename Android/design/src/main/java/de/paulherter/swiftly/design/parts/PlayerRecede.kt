// Twin of Parts/PlayerRecede.swift: the page content recedes (scale + dim) while the big player opens; header, glow and bar stand
// still. Same three steps as on iOS: the presenter calls `SwiftlyPlayerPresentation.shared.setOpen(...)`, the app root wraps its
// content in `SwiftlyPlayerPresentationRoot`, each content container (a page's scroll area, never header/glow/bar) calls
// `Modifier.swiftlyRecedesForPlayer()`.
//
// iOS -> Android: SwiftUI animates `progress` inside `withAnimation`; here `setOpen` only sets the target and the root animates
// it (on the sheet spring, the short fade with Reduce Motion), so the presenter needs no coroutine scope. The player is an
// activity of its own: `playerOpens` right before it starts, `playerLeaves` when it starts to close (or shrinks into the small
// window). The page's clock stands while the player covers it, so the way back runs from its first frame on screen.
// The environment value becomes a composition local that holds a `State<Float>`: the scale and dim are read in the layer block,
// so every frame redraws the layer and recomposes nothing. The debug log (`SwiftlyRecedeLog`) is iOS test tooling and not ported.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.State
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.graphics.graphicsLayer
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.animateAlphaAsState

/** The pure mapping from presentation progress (0 = closed, 1 = open) to the content's scale and opacity. */
object SwiftlyPlayerRecede {
    /** The content's scale with the player fully open. */
    const val openScale = 0.94f // PlayerRecede.swift:24
    /** The content's opacity with the player fully open. */
    const val openOpacity = 0.55f // PlayerRecede.swift:26

    private fun clamped(progress: Float): Float = progress.coerceIn(0f, 1f)

    /** Scale for a progress; 1 at rest. With Reduce Motion the content never scales. */
    fun scale(progress: Float, reduceMotion: Boolean): Float =
        if (reduceMotion) 1f else 1f - (1f - openScale) * clamped(progress)

    /** Opacity for a progress; 1 at rest (also with Reduce Motion: the dim is the cross-fade that stays). */
    fun opacity(progress: Float): Float = 1f - (1f - openOpacity) * clamped(progress)

    /** The spring the progress moves on: the sheet role (the player opens like a sheet), the short fade with Reduce Motion. */
    fun <T> animation(reduceMotion: Boolean): FiniteAnimationSpec<T> = SwiftlyMotion.spec(SwiftlyMotion.Role.Sheet, reduceMotion = reduceMotion)
}

/** **Whether the big player is up**, as one value. Set by whoever presents the player; animated by [SwiftlyPlayerPresentationRoot]. */
@Stable
class SwiftlyPlayerPresentation private constructor() {
    /** 1 = the player is open or opening, 0 = closed or closing. */
    var target by mutableFloatStateOf(0f)
        private set

    val isOpen: Boolean get() = target == 1f

    /** The player starts to open (`true`) or to close (`false`). */
    fun setOpen(open: Boolean) { target = if (open) 1f else 0f }

    companion object {
        val shared = SwiftlyPlayerPresentation()

        /** Right before the player's activity starts: the content behind steps back. */
        fun playerOpens() = shared.setOpen(true)

        /** The player starts to close or leaves the full screen: the content comes back. Calling it again changes nothing. */
        fun playerLeaves() = shared.setOpen(false)
    }
}

/** How far the big player is open (0..1), animated; the content containers recede by it. A page may provide its own state. */
val LocalSwiftlyPlayerPresentationProgress = compositionLocalOf<State<Float>> { mutableStateOf(0f) }

/** At the app root, once: animates [presentation] and hands the progress down to the content containers. */
@Composable
fun SwiftlyPlayerPresentationRoot(
    presentation: SwiftlyPlayerPresentation = SwiftlyPlayerPresentation.shared,
    content: @Composable () -> Unit,
) {
    val reduce = LocalReduceMotion.current
    val progress = animateAlphaAsState(presentation.target, SwiftlyPlayerRecede.animation(reduce), reduce, label = "playerRecede")
    CompositionLocalProvider(LocalSwiftlyPlayerPresentationProgress provides progress, content = content)
}

/**
 * On a page's content container only (its scroll area), never on the header, the glow or the bar: the content steps back while the
 * big player is open. Scales about the container's centre; transform and opacity only, laid out once.
 */
fun Modifier.swiftlyRecedesForPlayer(): Modifier = composed {
    val progress = LocalSwiftlyPlayerPresentationProgress.current
    val reduce = LocalReduceMotion.current
    graphicsLayer {
        val p = progress.value
        val s = SwiftlyPlayerRecede.scale(p, reduce)
        scaleX = s
        scaleY = s
        alpha = SwiftlyPlayerRecede.opacity(p)
    }
}
