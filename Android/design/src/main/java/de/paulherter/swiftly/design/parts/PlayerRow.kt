// Twin of Parts/PlayerRow.swift: the player's glass controls of frame A: a round one (hand over, close) and a pill with a name
// (Folgen, Untertitel & Ton, Einstellungen). All 40 high, every symbol 20 (`Size.playerGlyph`), glass only through `swiftlyGlass`.
//
// iOS -> Android: `ButtonStyle` becomes a press-tracking interaction source; the glass press (overlay + scale) comes from
// `swiftlyGlass(pressed:)`. The icon is a slot of the app's icon set (`SwiftlyPlayerIcon`, declared in SwiftlyCloseButton.kt).
// `UIDevice.idiom == .phone` becomes `SwiftlyDevice.Phone`. `.disabled` becomes the `enabled` parameter (SwiftUI's environment
// has no twin in Compose).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.scale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens

private const val disabledOpacity = 0.35f // PlayerRow.swift:45
private val compactLead = SwiftlyTokens.Size.playerPillLeadCompact.dp // PlayerRow.swift:90 (iPhone pill)
private val compactTrail = SwiftlyTokens.Size.playerRowTrailCompact.dp // PlayerRow.swift:91
private val regularLead = SwiftlyTokens.Size.playerPillLead.dp // PlayerRow.swift:90
private val regularTrail = SwiftlyTokens.Size.playerRowTrail.dp // PlayerRow.swift:91

/** A round glass control, 40 x 40. */
@Composable
fun SwiftlyPlayerCircle(
    symbol: String,
    label: String,
    icon: SwiftlyPlayerIcon,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    optical: Float = 1f,
    enabled: Boolean = true,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    // Only a remote or keyboard focuses it (TV): white circle, dark glyph, switching at once like every TV focus.
    val focused by source.collectIsFocusedAsState()
    val side = SwiftlyTokens.Size.playerGlass
    val glyph = SwiftlyTokens.Size.playerGlyph
    Box(
        modifier
            .alpha(if (enabled) 1f else disabledOpacity)
            .swiftlyGlass(SwiftlyGlass.Level.Knopf, CircleShape, pressed = pressed, overPicture = true)
            .then(if (focused) Modifier.background(SwiftlyTokens.Colors.baseWhite.color, CircleShape) else Modifier)
            .semantics { contentDescription = label }
            .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .size(side.dp),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides if (focused) Color(0.08f, 0.08f, 0.08f) else SwiftlyTokens.Colors.textOnGlass.color) {
            Box(Modifier.size(glyph.dp).scale(optical), contentAlignment = Alignment.Center) { icon(symbol, glyph) }
        }
    }
}

/** The player's pills in the phone's size: a narrow tablet window has the phone's width, and the larger ones lost their words. */
val LocalSwiftlyPlayerPillsCompact = compositionLocalOf { false }

object SwiftlyPlayerPill {
    /** The iPhone's pills are smaller than the round controls (the buttons at the bottom were far too big). */
    @Composable
    fun compact(): Boolean = SwiftlyDevice.current == SwiftlyDevice.Phone

    /** The pill's height on this device: the row that holds the pills is exactly this high. */
    @Composable
    fun height(): Float = height(compact())

    fun height(compact: Boolean): Float = if (compact) SwiftlyPending.playerPillHeight else SwiftlyTokens.Size.playerGlass
}

/**
 * A glass pill with the symbol and its name, 40 high (smaller on the phone). [showsTitle] `false`: the round symbol alone, for a row
 * without room for every word; TalkBack still reads the title.
 */
@Composable
fun SwiftlyPlayerPill(
    symbol: String,
    title: String,
    icon: SwiftlyPlayerIcon,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    optical: Float = 1f,
    enabled: Boolean = true,
    showsTitle: Boolean = true,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val compact = SwiftlyPlayerPill.compact() || LocalSwiftlyPlayerPillsCompact.current
    val height = SwiftlyPlayerPill.height(compact)
    val glyph = if (compact) SwiftlyPending.playerPillGlyph else SwiftlyTokens.Size.playerGlyph
    // Text and symbol on glass: pure white, never dimmed (`text.on-glass`).
    val tint = SwiftlyTokens.Colors.textOnGlass.color
    // A fixed-height control: its type stops at the cap like the other fixed-height parts.
    SwiftlyFixedHeightType {
        Row(
            modifier
                .alpha(if (enabled) 1f else disabledOpacity)
                .swiftlyGlass(SwiftlyGlass.Level.Knopf, RoundedCornerShape(percent = 50), pressed = pressed, overPicture = true)
                .semantics { contentDescription = title }
                .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
                .then(if (showsTitle) Modifier.padding(start = if (compact) compactLead else regularLead, end = if (compact) compactTrail else regularTrail)
                    else Modifier.width(height.dp))
                .height(height.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CompositionLocalProvider(LocalContentColor provides tint) {
                Box(Modifier.size(glyph.dp).scale(optical), contentAlignment = Alignment.Center) { icon(symbol, glyph) }
                if (showsTitle) BasicText(title, style = partFont(if (compact) SwiftlyTokens.TypeScale.labelTile else SwiftlyTokens.TypeScale.labelChip).copy(color = tint),
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
