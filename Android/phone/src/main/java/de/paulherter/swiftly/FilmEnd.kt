package de.paulherter.swiftly

/**
 * **The end of a title in the player.** When it ran out and nothing follows, the player closes by itself
 * (`KernRules.closesAtEnd`, the core's rule). What is left here is a player that stands at the end all the same: a stream
 * that broke off, or a group whose next episode someone still has to pick.
 *
 * - [standsAtEnd]: the tick brings the controls up once, so the last picture offers Play and the way out.
 * - [playFrom]: Play at the end starts the title over (iOS `resume`: `if ended { reload(at: 0) }`); Media3 stands in
 *   STATE_ENDED there and a plain play() does nothing.
 * - [playingClears]: once the engine plays again (Play, or a step back that went on from there) the end is over and the
 *   next end counts anew.
 */
internal object FilmEnd {
    /** [keptOpen]: a menu or the marker is in front; the controls wait until it is gone. */
    fun standsAtEnd(fileEnded: Boolean, hasNext: Boolean, shown: Boolean, keptOpen: Boolean): Boolean = fileEnded && !hasNext && !shown && !keptOpen

    /** Where Play starts: 0 at the end of the file, `null` to play on from where it stands. */
    fun playFrom(fileEnded: Boolean): Double? = if (fileEnded) 0.0 else null

    fun playingClears(fileEnded: Boolean, shown: Boolean): Boolean = fileEnded || shown
}
