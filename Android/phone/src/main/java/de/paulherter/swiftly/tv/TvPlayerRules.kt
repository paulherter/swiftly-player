package de.paulherter.swiftly.tv

/** The film player's times on TV (tvOS `PlayerScreen`). */
internal object TvPlayerRules {
    /** The controls leave by themselves after this long without a key. */
    const val CONTROLS_STAY_MS = 8000L
    /** A short hint above the bar. */
    const val HINT_MS = 4000L
    /** The ring over a standing picture: a jump always stalls for a moment, and a ring at every key is worse than none. */
    const val STALL_MS = 900L
    /** A held Left or Right counts only when the picture had been there this long as the key went down. */
    const val HOLD_AFTER_PICTURE_MS = 1500L

    /**
     * Whether a hold of Left or Right may seek. Right after a title opened, a thumb resting on the remote stopped the film without anyone
     * meaning to. [pressedAt] and [pictureAt] on the same clock; no picture yet: no.
     */
    fun holdMaySeek(pressedAt: Long, pictureAt: Long?): Boolean = pictureAt != null && pressedAt - pictureAt > HOLD_AFTER_PICTURE_MS

    /** The chapter piece that stands up: the one being sought, or the one playing while the bar has the focus; -1: none. */
    fun pieceRaised(seeks: Boolean, focused: Boolean, piece: () -> Int): Int = if (seeks || focused) piece() else -1
}
