package de.paulherter.swiftly

/**
 * **The end of a film that stays open in the player** (iOS `PlayerScreen` + `CorePlaybackBackend`): the file has ended, the
 * controls stand with Play, the session stays open until the close reports it.
 *
 * - [standsAtEnd]: the tick puts the player at its end once, when the file ended and no next episode follows.
 * - [playFrom]: Play at the end starts the film over (iOS `resume`: `if ended { reload(at: 0) }`); Media3 stands in
 *   STATE_ENDED there and a plain play() does nothing.
 * - [playingClears]: once the engine plays again (Play, or a step back that went on from there) the end is over and the
 *   next end counts anew.
 */
internal object FilmEnd {
    fun standsAtEnd(fileEnded: Boolean, hasNext: Boolean, shown: Boolean): Boolean = fileEnded && !hasNext && !shown

    /** Where Play starts: 0 at the end of the file, `null` to play on from where it stands. */
    fun playFrom(fileEnded: Boolean): Double? = if (fileEnded) 0.0 else null

    fun playingClears(fileEnded: Boolean, shown: Boolean): Boolean = fileEnded || shown
}
