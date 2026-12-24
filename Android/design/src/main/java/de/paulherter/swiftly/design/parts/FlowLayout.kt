// Twin of Parts/FlowLayout.swift: lays its children out in rows left to right and starts a new row when the next one does not
// fit the offered width. For fixed (non-scrolling) rows of chips, so a narrow window wraps them instead of pushing them out.
// Also holds [SwiftlyViewThatFits], the Compose form of SwiftUI's `ViewThatFits(in: .horizontal)` that the facts line and the
// page tabs need (first candidate whose natural width fits; the last one is always taken).
package de.paulherter.swiftly.design.parts

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

object SwiftlyFlow {
    /** Pure row-breaking math (points): a new row starts when the next item overshoots the width by more than 0.5. */
    fun arrange(sizes: List<Pair<Float, Float>>, width: Float, spacing: Float, rowSpacing: Float): Triple<List<Pair<Float, Float>>, Float, Float> {
        val origins = ArrayList<Pair<Float, Float>>()
        var x = 0f; var y = 0f; var rowHeight = 0f; var maxX = 0f
        for ((w, h) in sizes) {
            if (x > 0 && x + w > width + 0.5f) { x = 0f; y += rowHeight + rowSpacing; rowHeight = 0f }
            origins.add(x to y)
            x += w + spacing
            maxX = maxOf(maxX, x - spacing)
            rowHeight = maxOf(rowHeight, h)
        }
        return Triple(origins, maxX, y + rowHeight)
    }

    /** Mirrors a left-to-right x offset inside a width for right-to-left layouts. */
    fun x(origin: Float, itemWidth: Float, width: Float, rtl: Boolean): Float = if (rtl) width - origin - itemWidth else origin
}

@Composable
fun SwiftlyFlowLayout(
    modifier: Modifier = Modifier,
    spacing: Float = SwiftlyTokens.Spacing.sm,
    rowSpacing: Float = SwiftlyTokens.Spacing.sm,
    content: @Composable () -> Unit,
) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Layout(content, modifier) { measurables, c ->
        val spacingPx = spacing.dp.roundToPx(); val rowPx = rowSpacing.dp.roundToPx()
        val width = if (c.hasBoundedWidth) c.maxWidth else Constraints.Infinity
        // A chip wider than the row is measured at the row width, so it truncates instead of overflowing.
        val placeables = measurables.map { it.measure(Constraints(maxWidth = width, maxHeight = c.maxHeight)) }
        val (origins, maxX, totalH) = SwiftlyFlow.arrange(
            placeables.map { it.width.toFloat() to it.height.toFloat() },
            if (width == Constraints.Infinity) Float.POSITIVE_INFINITY else width.toFloat(), spacingPx.toFloat(), rowPx.toFloat(),
        )
        val w = maxX.toInt().coerceIn(c.minWidth, if (c.hasBoundedWidth) c.maxWidth else Int.MAX_VALUE)
        val h = totalH.toInt().coerceIn(c.minHeight, if (c.hasBoundedHeight) c.maxHeight else Int.MAX_VALUE)
        layout(w, h) {
            placeables.forEachIndexed { i, p ->
                p.place(SwiftlyFlow.x(origins[i].first, p.width.toFloat(), w.toFloat(), rtl).toInt(), origins[i].second.toInt())
            }
        }
    }
}

/**
 * `ViewThatFits(in: .horizontal)`: shows the first candidate whose natural width fits the offered width; the last candidate is
 * taken whatever its width (it may scroll or wrap).
 */
@Composable
fun SwiftlyViewThatFits(modifier: Modifier = Modifier, vararg candidates: @Composable () -> Unit) {
    SubcomposeLayout(modifier) { c ->
        var chosen = candidates.lastIndex
        for (i in 0 until candidates.lastIndex) {
            val natural = subcompose("probe$i", candidates[i]).maxOfOrNull {
                it.measure(Constraints(maxWidth = Constraints.Infinity, maxHeight = c.maxHeight)).width
            } ?: 0
            if (!c.hasBoundedWidth || natural <= c.maxWidth) { chosen = i; break }
        }
        val placeables = subcompose("shown$chosen", candidates[chosen]).map { it.measure(c.copy(minWidth = 0)) }
        val size = IntSize(
            (placeables.maxOfOrNull { it.width } ?: 0).coerceIn(c.minWidth, if (c.hasBoundedWidth) c.maxWidth else Int.MAX_VALUE),
            (placeables.maxOfOrNull { it.height } ?: 0).coerceIn(c.minHeight, if (c.hasBoundedHeight) c.maxHeight else Int.MAX_VALUE),
        )
        layout(size.width, size.height) { placeables.forEach { it.place(0, 0) } }
    }
}
