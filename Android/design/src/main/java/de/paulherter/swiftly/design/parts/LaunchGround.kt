// Twin of `LaunchGround` in Sources/Shared/LaunchEntrance.swift: the launch picker's ground. A slow wall of the server's covers (or,
// with nothing stored, Swiftly colour fields), drawn small once: cells of pictures, one wide Gaussian blur, kept as a tiny file so a
// cold start has it in the first frame. The view upscales that one image; the only things that move are its slow drift and the
// opacity. The tiny picture is blurred on the CPU, so it looks the same on every Android version.
package de.paulherter.swiftly.design.parts

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import java.io.File
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.roundToInt

/** The strengths of the ground's layers. */
private const val scrimShare = 0.55f
private const val glowShare = 0.5f
/** The wall is 30 % larger than the screen: room for the drift on every side. */
private const val wallScale = 1.3f
private const val driftShare = 0.11f
private const val driftAcrossMs = 38_000
private const val driftDownMs = 52_000
private val driftEasing = CubicBezierEasing(0.42f, 0f, 0.58f, 1f)

/**
 * The ground. [entered]: wall and glow come in over the plain [ground] the launch screen already shows; [out]: the whole ground
 * dissolves (`LaunchTiming.groundStart`). [glow] is the look's soft glow.
 */
@Composable
internal fun LaunchGround(
    picture: ImageBitmap, ground: Color, entered: Boolean, out: Boolean, modifier: Modifier = Modifier, glow: @Composable BoxScope.() -> Unit,
) {
    val shown = launchValue(entered, SwiftlyMotion.spec(SwiftlyMotion.Role.Sheet), cuts = true)
    val gone = launchValue(out, SwiftlyMotion.spec(SwiftlyMotion.Role.Sheet), LaunchTiming.groundStart)
    val scrim = SwiftlyTokens.Colors.scrimMenu
    Box(modifier.fillMaxSize().graphicsLayer { alpha = 1f - gone.value.coerceIn(0f, 1f) }) {
        Box(Modifier.fillMaxSize().background(ground))
        Box(Modifier.fillMaxSize().clipToBounds().graphicsLayer { alpha = shown.value.coerceIn(0f, 1f) * LaunchGroundImage.wallOpacity }) {
            Wall(picture)
        }
        Box(Modifier.fillMaxSize().background(scrim.color(alpha = scrim.alpha * scrimShare)))
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = shown.value.coerceIn(0f, 1f) * glowShare }, content = glow)
    }
}

/** The wall as one layer, drifting slowly on two unequal, returning moves. Reduce Motion: it stands. */
@Composable
private fun Wall(picture: ImageBitmap) {
    val drift = if (LocalReduceMotion.current) null else {
        val run = rememberInfiniteTransition(label = "launchWall")
        run.animateFloat(-driftShare, driftShare, infiniteRepeatable(tween(driftAcrossMs, easing = driftEasing), RepeatMode.Reverse), label = "across") to
            run.animateFloat(-driftShare, driftShare, infiniteRepeatable(tween(driftDownMs, easing = driftEasing), RepeatMode.Reverse), label = "down")
    }
    Image(
        picture, null,
        Modifier.fillMaxSize().graphicsLayer {
            scaleX = wallScale
            scaleY = wallScale
            translationX = (drift?.first?.value ?: 0f) * size.width
            translationY = (drift?.second?.value ?: 0f) * size.height
        },
        contentScale = ContentScale.Crop,
    )
}

/** The wall's tiny picture: made once from covers or colours, stored for the next cold start. */
object LaunchGroundImage {
    /** How many covers the wall holds (3 columns x 4 rows of cells). */
    const val cells = 12
    /** The wall's strength over the plain ground: dark. */
    const val wallOpacity = 0.7f
    const val width = 90
    const val height = 192
    private const val columns = 3
    private const val rows = 4
    /** Wide enough that no edge or letter survives. */
    private const val blurSigma = 6f
    private const val base = 0xFF0A0A0D.toInt()

    fun stored(file: File): Bitmap? = runCatching { if (file.isFile) BitmapFactory.decodeFile(file.path) else null }.getOrNull()

    fun store(picture: Bitmap, file: File) {
        runCatching {
            val fresh = File(file.path + ".tmp")
            fresh.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
            fresh.renameTo(file)
        }
    }

    private fun canvas(): Pair<Bitmap, Canvas> {
        val picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        return picture to Canvas(picture).apply { drawColor(base) }
    }

    /** The covers as a wall; `null` without one. [images] must be readable (no hardware bitmaps). */
    fun make(images: List<Bitmap>): Bitmap? {
        if (images.isEmpty()) return null
        val (picture, canvas) = canvas()
        val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
        val cellWidth = width.toFloat() / columns
        val cellHeight = height.toFloat() / rows
        for (index in 0 until cells) {
            val column = index % columns
            val image = images[index % images.size]
            // Every other column sits half a cell lower: a wall, not a grid.
            val top = (index / columns) * cellHeight + if (column % 2 == 1) cellHeight / 2 else 0f
            val cell = RectF(column * cellWidth, top, (column + 1) * cellWidth, top + cellHeight)
            val scale = max(cellWidth / image.width, cellHeight / image.height)
            val w = image.width * scale / 2
            val h = image.height * scale / 2
            canvas.save()
            canvas.clipRect(cell.left + 1, cell.top + 1, cell.right - 1, cell.bottom - 1)
            canvas.drawBitmap(image, null, RectF(cell.centerX() - w, cell.centerY() - h, cell.centerX() + w, cell.centerY() + h), paint)
            canvas.restore()
        }
        return blurred(picture)
    }

    /** Nothing stored (no server yet, no pictures, first launch): colour fields under the same blur. */
    fun fields(colors: List<Color>): Bitmap {
        val (picture, canvas) = canvas()
        fieldSpots.forEachIndexed { index, (x, y, reach) ->
            val color = colors[index % colors.size]
            val radius = reach * width
            val paint = Paint(Paint.ANTI_ALIAS_FLAG)
            paint.shader = RadialGradient(x * width, y * height, radius, color.toArgb(), color.copy(alpha = 0f).toArgb(), Shader.TileMode.CLAMP)
            canvas.drawCircle(x * width, y * height, radius, paint)
        }
        return blurred(picture)
    }

    /** Centre (shares of width and height, from the top) and radius (share of the width). */
    private val fieldSpots = listOf(
        Triple(0.2f, 0.15f, 0.7f), Triple(0.85f, 0.35f, 0.65f), Triple(0.3f, 0.6f, 0.7f), Triple(0.8f, 0.85f, 0.6f),
    )

    private fun blurred(picture: Bitmap): Bitmap {
        val pixels = IntArray(width * height)
        picture.getPixels(pixels, 0, width, 0, 0, width, height)
        picture.setPixels(blur(pixels, width, height, blurSigma), 0, width, 0, 0, width, height)
        return picture
    }

    /** A Gaussian blur of opaque pixels in two passes; the edge pixels continue outward, so the border stays as bright as the picture. */
    internal fun blur(pixels: IntArray, width: Int, height: Int, sigma: Float): IntArray {
        val reach = ceil(sigma * 3).toInt()
        val kernel = FloatArray(reach * 2 + 1) { val d = (it - reach).toFloat(); exp(-d * d / (2 * sigma * sigma)) }
        val sum = kernel.sum()
        for (i in kernel.indices) kernel[i] /= sum
        fun pass(source: IntArray, across: Boolean): IntArray = IntArray(source.size) { at ->
            val x = at % width
            val y = at / width
            var r = 0f
            var g = 0f
            var b = 0f
            for (i in kernel.indices) {
                val step = i - reach
                val pixel = if (across) source[y * width + (x + step).coerceIn(0, width - 1)] else source[(y + step).coerceIn(0, height - 1) * width + x]
                r += (pixel shr 16 and 0xFF) * kernel[i]
                g += (pixel shr 8 and 0xFF) * kernel[i]
                b += (pixel and 0xFF) * kernel[i]
            }
            (0xFF shl 24) or (r.roundToInt() shl 16) or (g.roundToInt() shl 8) or b.roundToInt()
        }
        return pass(pass(pixels, across = true), across = false)
    }
}
