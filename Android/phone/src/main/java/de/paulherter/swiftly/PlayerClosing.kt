package de.paulherter.swiftly

/** From this share on the server counts a title as watched (`READY_SHARE` in the core's player). */
private const val WATCHED_SHARE = 0.9

/**
 * **The place to report when the player closes** (`closing_of` in the core's player, which this player does not run through). A stream
 * that broke off, or a jump that never brought a picture, must not mark the title as watched: near the end the place counts where it
 * last really played ([seen]).
 */
internal fun closingPoint(at: Double, duration: Double, broken: Boolean, seen: Double): Double =
    if (broken && duration > 0 && at / duration >= WATCHED_SHARE) minOf(seen, at) else at

/**
 * **May the loading screen go?** (F-307) The core answers "gone" once, also by its time limit alone. A failed start stays on its page
 * until something really plays; [owed]: that one answer came while it stood there, so from then on only a picture or a running clock counts.
 */
internal fun veilLifts(answered: Boolean, owed: Boolean, failed: Boolean, plays: Boolean): Boolean =
    if (failed || owed) (answered || owed) && plays else answered
