// Twin of Parts/LibraryRow.swift: a row of the sidebar's library (element-18 `g-lib`): a small poster at the leading edge, the
// title (one line) and one quiet line under it. The sidebar's part under the tab rows (the bookmarks); model-free, the poster
// comes in as a slot.
// Differs from iOS: the sidebar's tab-row press (`SwiftlyTabRowStyle`) is drawn here, it has no Kotlin part of its own: a faint
// white fill behind the row while pressed (down instant, release `Role.Press`) or under the pointer (`Role.Quick`). `.help` has no
// Android twin; TalkBack gets the title and the line.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion

object SwiftlyLibraryRowRules {
    /** Design: row 64 high, poster 36 x 54 (pad), row padding space-2, gap space-3; the poster's corner is the row's corner minus its inset. */
    const val rowHeight = 64f
    const val posterWidth = 36f
    const val posterHeight = 54f
}

@Composable
fun SwiftlyLibraryRow(
    title: String,
    line: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    /** This bookmark's page is the one open: the row stands marked like a chosen sidebar row. */
    marked: Boolean = false,
    poster: @Composable () -> Unit,
) {
    val pressed by interactionSource.collectIsPressedAsState()
    val hovering by interactionSource.collectIsHoveredAsState()
    val fill by animateColorAsState(
        if (pressed || hovering) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent,
        if (pressed) motion(SwiftlyMotion.Role.Instant) else motion(if (hovering) SwiftlyMotion.Role.Quick else SwiftlyMotion.Role.Press),
        label = "libraryRowFill",
    )
    Row(
        modifier.fillMaxWidth().height(SwiftlyLibraryRowRules.rowHeight.dp)
            .clip(smoothRoundedShape(SwiftlyCorner.sideRow.dp))
            .background(if (marked) SwiftlyTokens.Colors.surfaceSelected.color else Color.Transparent).background(fill)
            .hoverable(interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) { contentDescription = title; stateDescription = line; selected = marked }
            .padding(horizontal = SwiftlyTokens.Spacing.sm.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(SwiftlyLibraryRowRules.posterWidth.dp, SwiftlyLibraryRowRules.posterHeight.dp)
                .clip(smoothRoundedShape(SwiftlyTokens.Radius.small.dp)).clearAndSetSemantics { },
        ) { poster() }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Size.insetFine.dp)) {
            // LibraryRow.swift:34: the 2 pt between title and line.
            BasicText(
                title, style = partText(SwiftlyTokens.TypeScale.labelRowTitle).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            BasicText(
                line, style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
