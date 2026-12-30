package de.paulherter.swiftly

import androidx.compose.foundation.ScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** How wide the episode list may be (iOS `EpisodesColumnWidth`, the same numbers), in dp without the page's two margins. */
internal object EpisodesColumnWidth {
    /** From this width at the standard text size on, two columns; larger text needs more. */
    const val TWO_COLUMNS_FROM = 840f
    /** Two columns stop here, so a very wide window does not pull picture and words of a row apart. */
    const val TWO_COLUMNS_MOST = 1000f

    fun columns(usable: Float, fontScale: Float): Int = if (usable >= TWO_COLUMNS_FROM * maxOf(1f, fontScale)) 2 else 1

    fun list(usable: Float, fontScale: Float): Float = minOf(usable, if (columns(usable, fontScale) == 2) TWO_COLUMNS_MOST else SwiftlyTokens.Size.readWidth)
}

/**
 * The episode rows one below the other, or in two columns where there is room for the texts (iOS `EpisodesFlow`), read from left to right.
 *
 * **The width decides, not how the device is held**, so a split screen and a small window get the right one too. When the columns
 * change, the list is twice or half as long: the episode in the middle of the screen stays there ([scroll] is the page's).
 * Each row carries the page margin on both sides. The phone keeps one column.
 */
@Composable
internal fun EpisodesFlow(wide: Boolean, scroll: ScrollState, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val place = remember { EpisodesPlace() }
    Layout(content, Modifier.onGloballyPositioned { at -> place.sees(at.positionInRoot().y, at.findRootCoordinates().size.height, scroll, scope) }) { rows, room ->
        val margins = if (wide) (Theme.margin(true) * 2).toPx() else 0f
        val usable = ((room.maxWidth - margins) / density).coerceAtLeast(0f)
        val columns = if (wide) EpisodesColumnWidth.columns(usable, fontScale) else 1
        val width = if (wide) ((EpisodesColumnWidth.list(usable, fontScale)) * density + margins).toInt() else room.maxWidth
        // The gap between two rows takes the margins back that both carry there.
        val gap = SwiftlyTokens.Spacing.cardGap.dp.toPx() - margins
        val column = if (columns == 2) ((width - gap) / 2).toInt() else width
        val placed = rows.map { it.measure(room.copy(minWidth = column, maxWidth = column, minHeight = 0)) }
        val tops = IntArray(placed.size)
        var y = 0
        for (line in placed.indices step columns) {
            var height = 0
            for (i in line until minOf(line + columns, placed.size)) { tops[i] = y; height = maxOf(height, placed[i].height) }
            y += height
        }
        val middles = FloatArray(placed.size) { tops[it] + placed[it].height / 2f }
        layout(width, y) {
            place.laid(columns, middles)
            placed.forEachIndexed { i, row -> row.placeRelative(if (i % columns == 0) 0 else width - column, tops[i]) }
        }
    }
}

/** Which episode stands in the middle of the screen. No composable reads it, so scrolling redraws nothing. */
private class EpisodesPlace {
    private var columns = 0
    private var middles = FloatArray(0)
    private var kept: Int? = null
    private var turned = false
    private var turning = false
    private var top = 0f

    fun laid(columns: Int, middles: FloatArray) {
        if (this.columns != 0 && this.columns != columns) turned = true
        this.columns = columns
        this.middles = middles
    }

    fun sees(top: Float, height: Int, scroll: ScrollState, scope: CoroutineScope) {
        this.top = top
        if (turned) {
            turned = false
            val row = kept ?: return
            turning = true
            scope.launch {
                try {
                    // The head of the page finds its new height within these frames.
                    repeat(TURN_FRAMES) {
                        withFrameNanos { }
                        middles.getOrNull(row)?.let { scroll.dispatchRawDelta(this@EpisodesPlace.top + it - height / 2f) }
                    }
                } finally { turning = false }
            }
        } else if (!turning) {
            // Still at the head of the list: nothing to hold on to.
            kept = if (top >= 0f) null else middles.indices.minByOrNull { abs(top + middles[it] - height / 2f) }
        }
    }

    private companion object { const val TURN_FRAMES = 4 }
}
