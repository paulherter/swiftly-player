// Twin of Parts/MiniSideButton.swift: the round button beside the mini player (Music, phone: Suche next to the pill). A member of
// the mini player family: the same height as the capsule and the same glass ([miniGlass] and [SwiftlyMiniTheme] of MiniPlayer.kt: blur,
// `glassMini`, hairline edge, the capsule's press), so the two read as one row.
//
// iOS -> Android: the glyph is a slot of the app's icon set; there is no Reduce Transparency switch on Android (see MiniPlayer.kt).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

object SwiftlyMiniSideButton {
    /** The button's side: the capsule's height. */
    val side: Float get() = SwiftlyMiniTheme.height
}

/** The round button beside the mini player. The glyph arrives from the caller; [selected] paints it in [accent]. */
@Composable
fun SwiftlyMiniSideButton(
    glyph: SwiftlyGlyphSlot,
    label: String,
    accent: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(
        modifier
            .miniGlass(CircleShape, pressed)
            .semantics { contentDescription = label; this.selected = selected }
            .clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick)
            .size(SwiftlyMiniSideButton.side.dp),
        contentAlignment = Alignment.Center,
    ) {
        DrawGlyph(glyph, SwiftlyMiniTheme.glyph.dp, if (selected) accent else SwiftlyTokens.Colors.textPrimary.color)
    }
}
