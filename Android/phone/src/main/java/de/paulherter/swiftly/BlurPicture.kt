package de.paulherter.swiftly

import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import de.paulherter.swiftly.rustcore.blurPixels
import java.nio.ByteBuffer

/** The BlurHash stand-ins of the pictures (`BlurFill.decoded` on iOS): the core decodes a hash once, a page opened again has it at once. */
internal object BlurPicture {
    private val decoded = LruCache<String, ImageBitmap>(256)

    /** The hash as a picture of 32 x 18, small enough to be decoded while the page is composed; `null` for a hash that is not valid. */
    fun of(hash: String): ImageBitmap? {
        decoded[hash]?.let { return it }
        val pixels = blurPixels(hash, 32u, 18u) ?: return null
        // The core's rows are RGBA, which is also how `ARGB_8888` lies in memory.
        val made = Bitmap.createBitmap(pixels.width.toInt(), pixels.height.toInt(), Bitmap.Config.ARGB_8888)
            .apply { copyPixelsFromBuffer(ByteBuffer.wrap(pixels.rgba)) }.asImageBitmap()
        decoded.put(hash, made)
        return made
    }
}

@Composable
internal fun rememberBlurPicture(hash: String?): ImageBitmap? = remember(hash) { hash?.let(BlurPicture::of) }
