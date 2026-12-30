// Twin of Parts/SupportFan.swift: the fan of look icons that stands for "Support Swiftly" everywhere: five real icons, the app's own
// in the middle. One part, two places it can lie. Model-free: pictures go in, the order from back to front and the angles are the part's.
//
// iOS -> Android: an `Image` is a picture slot (`SwiftlyIconPicture`). There is no pointer on the touch devices, so `open` is left out.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.delay
import kotlin.math.abs

/** An app icon as the app draws it, filling the modifier it is given. */
typealias SwiftlyIconPicture = @Composable (Modifier) -> Unit

/** Shares of the side: the corner as on the home screen, the shadow's reach. */
private const val tileCorner = 0.235f
private const val tileHairline = 0.17f
private const val tileShade = 0.6f

/** **An app icon drawn as an icon**: its corner, its hairline and its shadow, all in the ratio of its size. [light] below 1 darkens it. */
@Composable
fun SwiftlyIconTile(picture: SwiftlyIconPicture, size: Float, modifier: Modifier = Modifier, light: () -> Float = { 1f }) {
    val shape = smoothRoundedShape((size * tileCorner).dp)
    val black = SwiftlyTokens.Colors.baseBlack.color
    val shade = black.copy(alpha = tileShade)
    Box(
        modifier.size(size.dp).shadow((size * 0.1f).dp, shape, clip = false, ambientColor = shade, spotColor = shade).clip(shape)
            .drawWithContent {
                drawContent()
                val dark = 1f - light()
                if (dark > 0f) drawRect(black.copy(alpha = dark))
            }
            .border(0.5.dp, SwiftlyTokens.Colors.baseWhite.color.copy(alpha = tileHairline), shape),
    ) { picture(Modifier.fillMaxSize()) }
}

/** Where the fan lies. */
enum class SwiftlyIconFanPlace {
    /** It rises out of the lower edge of the card that clips it. Only in the hint on the home page. */
    Edge,
    /** Every icon whole, the middle of the fan on the middle of the row. Every row "Support Swiftly". */
    Centred,
}

/** How one icon of the fan stands: [x] and [y] in shares of the icon's size. */
internal data class SwiftlyFanPose(val x: Float = 0f, val y: Float = 0f, val turn: Float = 0f, val scale: Float = 1f)

object SwiftlyIconFanMetric {
    /** The icon's side. */
    fun icon(place: SwiftlyIconFanPlace, wide: Boolean): Float = when (place) {
        SwiftlyIconFanPlace.Edge -> if (wide) 76f else 64f
        SwiftlyIconFanPlace.Centred -> 42f
    }

    /** The room the fan takes in its card or row. */
    fun room(place: SwiftlyIconFanPlace, wide: Boolean): Size = when (place) {
        SwiftlyIconFanPlace.Edge -> if (wide) Size(220f, 96f) else Size(190f, 78f)
        SwiftlyIconFanPlace.Centred -> Size(122f, 52f)
    }

    /** The poses from left to right; the middle one is the last to be drawn. */
    internal fun poses(place: SwiftlyIconFanPlace, dealt: Boolean): List<SwiftlyFanPose> = when {
        place == SwiftlyIconFanPlace.Centred ->
            mirrored(SwiftlyFanPose(0.78f, 0.07f, 14f, 0.74f), SwiftlyFanPose(0.44f, 0.02f, 7f, 0.87f), SwiftlyFanPose())
        !dealt -> mirrored(SwiftlyFanPose(y = 0.2f, scale = 0.8f), SwiftlyFanPose(y = 0.2f, scale = 0.8f), SwiftlyFanPose(y = 0.24f))
        else -> mirrored(SwiftlyFanPose(0.68f, 0.06f, 20f, 0.78f), SwiftlyFanPose(0.38f, 0.01f, 10f, 0.89f), SwiftlyFanPose())
    }

    private fun mirrored(outer: SwiftlyFanPose, inner: SwiftlyFanPose, middle: SwiftlyFanPose): List<SwiftlyFanPose> {
        fun left(p: SwiftlyFanPose) = p.copy(x = -p.x, turn = -p.turn)
        return listOf(left(outer), left(inner), middle, inner, outer)
    }
}

/**
 * **Five look icons in a fan.** `Edge` opens once when it comes on screen; `Centred` stands still.
 * @param icons five pictures from left to right; the third is the app's own icon.
 */
@Composable
fun SwiftlyIconFan(icons: List<SwiftlyIconPicture>, place: SwiftlyIconFanPlace, modifier: Modifier = Modifier, wide: Boolean = false) {
    val reduce = LocalReduceMotion.current
    val size = SwiftlyIconFanMetric.icon(place, wide)
    val room = SwiftlyIconFanMetric.room(place, wide)
    var dealt by remember { mutableStateOf(place == SwiftlyIconFanPlace.Centred || reduce) }
    LaunchedEffect(Unit) { if (!dealt) { delay(SwiftlyMotion.Support.dealWait); dealt = true } }
    val opened by animateFloatAsState(if (dealt) 1f else 0f, SwiftlyMotion.Support.deal(), label = "fan")
    val shut = SwiftlyIconFanMetric.poses(place, dealt = false)
    val open = SwiftlyIconFanMetric.poses(place, dealt = true)
    // From the edge the icons turn around a point under the card, in a row around their own middle.
    val pivot = if (place == SwiftlyIconFanPlace.Edge) TransformOrigin(0.5f, 1.3f) else TransformOrigin.Center
    val lower = if (place == SwiftlyIconFanPlace.Edge) room.height * 0.12f else 0f
    Box(modifier.size(room.width.dp, room.height.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
        icons.take(5).forEachIndexed { i, icon ->
            val from = shut[i]
            val to = open[i]
            SwiftlyIconTile(
                icon, size,
                Modifier.zIndex(2f - abs(i - 2)).graphicsLayer {
                    fun at(a: Float, b: Float) = a + (b - a) * opened
                    transformOrigin = pivot
                    val s = at(from.scale, to.scale)
                    scaleX = s; scaleY = s
                    rotationZ = at(from.turn, to.turn)
                    translationX = at(from.x, to.x) * size * density
                    translationY = (at(from.y, to.y) * size + lower) * density
                }.requiredSize(size.dp),
            )
        }
    }
}
