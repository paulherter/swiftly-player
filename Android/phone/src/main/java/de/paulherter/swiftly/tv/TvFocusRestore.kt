package de.paulherter.swiftly.tv

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.focus.FocusRequester
import de.paulherter.swiftly.Rail

/**
 * **A tab press leaves the focus on the tab** (tvOS: OK on a tab opens the page and focus stays there until Down). A root page that
 * opens this way must not claim focus for its content as it does on the first start or on the way back from a subpage. `TvMain`
 * sets [heldByTab] on the press and clears it on Down from the bar and when a subpage opens; a page reads it once, when it is
 * composed (`remember { TvFocusClaim.heldByTab }`), before it asks for focus. Only "Suche" takes the focus on the press: who goes there types.
 */
object TvFocusClaim {
    var heldByTab by mutableStateOf(false)
}

/** Where the focus goes when a page opened over the search closes (tvOS `SearchView.opened`): to the tile, unless the section was left since. */
internal object TvSearchReturn {
    /** The focus stood last on a tile, not on the keyboard. */
    var inHits = false
    var toTile = false
}

/** What the search page asks the focus for, again and again until it stands there. */
internal enum class TvSearchAsk { Tile, Keys, Done }

/** How often the search asks at most, and the pause after each time (tvOS `SearchView.task(id: active)`). */
internal const val TV_SEARCH_ROUNDS = 40
internal fun tvSearchPause(round: Int): Long = if (round == 0) 120 else 50

/** The answer for one [round]: [toTile] while the tile is on the page, after a second or without it the keyboard; done once the focus [stands] here. */
internal fun tvSearchAsk(round: Int, stands: Boolean, toTile: Boolean, tileShown: Boolean): TvSearchAsk = when {
    round > 1 && stands -> TvSearchAsk.Done
    toTile && tileShown && round < TV_SEARCH_ROUNDS / 2 -> TvSearchAsk.Tile
    else -> TvSearchAsk.Keys
}

/**
 * Asks for the focus and says whether there was a target: `false` only when none is on the page (yet), as with the Compose of 1.1.1.1,
 * which threw then. A target that is there but locked (under a panel, behind the profile picker) counts as found: whoever tries again or
 * has a substitute must not move the focus elsewhere, the page asks again itself when the lock ends.
 */
internal fun FocusRequester.findsTarget(): Boolean {
    val present = FocusTargets.present(this) // unguarded on purpose: an error here must not look like a missing target
    return present && runCatching { requestFocus() }.isSuccess
}

/** A row's identity across reloads: its id in the core's Home order, for genre rows the raw key or the title. Never its position. */
internal fun Rail.identity(): String = id.ifEmpty { key ?: title }

/**
 * The rule in one list (a grid, or one row): the same id if it is still there, else the one that took its position, the last when
 * the list got shorter, null when nothing is left. `focusAfterReload` applies it per row; the library grid applies it to all tiles.
 */
internal fun idAfterReload(id: String?, old: List<String>, new: List<String>): String? {
    if (id == null || new.isEmpty()) return null
    if (id in new) return id
    return new[minOf(old.indexOf(id).coerceAtLeast(0), new.size - 1)]
}

/**
 * Where focus goes when the rows are replaced by a reload while a tile in them holds focus (`mark` is "row|id" as in
 * `lastAtTitle`, the row counted in `old`). Quiet reloads must not move the user: the same tile if it is still there,
 * else the tile at the same place in the same row (the one that took its position), else a tile of the row above, else
 * the first row below that has any. Rows are matched by identity, so a row appearing or vanishing above does not
 * shift the answer. Returns the new mark, or null when nothing is left to focus.
 */
internal fun focusAfterReload(mark: String?, old: List<Rail>?, new: List<Rail>): String? {
    val parts = mark?.split('|', limit = 2) ?: return null
    val oldIndex = parts[0].toIntOrNull() ?: return null
    val oldRail = old?.getOrNull(oldIndex)
    val id = parts.getOrNull(1)
    val position = oldRail?.tiles?.indexOfFirst { it.id == id }?.takeIf { it >= 0 } ?: 0
    val row = oldRail?.let { r -> new.indexOfFirst { it.identity() == r.identity() } }?.takeIf { it >= 0 }
    fun at(i: Int): String? = new.getOrNull(i)?.tiles?.takeIf { it.isNotEmpty() }?.let { "$i|${it[minOf(position, it.size - 1)].id}" }
    if (row != null) {
        idAfterReload(id, oldRail?.tiles.orEmpty().map { it.id }, new[row].tiles.map { it.id })?.let { return "$row|$it" }
    }
    val from = (row ?: minOf(oldIndex, new.size)) - 1
    for (i in from downTo 0) at(i)?.let { return it }
    for (i in (from + 1) until new.size) at(i)?.let { return it }
    return null
}
