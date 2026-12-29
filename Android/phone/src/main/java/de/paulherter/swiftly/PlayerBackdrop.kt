package de.paulherter.swiftly

import coil3.request.ImageRequest
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.BoxWithConstraints
import android.content.Context
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import coil3.SingletonImageLoader
import coil3.toBitmap
import de.paulherter.swiftly.design.SwiftlyTokens

/** The width of the backdrop copy: a small picture scaled up has nothing fine left for the blur to smear (and stands for the blur before Android 12). */
private const val BACKDROP_COPY_WIDTH = 64

/**
 * The first picture of a title that the image memory already holds, in any size (iOS `playerBackdropStand`): the Home tile's, the grid
 * tile's, the poster. Memory only, no request: it is drawn in the very first frame of the player. A landscape picture wins over a poster.
 */
internal fun titleBackdropCopy(context: Context, id: String): Bitmap? {
    if (id.isEmpty()) return null
    val cache = SingletonImageLoader.get(context).memoryCache ?: return null
    val mine = cache.keys.filter { it.key.contains("/Items/$id/Images/") }
    val key = mine.firstOrNull { it.key.contains("/Images/Backdrop") || it.key.contains("/Images/Thumb") } ?: mine.firstOrNull() ?: return null
    val image = cache[key]?.image ?: return null
    if (image.width <= 0 || image.height <= 0) return null
    return runCatching { image.toBitmap(BACKDROP_COPY_WIDTH, maxOf(1, BACKDROP_COPY_WIDTH * image.height / image.width)) }.getOrNull()
}

/** PlayerBackdrop.swift: the picture's share of the frame, wider than it so the blur has no edge at the sides. */
private const val BACKDROP_WIDTH = 1.3f
private const val BACKDROP_HEIGHT = 0.62f
/** The height of the picture asked for when the memory holds none of the title (PlayerScreen.swift `backdropURL`). */
private const val BACKDROP_PICTURE_HEIGHT = 320

/**
 * What the player shows from its first frame until the video has one (iOS `PlayerBackdrop` under the start veil): black, the title's
 * picture blurred over the upper part and dimmed, running out into the page ground. A picture the memory already holds stands in
 * frame 1; without one the server gives [wide] (a landscape address the caller has) or the title's landscape picture, and the poster
 * where it has none (`landscapeImageURL ?? imageURL`), which dissolves in.
 */
@Composable
internal fun PlayerBackdrop(id: String, modifier: Modifier = Modifier, wide: String? = null) {
    val context = LocalContext.current
    val copy = remember(id) { titleBackdropCopy(context, id) }
    val sigma = with(LocalDensity.current) { SwiftlyTokens.Blur.genreImage.radius.dp.toPx() }
    // RenderEffect takes a radius and blurs with sigma = 0.57735 * radius + 0.5; the token is the sigma.
    val radius = with(LocalDensity.current) { ((sigma - 0.5f) / 0.57735f).coerceAtLeast(0.1f).toDp() }
    BoxWithConstraints(modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color).clipToBounds()) {
        val picture = Modifier.align(Alignment.TopCenter).requiredSize(maxWidth * BACKDROP_WIDTH, maxHeight * BACKDROP_HEIGHT)
            .blur(radius, BlurredEdgeTreatment.Unbounded)
        if (copy != null) Image(copy.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop,
                                filterQuality = FilterQuality.High, modifier = picture)
        else {
            val poster = remember(id) { (context.applicationContext as SwiftlyApplication).rk.itemImage(id, null, BACKDROP_PICTURE_HEIGHT) }
            var noLandscape by remember(id, wide) { mutableStateOf(false) }
            val address = if (noLandscape) poster else wide ?: poster?.replaceFirst("/Images/Primary", "/Images/Backdrop")
            if (address != null) FadingPicture(remember(address) { ImageRequest.Builder(context).data(address).size(BACKDROP_COPY_WIDTH).build() }, picture,
                                               onMissing = { noLandscape = true })
        }
        Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.surfaceOverlay.color))
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(
            0.35f to Color.Transparent, 0.8f to SwiftlyTokens.Colors.surfaceBase.color)))
    }
}
