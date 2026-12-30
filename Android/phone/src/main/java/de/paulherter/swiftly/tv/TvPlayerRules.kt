package de.paulherter.swiftly.tv

import android.view.KeyEvent

/** The film player's times on TV (tvOS `PlayerScreen`). */
internal object TvPlayerRules {
    /** The controls leave by themselves after this long without a key. */
    const val CONTROLS_STAY_MS = 8000L
    /** A short hint above the bar. */
    const val HINT_MS = 4000L
    /** A held Left or Right counts only when the picture had been there this long as the key went down. */
    const val HOLD_AFTER_PICTURE_MS = 1500L

    /**
     * Whether a hold of Left or Right may seek. Right after a title opened, a thumb resting on the remote stopped the film without anyone
     * meaning to. [pressedAt] and [pictureAt] on the same clock; no picture yet: no.
     */
    fun holdMaySeek(pressedAt: Long, pictureAt: Long?): Boolean = pictureAt != null && pressedAt - pictureAt > HOLD_AFTER_PICTURE_MS

    /** The chapter piece that stands up: the one being sought, or the one playing while the bar has the focus; -1: none. */
    fun pieceRaised(seeks: Boolean, focused: Boolean, piece: () -> Int): Int = if (seeks || focused) piece() else -1

    /**
     * Whether the film plays as far as the viewer asked, so that the next press of play/pause pauses. [wantsPlay] is what the engine was
     * told last, whoever told it; it stays `true` while the stream buffers or lands after a seek. At the end nothing plays any more, and
     * before the first picture only a film that already runs can be paused.
     */
    fun playsOn(pictureUp: Boolean, running: Boolean, wantsPlay: Boolean, atEnd: Boolean): Boolean = if (pictureUp) wantsPlay && !atEnd else running
}

/**
 * **Play and pause of the remote for the player on screen.** Compose hands a key only to what holds the focus and to its parents. For a
 * moment nothing does (a menu closes, a pill leaves, the bar comes back after a seek) and the press was lost. The activity asks here first.
 */
internal object TvPlayKeys {
    /** The player on screen; it takes every press and release of these keys. */
    var taker: ((KeyEvent) -> Boolean)? = null

    fun take(e: KeyEvent): Boolean = when (e.keyCode) {
        KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PAUSE -> taker?.invoke(e) ?: false
        else -> false
    }
}
