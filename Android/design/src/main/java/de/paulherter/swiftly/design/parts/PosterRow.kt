// Twin of Parts/PosterRow.swift: a poster-led row. A small poster, the title (two lines at most) and whatever the page lays under
// it (meta lines, a state, a progress bar, verbs). Model-free: the poster and the lines come in as slots. The row is not a button;
// the page decides what a click does (put `clickable` on the modifier).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

enum class SwiftlyPosterRowSize { Compact, Regular }

@Composable
fun SwiftlyPosterRow(
    title: String,
    modifier: Modifier = Modifier,
    size: SwiftlyPosterRowSize = SwiftlyPosterRowSize.Regular,
    poster: @Composable () -> Unit,
    lines: @Composable ColumnScope.() -> Unit,
) {
    val posterSize = if (size == SwiftlyPosterRowSize.Compact) SwiftlyPartsTheme.posterRowCompact else SwiftlyPartsTheme.posterRowRegular
    Row(
        modifier.fillMaxWidth()
            .padding(vertical = (if (size == SwiftlyPosterRowSize.Compact) SwiftlyTokens.Spacing.sm else SwiftlyTokens.Spacing.railTitle).dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.rowPadV.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.size(posterSize.width.dp, posterSize.height.dp).clearAndSetSemantics { }) { poster() }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            BasicText(
                title, style = partText(SwiftlyTokens.TypeScale.labelRowTitle).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            lines()
        }
    }
}

/** Where a regular poster row's lines start: a verb or note under the row lines up with them. */
val SwiftlyPartsTheme.posterLineIndent: Float get() = posterRowRegular.width + SwiftlyTokens.Spacing.rowPadV
