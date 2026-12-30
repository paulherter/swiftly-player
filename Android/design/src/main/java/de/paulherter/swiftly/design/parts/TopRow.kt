// Twin of the row with a way back in Parts/TopSearch.swift: way back, search field, page action and profile picture stand in one
// row at the same place on every page of a wide window.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens

/** The measures of the row with a way back. */
object SwiftlyTopRow {
    /** Way back, field, action and picture. */
    val height = SwiftlyTokens.Size.searchField.dp
    /** Between two of them. */
    val gap = SwiftlyTokens.Spacing.sm.dp
    /** To the window's edge and to the sidebar. */
    val edge = SwiftlyTokens.Spacing.lg.dp
    /** Between the row and the title line under it (iOS `Theme.padTitleTop`). */
    val titleTop = 18.dp
}

/** A header glass button stands in the top row: its disc fills the row's height instead of 40 inside a 44 target. */
val LocalSwiftlyTopDisc = staticCompositionLocalOf { false }

/**
 * The way back of a page that has nothing behind it: the same disc with a quiet glyph, no button. It keeps the place, so the field
 * starts at the same line on every page.
 */
@Composable
fun SwiftlyTopBackRest(glyph: SwiftlyGlyphSlot, modifier: Modifier = Modifier) {
    Box(modifier.size(SwiftlyTopRow.height).swiftlyGlass(SwiftlyGlass.Level.Knopf, CircleShape).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
        val tint = SwiftlyTokens.Colors.textOnGlass.color
        Box(Modifier.offset((-SwiftlyPending.chevronOptical).dp)) {
            DrawGlyph(glyph, SwiftlyPartsTheme.iconGlyph.dp, tint.copy(alpha = tint.alpha * SwiftlyTokens.State.disabledOpacity))
        }
    }
}
