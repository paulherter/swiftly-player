package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import coil3.compose.AsyncImagePainter
import coil3.decode.DataSource
import coil3.request.ImageRequest
import coil3.request.crossfade
import de.paulherter.swiftly.design.parts.SwiftlyPictureFade

/**
 * A server picture that fills its place (`Picture` on iOS): one from the picture memory stands at once, one that has to be loaded
 * dissolves once over its stand-in with [SwiftlyPictureFade]. [model] is an address or a finished [ImageRequest].
 */
@Composable
internal fun FadingPicture(model: Any?, modifier: Modifier = Modifier, alignment: Alignment = Alignment.Center,
                           colorFilter: ColorFilter? = null, contentDescription: String? = null, onMissing: () -> Unit = {}) {
    val context = LocalContext.current
    // Coil's own fade is off: it is linear, and two fades on top of each other would dim the picture.
    val request = remember(model, context) {
        (if (model is ImageRequest) model.newBuilder(context) else ImageRequest.Builder(context).data(model)).crossfade(0).build()
    }
    val fade = remember(request, alignment) { PictureArrival(alignment) }
    ServerPicture(model = request, contentDescription = contentDescription, modifier = modifier, transform = fade, onMissing = onMissing,
        alignment = alignment, contentScale = ContentScale.Crop, colorFilter = colorFilter)
}

/** Hands the loaded picture on with its dissolve; remembers the stand-in the request showed until then. */
private class PictureArrival(private val alignment: Alignment) : (AsyncImagePainter.State) -> AsyncImagePainter.State {
    private var stand: Painter? = null

    override fun invoke(state: AsyncImagePainter.State): AsyncImagePainter.State = when (state) {
        is AsyncImagePainter.State.Loading -> { stand = state.painter; state }
        is AsyncImagePainter.State.Success ->
            if (state.result.dataSource == DataSource.MEMORY_CACHE) state
            else state.copy(painter = SwiftlyPictureFade(stand, state.painter, ContentScale.Crop, alignment)).also { stand = null }
        else -> state
    }
}
