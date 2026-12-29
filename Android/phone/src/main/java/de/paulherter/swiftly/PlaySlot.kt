package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.referentialEqualityPolicy

/**
 * What is asked to play, and which request a player has already taken.
 *
 * A closing player still fades while the page behind it takes presses again. **Every press is a request of its own, also for
 * the same title**, and the end of a player takes away only the request it showed: before, it cleared whatever stood here,
 * and "Play" pressed during the fade was lost (F-614).
 */
internal class PlaySlot {
    /** By identity: the same title pressed again is a new request, though both are equal. */
    val play = mutableStateOf<PlayRequest?>(null, referentialEqualityPolicy())
    @Volatile var handedOver: PlayRequest? = null
    @Volatile var point: PlayRequest? = null

    /** `true` once per request: the caller opens the player for it. */
    fun handOver(request: PlayRequest?): Boolean {
        if (request == null || request === handedOver) return false
        handedOver = request
        point = null
        return true
    }

    /** The player that shows [shown] stands at [at]. One that is no longer asked for changes nothing. */
    fun playing(shown: PlayRequest, at: PlayRequest) {
        if (play.value == shown) point = at
    }

    /** The player that showed [mine] is gone; a newer request stays and keeps what belongs to it. */
    fun closed(mine: PlayRequest?) {
        if (handedOver === mine) handedOver = null
        if (play.value !== mine) return
        play.value = null
        point = null
    }

    /** The account leaves: a request no player has taken yet does not open under the next one. */
    fun dropWaiting() {
        if (play.value !== handedOver) play.value = null
    }
}

/** An effect's key that restarts for every new object, also an equal one (keys compare with `equals`). */
internal class ByIdentity(private val of: Any?) {
    override fun equals(other: Any?) = other is ByIdentity && of === other.of
    override fun hashCode() = System.identityHashCode(of)
}

/** May a closing player end the media session the app shows? Not when the next film's stands there already. */
internal fun endsMediaSession(shown: Any?, own: Any?): Boolean = shown == null || shown == own
