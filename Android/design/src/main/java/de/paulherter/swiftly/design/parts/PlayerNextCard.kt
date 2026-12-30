// Twin of Parts/PlayerNextCard.swift: the next-episode card of the player: one glass card, the still and two lines on top, two pills
// under them. Glass only through `swiftlyGlass`. The still itself is drawn by the player (it zooms into the picture when the next
// episode starts), so the card leaves its space free.
//
// iOS -> Android: `Text` arguments are plain strings; `fill` takes epoch milliseconds (`(Long) -> Float`, like the skip pill); the icon of
// the play pill comes from the menu look (`LocalSwiftlyMenuLook`), as the Swift part reads `swiftlyMenuLook`. The countdown always
// sweeps (the Swift card uses `SkipPillFill` for Reduce Motion too).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape

object SwiftlyPlayerNextCard {
    /** The card's height: its content fixes it. */
    val height: Float
        get() = SwiftlyPending.playerNextPad * 3 + SwiftlyPending.playerNextThumbHeight + SwiftlyPlayerTheme.pillHeight

    /** The card's width between the page margins of a screen: its own, less only where the screen is narrower. */
    fun width(safeWidth: Float, page: Float): Float = minOf(SwiftlyPending.playerNextWidth, safeWidth - 2 * page).coerceAtLeast(0f)

    /** The glyph of the play pill. */
    internal const val playGlyph = 16f // PlayerNextCard.swift:55
}

/**
 * The next-episode card. [endLabel] is the quiet pill ("Abspann": stay with the credits); [playLabel] the filled pill ("In 10 s":
 * start now), [playHint] its spoken value. [fill]: how much of the countdown has run at an epoch time in ms (0..1); `null` without
 * a countdown.
 */
@Composable
fun SwiftlyPlayerNextCard(
    kicker: String,
    title: String,
    endLabel: String,
    playLabel: String,
    playHint: String,
    fill: ((Long) -> Float)?,
    onEnd: () -> Unit,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val pad = SwiftlyPending.playerNextPad
    val look = LocalSwiftlyMenuLook.current
    val capsule = RoundedCornerShape(percent = 50)
    val pill = SwiftlyPlayerTheme.pillHeight
    Column(
        modifier
            .width(SwiftlyPending.playerNextWidth.dp)
            .swiftlyGlass(SwiftlyGlass.Level.Menue, smoothRoundedShape(SwiftlyPending.playerNextRadius.dp), overPicture = true)
            .padding(pad.dp),
        verticalArrangement = Arrangement.spacedBy(pad.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(pad.dp), verticalAlignment = Alignment.CenterVertically) {
            // The still is drawn by the player over this space.
            Spacer(Modifier.size(SwiftlyPending.playerNextThumbWidth.dp, SwiftlyPending.playerNextThumbHeight.dp))
            Column(Modifier.weight(1f)) {
                BasicText(
                    kicker, style = partFont(SwiftlyPending.playerNextKicker).copy(color = SwiftlyPending.playerSheetDim.color),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                BasicText(
                    title, style = partFont(SwiftlyPending.playerNextTitle).copy(color = SwiftlyTokens.Colors.textOnGlass.color),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp)) {
            Box(
                Modifier
                    .weight(1f).height(pill.dp)
                    .pressTap(PressKind.Standard, onClick = onEnd)
                    .clip(capsule)
                    .background(SwiftlyPending.playerSheetFillQuiet.color, capsule),
                contentAlignment = Alignment.Center,
            ) {
                BasicText(
                    endLabel, style = partFont(SwiftlyPending.playerNextPill).copy(color = SwiftlyTokens.Colors.textOnGlass.color),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            Box(
                Modifier
                    .weight(1f).height(pill.dp)
                    .pressTap(PressKind.Standard, onClick = onPlay)
                    .semantics { stateDescription = playHint }
                    .clip(capsule)
                    .background(SwiftlyPending.playerNextPillFill.color, capsule),
                contentAlignment = Alignment.Center,
            ) {
                if (fill != null) SwiftlySkipPillFill(fill, SwiftlyTokens.Colors.baseWhite.color, stepped = false)
                Row(
                    Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyPlayerTheme.pillGlyphGap.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DrawGlyph(look.icon("play.fill", SwiftlyPlayerNextCard.playGlyph), SwiftlyPlayerNextCard.playGlyph.dp, SwiftlyPending.playerNextPillInk.color)
                    BasicText(
                        playLabel,
                        style = partFont(SwiftlyPending.playerNextPill).copy(color = SwiftlyPending.playerNextPillInk.color, fontFeatureSettings = "tnum"),
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
