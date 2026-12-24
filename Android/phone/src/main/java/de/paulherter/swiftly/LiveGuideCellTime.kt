package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveGuideCell

/**
 * "Noch 12 Min." of [row], only when the row speaks about the programme of this cell (Apple `LiveGuideCell.remainingTextOf(from:)`).
 *
 * The guide's cells and the channel rows come from two parts of the core with a clock of their own. When one programme ends and the
 * next begins, one of them is a moment ahead, and the ended programme showed the time left of the new one. Then, and for
 * a channel whose now/next has not been loaded, the cell answers with the time left the guide itself knows; `null` without one:
 * the caller shows the cell's own time.
 */
internal fun LiveGuideCell.remainingTextOf(row: LiveChannelRow?): String? {
    if (!airing) return null
    val now = row?.now ?: return remainingText
    // By time, not by equality: a cell is cut at the edge of the guide's window and may take in a hole of up to a minute.
    val shared = minOf(end, now.end) - maxOf(start, now.start)
    return if (shared > 60_000) row.remainingText ?: remainingText else remainingText
}
