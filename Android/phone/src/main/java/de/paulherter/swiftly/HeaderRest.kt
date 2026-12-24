package de.paulherter.swiftly

import androidx.compose.animation.core.animate
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyScrollPhysics

/**
 * **Where a page with a big title under its pinned way back may come to rest** (iOS `HeaderRest`).
 *
 * The big title travels up under the back button and the small one takes over after [Travel]. In between it stands half behind the
 * button, which is fine under a finger and wrong as a resting place. A short page made it permanent: with only 15 to scroll it could
 * never get past the button. All lengths in dp.
 */
object HeaderRest {
    /** The path after which the small title has fully taken over (`SwiftlyPageHeaderRules.compactOpacity`). */
    val Travel = SwiftlyTokens.Backdrop.headerCompactFrom + SwiftlyTokens.Backdrop.headerCompactSpan

    /** The resting offset for a scroll that would end at [target]: the title is either all there or all gone. */
    fun offset(target: Float, travel: Float = Travel): Float =
        if (target <= 0f || target >= travel) target else if (target < travel / 2) 0f else travel

    /**
     * The room to add below the content so a page that scrolls at all scrolls far enough to take the title away. [overflow] is how far
     * the page scrolls now, [added] (the room added so far) included. 0 for a page that fits, and for one that is long enough by itself.
     */
    fun room(overflow: Float, added: Float, travel: Float = Travel): Float {
        val own = overflow - added
        // Under one point is rounding, not a page that scrolls.
        return if (own < 1f || own >= travel) 0f else travel - own
    }
}

/** The room a stacked subpage asks its content to keep below itself ([HeaderRest.room]); a page with `rest` adds it to its bottom margin. */
val LocalHeaderRestRoom = compositionLocalOf { 0.dp }

/** How far this page scrolls in all, in px, or `null` while it does not say (not measured, or its end is not in view: then it is long). */
internal fun ScrollableState.overflowPx(): Int? = when (this) {
    is ScrollState -> maxValue.takeIf { it != Int.MAX_VALUE }
    is LazyListState -> layoutInfo.let { i ->
        val first = i.visibleItemsInfo.firstOrNull(); val last = i.visibleItemsInfo.lastOrNull()
        if (first == null || last == null || first.index != 0 || last.index != i.totalItemsCount - 1) null
        else last.offset + last.size - first.offset + i.beforeContentPadding + i.afterContentPadding - i.viewportSize.height
    }
    is LazyGridState -> layoutInfo.let { i ->
        val first = i.visibleItemsInfo.firstOrNull(); val last = i.visibleItemsInfo.lastOrNull()
        if (first == null || last == null || first.index != 0 || last.index != i.totalItemsCount - 1) null
        else i.visibleItemsInfo.maxOf { it.offset.y + it.size.height } - first.offset.y + i.beforeContentPadding + i.afterContentPadding - i.viewportSize.height
    }
    else -> null
}

/**
 * Leads a release that would leave the title half away on to the nearer end, at the speed the finger let go. Touch only: a mouse wheel
 * has no lift-off that could be led on. [offset] is the page's path in dp.
 */
internal class HeaderRestConnection(private val state: ScrollableState, private val density: Float, private val offset: () -> Float) : NestedScrollConnection {
    override suspend fun onPreFling(available: Velocity): Velocity {
        val at = offset()
        val end = at - SwiftlyScrollPhysics.runOut(available.y) / density
        // Beyond the top the page's own band brings it back.
        if (at <= 0f || HeaderRest.offset(end) == end) return Velocity.Zero
        settle(HeaderRest.offset(end) - at, -available.y)
        return available
    }

    /** What still came to rest in between: a fling that ran into the page's end. */
    override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
        val at = offset()
        if (HeaderRest.offset(at) != at) settle(HeaderRest.offset(at) - at, 0f)
        return Velocity.Zero
    }

    private suspend fun settle(way: Float, speed: Float) {
        state.scroll {
            var gone = 0f
            animate(0f, way * density, speed, SwiftlyScrollPhysics.bounce()) { value, _ -> gone += scrollBy(value - gone) }
        }
    }
}
