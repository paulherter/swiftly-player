package de.paulherter.swiftly

import androidx.compose.ui.graphics.graphicsLayer
import de.paulherter.swiftly.rustcore.imageToneColor
import de.paulherter.swiftly.rustcore.imageTonePoints
import de.paulherter.swiftly.rustcore.imageTones
import de.paulherter.swiftly.rustcore.moodMeshClassic
import de.paulherter.swiftly.rustcore.pictureTonesFromBlurhash
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Shader
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlin.math.roundToInt
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/**
 * Color from the image. Mirrors `Sources/Shared/ImageTone.swift` and `Sources/iOS/ImageMood.swift`.
 *
 * The math runs in the core (`AvComputation` in the package): the tones of an image and the
 * color at each position, including the fade-out in OKLab. What stays here is what only Android
 * can do: decode the image, hold the points as a small bitmap and stretch it smoothly over the
 * surface.
 *
 * A small bitmap stretched bilinearly, not a mesh like `MeshGradient`. `AvComputation.points`
 * samples the same continuous color densely (every ~17 dp on the phone); the GPU blends in
 * between. The anti-banding noise lies on top as on Apple.
 */
object ImageTone {
    /** Process-wide like `ImageTone.shared.known`, so a new page has the tone in its first frame. Bounded. */
    private val known = object : LinkedHashMap<String, List<Double>>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<Double>>?) = size > Limit
    }
    private const val Limit = 400
    private val ongoing = mutableMapOf<String, Deferred<List<Double>?>>()
    private val barrier = Any()
    /** Lives as long as the process, so a closed page does not cancel a computation another page needs. */
    private val section = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Non-blocking, so a new page can show the tone in its first frame. */
    fun remembered(image: String): List<Double>? = synchronized(barrier) { known[image] }

    /** The hues of a BlurHash, empty without one. */
    fun ofBlur(hash: String?): List<Double> = hash?.let { pictureTonesFromBlurhash(it) }.orEmpty()

    /** Up to five hues in degrees, by weight; empty if none can be derived. */
    suspend fun tones(context: Context, image: String): List<Double> {
        remembered(image)?.let { return it }
        val hostApp = context.applicationContext
        val task = synchronized(barrier) {
            known[image]?.let { return it }
            ongoing.getOrPut(image) { section.async { calculate(hostApp, image) } }
        }
        val result = task.await()
        // Only a picture that was really read is remembered (empty: it has no hue). One that did not load is asked for again,
        // else its page stayed without a glow until the app was closed.
        synchronized(barrier) { if (result != null) known[image] = result; ongoing.remove(image) }
        return result.orEmpty()
    }

    /** [tones] for a glow that stands as long as its page: a picture that did not load is tried again a few times. */
    suspend fun tonesPatient(context: Context, image: String): List<Double> {
        for (pause in RetryPauses) {
            val tones = tones(context, image)
            if (tones.isNotEmpty() || remembered(image) != null) return tones
            delay(pause)
        }
        return tones(context, image)
    }
    private val RetryPauses = listOf(1_000L, 3_000L, 9_000L)

    /** `null`: the picture did not load. */
    private suspend fun calculate(context: Context, image: String): List<Double>? {
        // Decoded at about 4x the counting size by power-of-two sampling only (INEXACT: no filtered scale in the decoder), then
        // brought to 48 px on the long side with a tent filter over every source pixel, like `CGImageSourceCreateThumbnailAtIndex`
        // (ImageTone.swift:122-127, max pixel size 48). A plain 48 px decode sampled every second or third pixel: on a picture
        // whose hues are nearly even (the Live TV fixture logos) the strongest bin flipped, and the Live TV glow came out green
        // where the iPhone's is red-brown (round 7, cell 12).
        val bitMap = runCatching {
            (SingletonImageLoader.get(context).execute(
                // Own cache key: otherwise this small image would replace the large backdrop of the same
                                // URL in the cache, and the next backdrop would have to reload.
                ImageRequest.Builder(context).data(image).size(TONE_SIZE * 4).precision(coil3.size.Precision.INEXACT)
                    .allowHardware(false).memoryCacheKey("$image#bildton").build()
            ) as? SuccessResult)?.image?.toBitmap()
        }.getOrNull() ?: return null
        return withContext(Dispatchers.Default) {
            val width = bitMap.width
            val height = bitMap.height
            if (width <= 0 || height <= 0) return@withContext emptyList()
            val points = IntArray(width * height)
            bitMap.getPixels(points, 0, width, 0, 0, width, height)
            tentRgba(points, width, height, TONE_SIZE)
        }
    }

    /** Counting size of the long side (iOS `kCGImageSourceThumbnailMaxPixelSize: 48`). */
    private const val TONE_SIZE = 48

    /**
     * [points] (ARGB) premultiplied like iOS (`premultipliedLast`, ImageTone.swift:136-140) and scaled so the long side is at
     * most [max], each output pixel a tent-weighted mean of the source pixels under it; then the core's hues.
     */
    private fun tentRgba(points: IntArray, width: Int, height: Int, max: Int): List<Double> {
        val scale = maxOf(1.0, maxOf(width, height) / max.toDouble())
        val tw = maxOf(1, Math.round(width / scale).toInt())
        val th = maxOf(1, Math.round(height / scale).toInt())
        val src = FloatArray(width * height * 4)
        for (i in points.indices) {
            val p = points[i]
            val a = (p ushr 24) / 255f
            src[i * 4] = ((p shr 16) and 0xFF) * a; src[i * 4 + 1] = ((p shr 8) and 0xFF) * a
            src[i * 4 + 2] = (p and 0xFF) * a; src[i * 4 + 3] = a * 255f
        }
        // One axis at a time: a tent as wide as the step, so every source pixel counts (a sampled scale skips pixels).
        fun pass(input: FloatArray, inW: Int, inH: Int, outW: Int, outH: Int, horizontal: Boolean): FloatArray {
            val inLen = if (horizontal) inW else inH
            val outLen = if (horizontal) outW else outH
            val step = inLen / outLen.toDouble()
            val support = maxOf(1.0, step)
            val out = FloatArray(outW * outH * 4)
            for (o in 0 until outLen) {
                val centre = (o + 0.5) * step
                val from = maxOf(0, kotlin.math.floor(centre - support).toInt())
                val to = minOf(inLen - 1, kotlin.math.ceil(centre + support).toInt())
                val weights = DoubleArray(to - from + 1) { maxOf(0.0, 1.0 - kotlin.math.abs(from + it + 0.5 - centre) / support) }
                val sum = weights.sum().takeIf { it > 0 } ?: 1.0
                val lines = if (horizontal) outH else outW
                for (line in 0 until lines) {
                    val target = (if (horizontal) line * outW + o else o * outW + line) * 4
                    for (k in weights.indices) {
                        val w = (weights[k] / sum).toFloat()
                        if (w == 0f) continue
                        val source = (if (horizontal) line * inW + from + k else (from + k) * inW + line) * 4
                        for (c in 0 until 4) out[target + c] += input[source + c] * w
                    }
                }
            }
            return out
        }
        val wide = pass(src, width, height, tw, height, horizontal = true)
        val done = pass(wide, tw, height, tw, th, horizontal = false)
        val rgba = ByteArray(done.size) { Math.round(done[it].coerceIn(0f, 255f)).toByte() }
        return imageTones(rgba).toList()
    }
}

/**
 * The points of a surface as a bitmap (`AvComputation.points`). `height`, `colorHeight`, `since` and
 * `runOut` use the same unit (dp on the phone, fractions on TV).
 */
class ImageColorArea(val image: ImageBitmap, val columns: Int, val rows: Int) {
    companion object {
        fun from(tones: List<Double>, columns: Int, rows: Int, height: Double, colorHeight: Double,
                since: Double, runOut: Double): ImageColorArea? {
            if (tones.isEmpty()) return null
            val points = runCatching {
                imageTonePoints(tones, columns.toLong(), rows.toLong(), height, colorHeight, since, runOut)
            }.getOrNull() ?: return null
            if (points.size != columns * rows) return null
            val bitMap = Bitmap.createBitmap(points.toIntArray(), columns, rows, Bitmap.Config.ARGB_8888)
            return ImageColorArea(bitMap.asImageBitmap(), columns, rows)
        }

        /**
         * The title page's colour as iOS draws it (`MoodReason.network(..., classic: true)` -> the core's `mood_mesh_classic`):
         * the mesh's irregular control rows (dense over the fade) resampled to [rows] even rows with a cubic through the
         * control rows, one column per mesh column. `AvComputation.points` is the other pages' mixed surface: lighter and
         * more saturated far from the picture, which kept the film page reddish while scrolling.
         */
        fun classicMesh(tones: List<Double>, rows: Int, height: Double, colorHeight: Double, since: Double, runOut: Double, fuller: Boolean = false): ImageColorArea? {
            if (tones.isEmpty()) return null
            val mesh = runCatching { moodMeshClassic(tones, height, colorHeight, since, runOut) }.getOrNull() ?: return null
            val cols = mesh.columns.toInt(); val n = mesh.rows.toInt()
            if (cols < 2 || n < 2 || mesh.points.size != cols * n) return null
            val ys = DoubleArray(n) { mesh.points[it * cols].y.toDouble() * height }
            fun channel(c: Int, r: Int, k: Int): Double = mesh.points[r * cols + c].let { when (k) { 0 -> it.red; 1 -> it.green; else -> it.blue } }
            val out = IntArray(cols * rows)
            for (z in 0 until rows) {
                val y = height * z / (rows - 1)
                var i = ys.indexOfLast { it <= y }.coerceIn(0, n - 2)
                val h = (ys[i + 1] - ys[i]).coerceAtLeast(1e-6)
                val t = ((y - ys[i]) / h).coerceIn(0.0, 1.0)
                val h00 = 2 * t * t * t - 3 * t * t + 1; val h10 = t * t * t - 2 * t * t + t
                val h01 = -2 * t * t * t + 3 * t * t; val h11 = t * t * t - t * t
                for (c in 0 until cols) {
                    val rgb = IntArray(3) { k ->
                        val p0 = channel(c, i, k); val p1 = channel(c, i + 1, k)
                        // Tangents from the neighbouring control rows, per unit of y, scaled to this segment.
                        val m0 = if (i > 0) (p1 - channel(c, i - 1, k)) / (ys[i + 1] - ys[i - 1]) * h else p1 - p0
                        val m1 = if (i + 2 < n) (channel(c, i + 2, k) - p0) / (ys[i + 2] - ys[i]) * h else p1 - p0
                        (((h00 * p0 + h10 * m0 + h01 * p1 + h11 * m1).coerceIn(0.0, 1.0)) * 255.0).roundToInt()
                    }
                    if (fuller) {
                        // The TV's fuller colour (`ImageTone.network(fuller:)`): saturation x 1.15, the upper part screened once more
                        // at 22 %, fading out by 60 % of the height so the page still ends dark.
                        val r = rgb[0] / 255.0; val g = rgb[1] / 255.0; val b = rgb[2] / 255.0
                        val lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
                        val lift = 0.22 * ((0.6 - y / height) / 0.35).coerceIn(0.0, 1.0)
                        fun one(v: Double): Int {
                            val sat = (lum + 1.15 * (v - lum)).coerceIn(0.0, 1.0)
                            return (((sat + lift * (1 - (1 - sat) * (1 - sat) - sat)).coerceIn(0.0, 1.0)) * 255.0).roundToInt()
                        }
                        out[z * cols + c] = (0xFF shl 24) or (one(r) shl 16) or (one(g) shl 8) or one(b)
                    } else
                    out[z * cols + c] = (0xFF shl 24) or (rgb[0] shl 16) or (rgb[1] shl 8) or rgb[2]
                }
            }
            return ImageColorArea(Bitmap.createBitmap(out, cols, rows, Bitmap.Config.ARGB_8888).asImageBitmap(), cols, rows)
        }
    }

    /**
         * Stretched bilinearly to `width` x `height` (px) from `top`. Extends half a point beyond the
         * edge so the center of each point lies exactly at its grid position; otherwise the color
         * would be shifted by half a step.
         */
    fun draw(scope: DrawScope, width: Float, height: Float, top: Float = 0f, coverage: Float = 1f) = with(scope) {
        val sx = width / (columns - 1).coerceAtLeast(1)
        val sy = height / (rows - 1).coerceAtLeast(1)
        drawImage(image, srcOffset = IntOffset.Zero, srcSize = IntSize(columns, rows),
                  dstOffset = IntOffset((-sx / 2).toInt(), (top - sy / 2).toInt()),
                  dstSize = IntSize((width + sx).toInt(), (height + sy).toInt()),
                  alpha = coverage, filterQuality = FilterQuality.Low)
    }
}

/**
 * Fine noise against banding, like `ImageTone.noise`: 96 x 96 tiled in both directions (black
 * or white with random alpha), about one brightness step at 0.008.
 */
object Noise {
    val brush: Brush by lazy { generate() }

    private fun generate(): Brush {
        val border = 96
        val bitMap = Bitmap.createBitmap(border, border, Bitmap.Config.ARGB_8888)
        val pixel = IntArray(border * border)
        var condition = 0x2545F4914F6CDD1DL
        for (i in pixel.indices) {
            condition = condition xor (condition shl 13)
            condition = condition xor (condition ushr 7)
            condition = condition xor (condition shl 17)
            val bright = (condition and 1L) == 1L
            val coverage = ((condition ushr 8) and 0xFF).toInt()
            val channel = if (bright) 255 else 0
            pixel[i] = (coverage shl 24) or (channel shl 16) or (channel shl 8) or channel
        }
        bitMap.setPixels(pixel, 0, border, 0, 0, border, border)
        return ShaderBrush(BitmapShader(bitMap, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT))
    }

    fun draw(scope: DrawScope, width: Float, height: Float, top: Float = 0f, coverage: Float = 1f) = with(scope) {
        drawRect(Noise.brush, topLeft = Offset(0f, top), size = androidx.compose.ui.geometry.Size(width, height),
                 alpha = 0.008f * coverage)
    }
}

/**
 * The tones of an image once available (`MoodLoader`). Remembered ones are there in the first
 * pass (no fade-in), newly computed ones wash in with `motion.glow-fade`, or stand at once on a page
 * that arrives still (`LocalArrivalFades`: the film and series pages).
 */
class AvState(tones: List<Double>, val coverage: Animatable<Float, AnimationVector1D>) {
    var tones by mutableStateOf(tones)
}

/**
 * The page colour of [image]. [blur]: the picture's BlurHash when the page has it at once; its hues stand in the first frame while the
 * picture's own are not known yet, which then replace them.
 */
@Composable
fun rememberImageAudio(image: String?, blur: String? = null): AvState {
    val context = LocalContext.current
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val fades = de.paulherter.swiftly.design.LocalArrivalFades.current
    val state = remember { AvState(image?.let { ImageTone.remembered(it) } ?: ImageTone.ofBlur(blur), Animatable(1f)) }
    LaunchedEffect(image) {
        if (image == null) { state.tones = emptyList(); return@LaunchedEffect }
        ImageTone.remembered(image)?.let { if (it != state.tones) { state.tones = it; state.coverage.snapTo(1f) }; return@LaunchedEffect }
        // The page came after its first frame: the blurred picture's hues stand from here on.
        if (state.tones.isEmpty() && blur != null) state.tones = ImageTone.ofBlur(blur)
        val new = ImageTone.tones(context, image)
        if (!fades) { state.tones = new; state.coverage.snapTo(1f); return@LaunchedEffect }
        state.coverage.snapTo(0f)
        state.tones = new
        state.coverage.animateTo(1f, if (calm) Motion.fadeReduced() else de.paulherter.swiftly.design.SwiftlyTokens.Motion.glowFade.spec())
    }
    return state
}

/** The detail page like `MoodReason`: color over `colorHeight`, from the header image over `runOut` into the ground. */
object Mood {
    /** The look that was approved. */
    const val ColorHeight = 900.0
    /** Long, so no edge shows while scrolling. */
    const val RunOut = 1300.0
    private const val ROW_COUNT = 96

    /** The film and series pages use the classic colour on iOS (`classic: true`), see [ImageColorArea.classicMesh]. */
    fun area(tones: List<Double>, since: Double): ImageColorArea? =
        ImageColorArea.classicMesh(tones, ROW_COUNT, since + RunOut, since + ColorHeight, since, RunOut)
}

/**
 * Is image color behind this? Then buttons and fields use translucent white at 8 % instead of
 * `area` (`Theme.flaecheDurchsichtig`, `onImageTint` on iOS). Set by the movie and series pages.
 */
val LocalImageColor = staticCompositionLocalOf { false }
/** The page's tones, for panels that open opaquely over content (season list). */
val LocalImageAudio = staticCompositionLocalOf<List<Double>> { emptyList() }

/** `Theme.flaecheDurchsichtig`: white at 8 %. */
val surfaceTranslucent = Color.White.copy(alpha = 0.08f)

/** `Theme.buttonArea(onImage:)`: solid `reason`, translucent over image color. Active does not change it. */
fun buttonArea(onImage: Boolean): Color = if (onImage) surfaceTranslucent else Theme.area

/** The page color at one position (`ImageTone.farbe(_, at: (0.2 · 0.55))`), for the season list. */
fun imageColor(tones: List<Double>, x: Double, y: Double): Color =
    Color(imageToneColor(tones, x, y))

/**
 * The ground under the detail page (`MoodReason`): attached to the scroll content so the
 * color always sits at the same place relative to the header image. `since` is the header image
 * height in dp. [top]: the content's top relative to the screen (`rememberHeroTop`); pulled down, the colour stretches with the
 * picture, so no bare strip opens above it (`swiftlyBackdropStretch`).
 */
fun Modifier.moodReason(state: AvState, since: Dp, top: () -> Float = { 0f }): Modifier = composed {
    val tones = state.tones
    val area = remember(tones, since) { Mood.area(tones, since.value.toDouble()) }
    drawBehind {
        val f = area ?: return@drawBehind
        val stretch = maxOf(0f, top()) * density
        val height = (since.value + Mood.RunOut.toFloat()) * density + stretch
        val d = state.coverage.value
        f.draw(this, size.width, height, top = -stretch, coverage = d)
        Noise.draw(this, size.width, height, top = -stretch, coverage = d)
    }
}

/**
 * The header image's fade-out in the page color (`HeroRunOut(image:)`): same steps as the gray
 * fade-out, but in the mesh; opaque at the bottom, so exactly the ground below. `since`: header
 * image height.
 *
 * The mesh and its mask live in the modifier's own offscreen layer (so `DstIn` masks only the mesh, not the gray gradient below).
 * A `saveLayer` inside the draw block drew a one-pixel dark row along the layer's top edge whenever the page was scaled by the
 * zoom (the layer's edge pixel was resampled with the mask's empty first row); a graphics layer is composited as a texture and
 * has no such edge.
 */
fun Modifier.heroRunOutColor(state: AvState, since: Dp, height: Dp): Modifier = composed {
    val tones = state.tones
    val area = remember(tones, since) { Mood.area(tones, since.value.toDouble()) }
    Modifier.graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        val f = area ?: return@drawWithContent
        val total = (since.value + Mood.RunOut.toFloat()) * density
        val top = -(since - height).toPx()
        val d = state.coverage.value
        // First put the mesh in place, then mask it with the fade-out steps.
        f.draw(this, size.width, total, top = top, coverage = d)
        Noise.draw(this, size.width, size.height, coverage = d)
        drawRect(Brush.verticalGradient(*HeroLevels.map { (status, a) -> status to Color.Black.copy(alpha = a) }.toTypedArray()),
                 blendMode = BlendMode.DstIn)
    }
}

/** The steps of `HeroRunOut`: position and alpha, transparent at the top, opaque at the bottom. */
val HeroLevels = listOf(0f to 0f, 0.32f to 0.28f, 0.56f to 0.58f, 0.78f to 0.85f, 1f to 1f)

