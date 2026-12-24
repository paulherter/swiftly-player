// Twin of Parts/SwiftlyCloseButton.swift: the one close X of the player and its menus. One part, one look: the 40 pt glass circle
// with the x glyph of the round player controls. Who places it puts it at the same screen position.
//
// iOS -> Android: draws through `SwiftlyPlayerCircle` (PlayerRow.kt) with optical 1.16; the icon comes from the caller (`name, size`
// -> composable), there is no menu-look environment yet.
package de.paulherter.swiftly.design.parts

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag

/** The icon set's glyph by name and size in points (`SwiftlyPlayerIcon`). */
typealias SwiftlyPlayerIcon = @Composable (name: String, size: Float) -> Unit

object SwiftlyCloseButton {
    const val identifier = "player.close"
    private const val optical = 1.16f

    @Composable
    operator fun invoke(label: String, icon: SwiftlyPlayerIcon, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
        SwiftlyPlayerCircle(
            symbol = "xmark", label = label, icon = icon, onClick = onClick,
            modifier = modifier.semantics { testTag = identifier }, optical = optical, enabled = enabled,
        )
    }
}

/** `SwiftlyCloseButton(label:icon:action:)` as a function, for call sites that read like the Swift one. */
@Composable
fun SwiftlyCloseButton(label: String, icon: SwiftlyPlayerIcon, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) =
    SwiftlyCloseButton.invoke(label, icon, onClick, modifier, enabled)
