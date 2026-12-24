// Twin of Parts/GenreTile.swift: the genre tile of the idle Search page: a low wide tile, the genre's picture blurred flat under
// a dark veil (it only gives the colour, so no poster text competes with the name), the name bottom left. Model-free: the picture
// comes in as a slot, the name as a string. Put it in a column of a two-column grid; the click is the caller's (`Modifier.clickable`).
// With a [cover] (Music) a sharp cover of the genre stands at the trailing edge; [SwiftlyGenreCard] is the card: the cover fills
// the tile, the name bottom left on a dark fade, like the browse categories of Apple Music.
// Differs from iOS: the live blur is `Modifier.blur` (a RenderEffect, Android 12+; below it the picture stays sharp under the
// veil), the saturation is a colour matrix layer. A `prepared` picture (blurred once, off the main thread) skips both.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

object SwiftlyGenreTileRules {
    /** The tile's height, from the design (72). */
    const val height = 72f
    /** How much the picture is enlarged before it is blurred, so the blur's soft edge lies outside the tile (GenreTile.swift:24). */
    const val pictureScale = 1.4f
    /** The card's width to height, as the browse categories of Apple Music. */
    const val cardAspect = 1.5f
    /** The cover's side: the tile's height less the inset above and below. */
    val coverSide: Float get() = height - 2 * SwiftlyTokens.Spacing.sm
    // GenreTile.swift:106-107, 115-116, 66: the veil's strengths and the name's vertical padding.
    internal val veilStart = SwiftlyTokens.State.genreVeilStart
    internal val veilEnd = SwiftlyTokens.State.genreVeilEnd
    internal val cardFadeEnd = SwiftlyTokens.State.genreCardFadeEnd
    internal const val namePadV = 10f
}

/** A picture's colours turned down to [amount] (1 = unchanged), as a colour-matrix layer around the content. */
private fun Modifier.saturated(amount: Float): Modifier = if (amount == 1f) this else drawWithContent {
    val paint = Paint().apply { colorFilter = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(amount) }) }
    drawIntoCanvas { canvas ->
        canvas.saveLayer(Rect(0f, 0f, size.width, size.height), paint)
        drawContent()
        canvas.restore()
    }
}

@Composable
private fun GenreName(name: String) {
    val token = SwiftlyTokens.TypeScale.labelRowTitle
    CompositionLocalProvider(LocalTextStyle provides partText(token), LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color) {
        PartLabel(name, minScale = 0.8f, maxLines = 2)
    }
}

/**
 * The low tile. [prepared]: the picture is already blurred and saturated (made once, off the main thread, by the caller with
 * [SwiftlyGenreTileRules.pictureScale] in mind): it is only enlarged and laid down, no live blur pass per tile while scrolling.
 */
@Composable
fun SwiftlyGenreTile(
    name: String,
    modifier: Modifier = Modifier,
    prepared: Boolean = false,
    cover: (@Composable () -> Unit)? = null,
    picture: @Composable () -> Unit,
) {
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.tile.dp)
    SwiftlyFixedHeightType {
        // The name alone sizes the tile; the picture sits behind it. A picture with its own size (a decoded cover is taller
        // than the tile) in the same stack would push the name below the clipped edge.
        Box(
            modifier.fillMaxWidth().clip(shape)
                .semantics(mergeDescendants = true) { contentDescription = name; role = Role.Button },
        ) {
            Box(Modifier.matchParentSize().background(SwiftlyTokens.Colors.surfaceControl.color).clearAndSetSemantics { }) {
                val blurRadius = SwiftlyTokens.Blur.genreImage.radius
                val scaled = Modifier.fillMaxSize().graphicsLayer { scaleX = SwiftlyGenreTileRules.pictureScale; scaleY = SwiftlyGenreTileRules.pictureScale }
                if (prepared) {
                    Box(scaled) { picture() }
                } else {
                    Box(Modifier.fillMaxSize().saturated(SwiftlyTokens.Blur.genreImage.saturate).blur(blurRadius.dp)) { Box(scaled) { picture() } }
                }
                Box(
                    Modifier.fillMaxSize().background(
                        Brush.horizontalGradient(listOf(SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyGenreTileRules.veilStart), SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyGenreTileRules.veilEnd))),
                    ),
                )
            }
            Box(
                Modifier.heightIn(min = SwiftlyGenreTileRules.height.dp).fillMaxWidth()
                    .padding(
                        start = SwiftlyTokens.Spacing.md.dp,
                        end = (if (cover == null) SwiftlyTokens.Spacing.md else SwiftlyGenreTileRules.coverSide + SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.md).dp,
                        top = SwiftlyGenreTileRules.namePadV.dp, bottom = SwiftlyGenreTileRules.namePadV.dp,
                    ),
                contentAlignment = Alignment.BottomStart,
            ) { GenreName(name) }
            if (cover != null) {
                // Concentric with the tile: its 16 corner less the 8 inset.
                Box(
                    Modifier.align(Alignment.CenterEnd).padding(end = SwiftlyTokens.Spacing.sm.dp)
                        .size(SwiftlyGenreTileRules.coverSide.dp).clip(smoothRoundedShape(SwiftlyTokens.Radius.small.dp)).clearAndSetSemantics { },
                ) { cover() }
            }
        }
    }
}

/** The card (Music): the genre's cover fills the tile (sized by the caller to at least the tile's width, it is clipped to the tile). */
@Composable
fun SwiftlyGenreCard(name: String, modifier: Modifier = Modifier, cover: @Composable () -> Unit) {
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.tile.dp)
    SwiftlyFixedHeightType {
        Box(
            modifier.fillMaxWidth().aspectRatio(SwiftlyGenreTileRules.cardAspect).clip(shape)
                .background(SwiftlyTokens.Colors.surfaceControl.color)
                .semantics(mergeDescendants = true) { contentDescription = name; role = Role.Button },
        ) {
            Box(Modifier.matchParentSize().clearAndSetSemantics { }) { cover() }
            Box(
                Modifier.matchParentSize().background(
                    Brush.verticalGradient(0.5f to Color.Transparent, 1f to SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyGenreTileRules.cardFadeEnd)),
                ),
            )
            Box(Modifier.align(Alignment.BottomStart).padding(SwiftlyTokens.Spacing.md.dp)) { GenreName(name) }
        }
    }
}
