// Twin of Parts/PressMenu.swift: the long-press menu, one part for the Player and for Music. On iPhone and iPad it is the system's
// context menu with a preview; on Android it is our own popup (MenuHost.kt): the tile lifts a little where it stands and the
// family's glass box opens beside it, over a dimmed blur. Modes: the shape of the preview ([SwiftlyPressMenuShape]: the corner
// the lifted picture keeps), and where the preview comes from (the tile itself, captured while the finger is down, or a composable
// the caller gives, e.g. a title card or the album cover). The entries are a list of [SwiftlyMenuEntry] and [SwiftlyMenuLine], or
// the `SwiftlyMenuRowSpec` actions of Music (`SwiftlyPressMenu.rows`).
//
// A page calls:
//     Modifier.swiftlyPressMenu(SwiftlyPressMenu(shape = Tile) { listOf(SwiftlyMenuEntry("Entfernen", "trash", destructive = true) { ... }) },
//                               onClick = { open() })
// or gives `menu = ...` to `SwiftlyTile`. The `onClick` belongs here because one touch cannot go to two clickables in Compose.
//
// Differs from iOS: the system's lift, dim, haptics and the swallowed lift-off are ours: a medium tap at the hold (0.4 s, the
// system's long-press time), the tile's picture is a graphics layer recorded while the finger is down (no window snapshot), and
// the finger's lift after the hold is no tap (the long click consumes it), so `SwiftlyPressGate` never holds.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens

/** The corner of the lifted preview, by what is pressed. */
enum class SwiftlyPressMenuShape {
    /** A poster, a cover, a still (`radius.tile`). */
    Tile,
    /** A wide card (`radius.tile-wide`). */
    Wide,
    /** A small thumb or a row's cover (`radius.tile-small`). */
    Small,
    /** A round cover (a profile picture, a person): the preview stays a circle (a capsule when the tile is not square). */
    Round;

    val radius: Float
        get() = when (this) {
            Tile -> SwiftlyTokens.Radius.tile
            Wide -> SwiftlyCorner.tileWide
            Small, Round -> SwiftlyCorner.tileSmall
        }

    /** The outline the preview is cut to: the tile's own corner, never a rounded rectangle for a round cover. */
    val outline: Shape get() = if (this == Round) CircleShape else smoothRoundedShape(radius.dp)
}

object SwiftlyPressMenuMetric {
    /** Space between the lifted preview and the box: 17 as the iPhone's context menu leaves it (measured card edge to box edge). */
    const val gap: Float = 17f
}

/**
 * The lift after a hold is not a tap. The long click consumes it itself, so this never holds; the guards at the tap sites
 * (navigation path, tiles, Music's rows) stay until those sites are next touched.
 */
object SwiftlyPressGate {
    val swallowsTap: Boolean get() = false
}

/**
 * What a long press opens: the [shape] of the lifted picture, an optional [preview] the caller draws instead of the tile's own
 * picture, and the entries (called when the press begins, never on a recomposition).
 */
class SwiftlyPressMenu(
    val shape: SwiftlyPressMenuShape = SwiftlyPressMenuShape.Tile,
    val preview: (@Composable () -> Unit)? = null,
    val entries: () -> List<SwiftlyMenuItem>,
) {
    companion object {
        /** Rows mode (Music): the rows as `Action` specs (and `Divider`); [run] gets the chosen row's id. */
        fun rows(
            shape: SwiftlyPressMenuShape = SwiftlyPressMenuShape.Tile,
            preview: (@Composable () -> Unit)? = null,
            rows: () -> List<SwiftlyMenuRowSpec>,
            run: (String) -> Unit,
        ): SwiftlyPressMenu = SwiftlyPressMenu(shape, preview) {
            rows().mapNotNull { row ->
                when (row) {
                    is SwiftlyMenuRowSpec.Action -> SwiftlyMenuEntry(row.label, row.symbol, row.destructive) { run(row.id) }
                    SwiftlyMenuRowSpec.Divider -> SwiftlyMenuLine
                    else -> null
                }
            }
        }
    }
}

/**
 * Long press on the trigger opens the menu in the nearest [SwiftlyMenuHost]; a plain tap runs [onClick]. Without a host (previews)
 * the long press does nothing. The picture of the trigger is recorded while the finger is down, so the lift shows what was pressed.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.swiftlyPressMenu(
    menu: SwiftlyPressMenu,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
): Modifier {
    val host = LocalSwiftlyMenuHost.current
    val haze = LocalSwiftlyHaze.current
    val look = LocalSwiftlyMenuLook.current
    val sheetLook = LocalSwiftlySheetLook.current
    val haptics = LocalSwiftlyHaptics.current
    val actionsLabel = LocalSwiftlyPartLabels.current.actions
    val layer = rememberGraphicsLayer()
    var coords by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val pressed by interactionSource.collectIsPressedAsState()
    val open = {
        val c = coords
        if (host != null && c != null && c.isAttached) {
            haptics.tap(SwiftlyHaptics.Weight.Medium)
            host.showContext(
                trigger = c.boundsInWindow(), picture = layer, preview = menu.preview, shape = menu.shape,
                entries = menu.entries(), haze = haze, look = look, sheetLook = sheetLook,
            )
        }
    }
    return this
        .onGloballyPositioned { coords = it }
        .drawWithContent {
            if (pressed) {
                layer.record { this@drawWithContent.drawContent() }
                drawLayer(layer)
            } else drawContent()
        }
        .semantics { customActions = listOf(CustomAccessibilityAction(actionsLabel) { open(); true }) }
        .combinedClickable(
            interactionSource = interactionSource, indication = null, enabled = enabled, role = Role.Button,
            onClick = onClick ?: { }, onLongClick = open,
        )
}
