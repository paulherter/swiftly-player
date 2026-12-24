package de.paulherter.swiftly.tv

import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import de.paulherter.swiftly.PLAY_ON_PREFIX
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated

/** Where `TvPanel` stands: at the right edge, under the button that opened it, beside the held tile, or in the middle over a covered page. */
enum class TvPanelPlace { Side, Under, Beside, Center }

/**
 * The panel's top left corner. [edge] is the page margin at the sides, [air] the least distance to the top and bottom of the screen, [gap]
 * the distance to the trigger. Under: at the trigger's left edge, at its right edge when it would run off the page (tvOS `ActionPanel.left`).
 * Beside: right of the tile, left of it when there is no room. Never outside the page either way.
 */
internal fun tvPanelSpot(place: TvPanelPlace, trigger: IntRect, panel: IntSize, window: IntSize, edge: Int, air: Int, gap: Int): IntOffset {
    fun x(at: Int) = at.coerceIn(edge, maxOf(edge, window.width - edge - panel.width))
    fun y(at: Int) = at.coerceIn(air, maxOf(air, window.height - air - panel.height))
    return when (place) {
        TvPanelPlace.Side -> IntOffset(x(window.width), y((window.height - panel.height) / 2))
        TvPanelPlace.Center -> IntOffset((window.width - panel.width) / 2, y((window.height - panel.height) / 2))
        TvPanelPlace.Under -> {
            val fits = trigger.left + panel.width <= window.width - edge
            IntOffset(x(if (fits) trigger.left else trigger.right - panel.width), y(trigger.bottom + gap))
        }
        TvPanelPlace.Beside -> {
            val right = trigger.right + gap
            IntOffset(x(if (right + panel.width <= window.width - edge) right else trigger.left - gap - panel.width), y(trigger.top))
        }
    }
}

/** The one entry that stands for every device in reach; its rows are the devices (tvOS: a submenu). */
internal const val PLAY_ON_GROUP = "abspielenAuf"

/** A menu whose "Abspielen auf <Gerät>" lines are one "Abspielen auf …" at the place of the first of them. */
internal fun foldPlayOn(entries: List<Triple<String, String, Glyph>>, wording: () -> String = { translated("Abspielen auf …") }): List<Triple<String, String, Glyph>> {
    val at = entries.indexOfFirst { it.first.startsWith(PLAY_ON_PREFIX) }
    if (at < 0) return entries
    return entries.take(at) + Triple(PLAY_ON_GROUP, wording(), Glyph.Tv) + entries.drop(at).filter { !it.first.startsWith(PLAY_ON_PREFIX) }
}
