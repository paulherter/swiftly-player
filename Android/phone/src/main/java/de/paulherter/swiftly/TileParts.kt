package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyMenuEntry
import de.paulherter.swiftly.design.parts.SwiftlyPressMenu
import de.paulherter.swiftly.design.parts.SwiftlyPressMenuShape
import de.paulherter.swiftly.design.parts.SwiftlyTileBadge
import de.paulherter.swiftly.design.parts.SwiftlyTileLook
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme

/**
 * What a tile's long-press menu needs to run its entries: the app and the way to open a title (`TileMenu.swift` runs the same
 * actions through `AppModel` and `TitleLink`). Set once by the main view.
 */
class TileActions(val app: SwiftlyApplication, val open: (Destination) -> Unit)

val LocalTileActions = staticCompositionLocalOf<TileActions?> { null }

/** The app's colours for [de.paulherter.swiftly.design.parts.SwiftlyTile] (the look follows the user's accent and the neutral tones). */
@Composable
fun rememberTileLook(): SwiftlyTileLook {
    val accent = Theme.accent
    return remember(accent) {
        SwiftlyTileLook(title = Theme.font, titleQuiet = Theme.fontQuiet, subtitle = Theme.fontVeryQuiet, accent = accent, surface = Theme.area)
    }
}

/**
 * The tile's press menu: the entries of `TileMenu.TileMenuEntries` (same list, same order, [tileMenuEntries]), run by [tileMenuAct].
 * `null` for what has nothing to play or mark (collections, people, folders), as `TileMenu.carries`.
 */
@Composable
fun tilePressMenu(request: TileMenuRequest): SwiftlyPressMenu? {
    val actions = LocalTileActions.current ?: return null
    if (!request.carries) return null
    // The lifted card is the one iOS shows (`TitlePreviewPane`): the picture larger, the title and the quiet line under it.
    return SwiftlyPressMenu(if (request.landscape) SwiftlyPressMenuShape.Wide else SwiftlyPressMenuShape.Tile,
                            preview = { TileMenuPreview(request) }) {
        de.paulherter.swiftly.tv.foldPlayOn(tileMenuEntries(actions.app, request)).map { (value, text, glyph) ->
            // The devices in reach stand behind one "Abspielen auf …" (iOS: a menu inside the menu), each with its bare name.
            val devices = if (value != de.paulherter.swiftly.tv.PLAY_ON_GROUP) emptyList() else actions.app.playTargets.value.map { device ->
                SwiftlyMenuEntry(device.name, "tv") { tileMenuAct(actions.app, request, PLAY_ON_PREFIX + device.deviceID, actions.open) }
            }
            // The chevron already says that more follows; with larger text the dots would stand alone in a second line.
            val label = if (devices.isEmpty()) text else text.removeSuffix("…").trimEnd()
            SwiftlyMenuEntry(label, tileMenuSymbol(value, glyph), children = devices) { tileMenuAct(actions.app, request, value, actions.open) }
        }
    }
}

/** SF name of an entry's icon, as iOS asks it (`TileMenu.swift`); the part draws it through the menu look's icon slot. */
private fun tileMenuSymbol(value: String, glyph: Glyph): String = when {
    value == "ungesehen" -> "eye.slash"
    glyph == Glyph.Play -> "play.fill"
    glyph == Glyph.Rewind -> "gobackward"
    glyph == Glyph.Info -> "info.circle"
    glyph == Glyph.CheckmarkCircle -> "checkmark.circle"
    glyph == Glyph.LoadCircle -> "arrow.down.circle"
    glyph == Glyph.Bookmark -> "bookmark"
    glyph == Glyph.BookmarkFilled -> "bookmark.fill"
    glyph == Glyph.Tv -> "tv"
    glyph == Glyph.Cluster -> "person.2"
    glyph == Glyph.MinusCircle -> "minus.circle"
    else -> "xmark"
}

/** The corner mark of a tile by the core's rule (`DisplayRules.tileMark`): the check, "3 offen" or "2 Staffeln". */
fun tileBadge(mark: String?, count: Int): SwiftlyTileBadge? = when (mark) {
    "gesehen" -> SwiftlyTileBadge.Watched
    "offen" -> SwiftlyTileBadge.Text(de.paulherter.swiftly.shared.translated("%lld offen", count))
    "staffeln" -> SwiftlyTileBadge.Text(
        if (count == 1) de.paulherter.swiftly.shared.translated("1 Staffel") else de.paulherter.swiftly.shared.translated("%lld Staffeln", count))
    else -> null
}

/**
 * The picture slot of a tile. **No `SubcomposeAsyncImage` in rows and grids**: it subcomposes per tile and cost whole images during
 * fast scrolling (measured: 99th percentile 81 ms). The image is decorative: the tile speaks as one element.
 */
@Composable
fun TileCover(address: String?, fallback: Glyph, /** Set, a missing picture shows these words on a colour plate, not [fallback]. */ plate: String? = null) {
    var missing by remember(address) { mutableStateOf(address == null) }
    Box(Modifier.fillMaxSize().background(Theme.area), contentAlignment = Alignment.Center) {
        if (missing) { if (plate != null) PicturePlate(plate) else Symbol(fallback, 22.dp, color = Theme.font) }
        FadingPicture(address, Modifier.fillMaxSize(), onMissing = { missing = true })
    }
}


/** The card the long press lifts (iOS `TitlePreviewPane`): the picture at 220 (320 wide for a landscape tile), title and the quiet line under it. */
@Composable
private fun TileMenuPreview(w: TileMenuRequest) {
    val width = if (w.landscape) 320.dp else 220.dp
    val imageHeight = if (w.landscape) width * 9f / 16f else width * 3f / 2f
    androidx.compose.foundation.layout.Column(Modifier.width(width).background(Theme.raised)) {
        TileMenuPicture(w.image, width, imageHeight)
        androidx.compose.foundation.layout.Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = SwiftlyTokens.Spacing.md.dp),
                                                  verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(3.dp)) {
            androidx.compose.material3.Text(w.name, style = Theme.listTitle, color = Theme.font, maxLines = 1,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            androidx.compose.material3.Text(w.row.orEmpty().ifEmpty { " " }, style = Theme.small.copy(fontFeatureSettings = "tnum"),
                color = Theme.fontQuiet, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
        }
    }
}
