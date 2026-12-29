package de.paulherter.swiftly

import de.paulherter.swiftly.design.SwiftlyVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

/** What stands over the picture while the stream holds (iOS `holdLayer`, the core's `Stall`). */
internal enum class PlayerHold { NOTHING, LOADER, HINT }

/** The core's `STALL_LOADER_SECONDS`: a plain jump lands within it, so the loader does not flicker on every jump. */
internal const val HOLD_LOADER_MS = 400L
/** The core's `STALL_HINT_SECONDS`: only then does the message join the loader. */
private const val HOLD_HINT_MS = 8_000L
/** From the top of the loader to the message below it (iOS `Theme.stallHintGap`). */
private val holdHintGap = 58.dp
private val holdLoader = 34.dp
/** The nearest the message comes to the screen's middle: clear of the loader and of the skip buttons beside it. */
private val holdHintNear = 32.dp

/**
 * Whether the player holds with the picture up: it buffers although it should play, the stream is rebuilt, or the next episode is on its
 * way. Before the first picture the start veil has its own loader, and a live channel its own page (iOS: `if !isLive, firstImagePresent`).
 */
internal fun playerWaits(pictureUp: Boolean, live: Boolean, smallWindow: Boolean, card: Boolean, restoring: Boolean, switches: Boolean,
                         running: Boolean, buffers: Boolean): Boolean =
    pictureUp && !live && !smallWindow && !card && (restoring || switches || (running && buffers))

/** The steps of one hold: nothing, after a moment the loader, and with [mayHint] after eight seconds the message. */
@Composable
internal fun rememberPlayerHold(waits: Boolean, mayHint: Boolean): PlayerHold {
    var hold by remember { mutableStateOf(PlayerHold.NOTHING) }
    LaunchedEffect(waits, mayHint) {
        if (!waits) { hold = PlayerHold.NOTHING; return@LaunchedEffect }
        if (hold == PlayerHold.NOTHING) { delay(HOLD_LOADER_MS); hold = PlayerHold.LOADER }
        if (!mayHint) { hold = PlayerHold.LOADER; return@LaunchedEffect }
        delay(HOLD_HINT_MS - HOLD_LOADER_MS); hold = PlayerHold.HINT
    }
    return hold
}

/**
 * **The loader in place of play/pause, the message clear of every button** (iOS `holdLayer` + `connectionHint`). The transport hides its
 * play symbol meanwhile (`waiting`), so nothing lies on anything.
 *
 * The message stands below the loader, nearer to it where the timeline and the pills ([below]: their height from the screen's bottom edge)
 * leave less room. Where even that is not enough, it stands above the loader.
 */
@Composable
internal fun PlayerHoldLayer(hold: PlayerHold, below: Dp) {
    SwiftlyVisibility(hold != PlayerHold.NOTHING, Modifier.fillMaxSize(), enter = fadeIn(tween(200)), exit = fadeOut(tween(200))) {
        Box(Modifier.fillMaxSize()) { Loader(Modifier.align(Alignment.Center).testTag("player-hold-loader"), size = holdLoader) }
    }
    SwiftlyVisibility(hold == PlayerHold.HINT, Modifier.fillMaxSize(), enter = fadeIn(tween(200)), exit = fadeOut(tween(200))) {
        Layout(content = { ConnectionHint() }) { parts, room ->
            val hint = parts.first().measure(Constraints(maxWidth = room.maxWidth))
            val fromCentre = (holdHintGap - holdLoader / 2).roundToPx()
            val centre = room.maxHeight / 2
            // On a low screen it moves up towards the loader first, as far as the skip buttons' lower edge.
            val top = minOf(centre + fromCentre, room.maxHeight - below.roundToPx() - hint.height)
            val fits = top >= centre + holdHintNear.roundToPx()
            layout(room.maxWidth, room.maxHeight) {
                hint.place((room.maxWidth - hint.width) / 2, if (fits) top else centre - fromCentre - hint.height)
            }
        }
    }
}

/** Not an error but an intermediate state, so quiet and without a button. It goes by itself when the stream runs again
 * (`connectionHint` on iOS and tvOS). [Theme] has the TV's type on a TV; the spacings are the same in dp. */
@Composable
internal fun ConnectionHint(corner: Dp = Theme.corner) {
    Column(Modifier.testTag("player-hold-hint").clip(smoothRoundedShape(corner)).background(SwiftlyPending.scrimNotice.color)
            .padding(horizontal = SwiftlyTokens.Spacing.xl.dp, vertical = SwiftlyTokens.Spacing.rowPadH.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.railTitle.dp)) {
        Text(translated("Verbindung unterbrochen"), style = Theme.listTitle.copy(textAlign = TextAlign.Center), color = Theme.font)
        Text(translated("Läuft weiter, sobald das Netz zurück ist."), style = Theme.small.copy(textAlign = TextAlign.Center), color = Theme.fontQuiet)
    }
}
