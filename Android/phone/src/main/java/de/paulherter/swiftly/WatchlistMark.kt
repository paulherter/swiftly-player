package de.paulherter.swiftly

/**
 * **Whether the title is on the watchlist, as far as the page knows** (the core's `WatchlistState`; F-349): `null` until the server has
 * said it. A stored copy ([seed]) is only a guess, so the button rests without a mark and a press does nothing; before, the press sent
 * "remember" for a title that was on the list already. Once the first load is over without an answer ([answered]) the stored copy counts.
 */
internal fun watchlistMark(present: Boolean, seed: Boolean, answered: Boolean, marked: Boolean): Boolean? =
    if (present && (!seed || answered)) marked else null

/** What a press on the watchlist button asks for; `null`: nothing yet. */
internal fun watchlistPress(mark: Boolean?): Boolean? = mark?.not()
