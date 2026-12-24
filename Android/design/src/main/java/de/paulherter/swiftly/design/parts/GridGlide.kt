// Twin of `withAnimation(Motion.select) { reader.scrollTo(id, anchor:) }` over a grid: a short glide to an item, in one role, however far
// away the item is. Compose's own `animateScrollToItem` runs a soft spring that takes longer the further it goes.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.lazy.grid.LazyGridState
import de.paulherter.swiftly.design.SwiftlyMotion
import kotlin.math.abs
import kotlin.math.sign

/** The way of a glide through a grid whose lines all have one height, apart from the grid so a test can read it. Lengths in px. */
object SwiftlyGridGlideRules {
    /** A glide shows at most this many screens: what lies further is left out, nobody sees it go by in a fifth of a second. */
    const val Screens = 2f

    /** From the line [from], scrolled by [scrolled] of it, to the line [to], which comes to rest [clear] above the top edge of the content. */
    fun way(from: Int, scrolled: Int, to: Int, clear: Int, pitch: Float): Float = (to - from) * pitch - scrolled + clear

    /** How many lines of [way] are left out at its start, in a view of [length]. */
    fun skipped(way: Float, pitch: Float, length: Float): Int {
        val over = abs(way) - Screens * length
        return if (over <= 0f || pitch <= 0f) 0 else (over / pitch).toInt() * sign(way).toInt()
    }
}

/**
 * Glides to the item at [index] in the role `Select`; It comes to rest [clear] px above the content's top edge
 * (into the grid's top padding), like the offset of `scrollToItem`. A finger on the grid, or the
 * next glide, takes over where it is. [reduce]: nothing travels, the item stands there at once.
 */
suspend fun LazyGridState.swiftlyGlideTo(index: Int, clear: Int, reduce: Boolean) {
    val seen = layoutInfo.visibleItemsInfo
    val first = seen.firstOrNull()
    if (reduce || first == null) { scrollToItem(index, clear); return }
    val columns = seen.count { it.row == first.row }.coerceAtLeast(1)
    val below = seen.firstOrNull { it.row > first.row }
    val pitch = (if (below != null) below.offset.y - first.offset.y else first.size.height).toFloat()
    val length = (layoutInfo.viewportEndOffset - layoutInfo.viewportStartOffset).toFloat()
    val line = firstVisibleItemIndex / columns
    val way = SwiftlyGridGlideRules.way(line, firstVisibleItemScrollOffset, index / columns, clear, pitch)
    val skipped = SwiftlyGridGlideRules.skipped(way, pitch, length)
    if (skipped != 0) scrollToItem(((line + skipped) * columns).coerceAtLeast(0), firstVisibleItemScrollOffset)
    scroll {
        var gone = 0f
        Animatable(0f).animateTo(way - skipped * pitch, SwiftlyMotion.spec(SwiftlyMotion.Role.Select)) {
            gone += scrollBy(value - gone)
        }
    }
    // The lines were counted, not measured: the last pixels are the grid's own.
    scrollToItem(index, clear)
}
