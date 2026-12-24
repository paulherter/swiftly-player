// Twin of Parts/GlassButton.swift: a text-only glass pill, 40 high, for a quiet action on a picture ("Nicht mehr fragen" under
// "Wer schaut?"). Same glass and press as the player's pills; the glass comes only from `swiftlyGlass`.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

@Composable
fun SwiftlyGlassTextButton(title: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(
        modifier
            // The glass owns the press scale (`glass` kind) and the pressed fill, instant down, `Role.Press` back.
            .swiftlyGlass(SwiftlyGlass.Level.Knopf, CircleShape, pressed = pressed)
            .clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick)
            .height(SwiftlyTokens.Size.playerGlass.dp)
            .padding(horizontal = SwiftlyTokens.Spacing.lg.dp),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            title, Modifier,
            partFont(SwiftlyTokens.TypeScale.labelRowTitle).copy(color = SwiftlyTokens.Colors.textOnGlass.color),
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}
