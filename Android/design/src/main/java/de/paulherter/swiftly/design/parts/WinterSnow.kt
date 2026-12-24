package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import de.paulherter.swiftly.design.SnowRecipe
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * The Winter snow field (Rust-Pool/abn9-schnee-belege/REZEPT.md), from the one recipe (`design/tokens/snow.json` →
 * [SnowRecipe]). Nothing is stepped or stored: every flake's place is a formula of the snow's own [clock] and a seeded
 * hash, so a pause, a slow frame or a new width never makes it jump, stand still or start anew. The same steps as
 * `Werkzeuge/gen-snow-recipe.py` (its probe values are the test), `SnowField.swift` and `swiftly_design::snow_field`.
 * Sizes and places are in points (dp); the drawing multiplies by the density.
 */
object WinterSnowField {
    /** Seconds the snow has fallen while shown; shared by both layers and every page, held while paused. */
    var clock = 0.0
        private set
    private var lastFrame = 0L

    /** One frame of a running layer: the clock moves by the real time since the last frame (two layers in the same
     *  frame move it once). The first frame after a pause only takes the time, so the paused time never counts. */
    fun frame(nanos: Long, first: Boolean) {
        if (!first && lastFrame != 0L && nanos > lastFrame) clock += (nanos - lastFrame) / 1e9
        lastFrame = nanos
    }

    /** lowbias32: one 32-bit integer hash. */
    private fun mix(value: Int): Int {
        var x = value
        x = x xor (x ushr 16); x *= 0x7FEB352D
        x = x xor (x ushr 15); x *= 0x846CA68B.toInt()
        return x xor (x ushr 16)
    }

    /** A repeatable number in [0, 1) for flake (or gust) [i] and a salt, from the recipe's seed. */
    fun unit(i: Int, salt: Int): Double =
        mix(SnowRecipe.seed xor mix(i * 0x9E3779B9.toInt() + salt)).toUInt().toDouble() / 4294967296.0

    /** [falls]: whole falls per loop, its period is `loop / falls`. */
    class Flake(val size: Float, val speed: Float, val opacity: Float, val blur: Float, val windShare: Float, val falls: Int,
                val crystal: Boolean)

    /** The way down: from `-edge` to `reach + edge`. */
    private val travel get() = SnowRecipe.reach.toDouble() + 2 * SnowRecipe.edge

    private fun lerp(a: Float, b: Float, t: Double) = (a + (b - a) * t).toFloat()

    /** Flake numbers from here on are the crystals in front; below it the soft dots behind the content. */
    const val CRYSTAL = 65536

    private fun falls(speed: Float) = max(Math.round(SnowRecipe.loop * speed / travel).toInt(), 1)

    /** A dot: big = near, fast, sharp, bright, most wind. A crystal: its own few, evenly spread, sharp. */
    fun flake(i: Int): Flake {
        if (i >= CRYSTAL) {
            val c = unit(i, 1)
            val falls = falls(lerp(SnowRecipe.crystalSpeedMin, SnowRecipe.crystalSpeedMax, c))
            return Flake(lerp(SnowRecipe.crystalSizeMin, SnowRecipe.crystalSizeMax, c), (falls * travel / SnowRecipe.loop).toFloat(),
                lerp(SnowRecipe.crystalOpacityMin, SnowRecipe.crystalOpacityMax, c), 0f,
                lerp(SnowRecipe.crystalWindShareMin, SnowRecipe.crystalWindShareMax, c), falls, true)
        }
        val t = unit(i, 1).pow(SnowRecipe.sizePower.toDouble())
        val size = lerp(SnowRecipe.sizeMin, SnowRecipe.sizeMax, t)
        val falls = falls(lerp(SnowRecipe.speedMin, SnowRecipe.speedMax, t))
        return Flake(size, (falls * travel / SnowRecipe.loop).toFloat(), lerp(SnowRecipe.opacityMin, SnowRecipe.opacityMax, t),
            lerp(SnowRecipe.blurMin, SnowRecipe.blurMax, t), lerp(SnowRecipe.windShareMin, SnowRecipe.windShareMax, t), falls, false)
    }

    fun count(width: Float): Int =
        max((SnowRecipe.count * (width / SnowRecipe.perWidth).pow(SnowRecipe.widthPower)).roundToInt(), 1)

    /** Every flake number of a page this wide: the dots, then the crystals. */
    fun flakes(width: Float): List<Int> {
        val crystals = max((SnowRecipe.crystalCount * (width / SnowRecipe.crystalPerWidth).pow(SnowRecipe.widthPower)).roundToInt(), 1)
        return (0 until count(width)).toList() + (CRYSTAL until CRYSTAL + crystals).toList()
    }

    /** The sideways way gust [j] has carried a flake of full wind share by [t]: rare, soft, fading in and out. */
    private fun gust(j: Long, t: Double): Double {
        val every = SnowRecipe.gustEvery
        val length = SnowRecipe.gustLength
        // The gusts repeat with the loop.
        val j32 = Math.floorMod(j, Math.round(SnowRecipe.loop / SnowRecipe.gustEvery)).toInt()
        val start = j * every + unit(j32, 6) * (every - length)
        val sign = if (unit(j32, 7) < 0.5) -1.0 else 1.0
        val strength = SnowRecipe.gustStrength * (0.5 + 0.5 * unit(j32, 8))
        val tau = (t - start).coerceIn(0.0, length)
        return sign * strength * (tau / 2 - length / (4 * PI) * sin(2 * PI * tau / length))
    }

    private fun gustShift(t0: Double, t: Double): Double {
        val first = floor(t0 / SnowRecipe.gustEvery).toLong() - 1
        val last = floor(t / SnowRecipe.gustEvery).toLong()
        var sum = 0.0
        for (j in first..last) sum += gust(j, t) - gust(j, t0)
        return sum
    }

    /** Where flake [i] stands at [t] seconds on a page [width] points wide: x from the left, y from the top. */
    fun position(i: Int, t: Double, width: Float): Offset {
        val f = flake(i)
        val edge = SnowRecipe.edge.toDouble()
        val period = SnowRecipe.loop / f.falls
        val speed = travel / period
        val s = t + unit(i, 2) * period
        val k = floor(s / period)
        val into = s - k * period
        val span = width + 2 * edge
        val x = unit(i, 3 + 7919 * Math.floorMod(k.toLong(), f.falls.toLong()).toInt()) * span + f.windShare * gustShift(t - into, t)
        val wrapped = x - floor(x / span) * span
        return Offset((wrapped - edge).toFloat(), (-edge + into * speed).toFloat())
    }

    /** A crystal's turn at [t] (radians). */
    fun turn(i: Int, t: Double): Float = (unit(i, 4) * 2 * PI + (unit(i, 5) * 2 - 1) * SnowRecipe.spin * t).toFloat()

    /** The fade toward the reach: full until 62 % of it, gone at the reach. */
    fun fade(y: Float): Float = ((SnowRecipe.reach - y) / (SnowRecipe.reach * 0.38f)).coerceIn(0f, 1f)
}

/** The soft dots, one brush per size: a solid core, half at the middle of its edge, gone at radius + 2 x blur (`SnowImage.make`). */
private object SnowDots {
    class Dot(val brush: Brush, val radius: Float)
    private val made = HashMap<Pair<Float, Float>, Dot>()

    fun dot(radius: Float, blur: Float): Dot = made.getOrPut(radius to blur) {
        val inner = max(radius - blur, 0f)
        val outer = max(radius + blur * 2, inner + 0.5f)
        val core = inner / outer
        Dot(Brush.radialGradient(core to Color.White, (core + 1f) / 2 to Color.White.copy(alpha = 0.5f), 1f to Color.White.copy(alpha = 0f),
                                 center = Offset.Zero, radius = outer), outer)
    }
}

private fun DrawScope.drawFlake(f: WinterSnowField.Flake, at: Offset, turn: Float, density: Float) {
    val color = Color.White.copy(alpha = f.opacity * WinterSnowField.fade(at.y / density))
    val size = f.size * density
    if (!f.crystal) {
        val dot = SnowDots.dot(size / 2, f.blur * density)
        translate(at.x, at.y) { drawCircle(dot.brush, dot.radius, Offset.Zero, alpha = color.alpha) }
        return
    }
    val arm = size / 2 - density
    val stroke = max(1.1f, f.size * 0.09f) * density
    for (i in 0 until 6) {
        val a = turn + i * (PI / 3).toFloat()
        drawLine(color, at, Offset(at.x + cos(a) * arm, at.y + sin(a) * arm), strokeWidth = stroke)
        val base = Offset(at.x + cos(a) * arm * 0.55f, at.y + sin(a) * arm * 0.55f)
        for (side in listOf(-1f, 1f)) {
            val b = a + side * (PI / 4).toFloat()
            drawLine(color, base, Offset(base.x + cos(b) * arm * 0.3f, base.y + sin(b) * arm * 0.3f), strokeWidth = stroke)
        }
    }
}

/** The moment of the snow's clock the still picture (Reduce Motion) shows. */
private const val STILL = 4.0

@Composable
private fun SnowLayerCanvas(front: Boolean, running: Boolean, still: Boolean, modifier: Modifier) {
    val density = LocalDensity.current.density
    var clock by remember { mutableDoubleStateOf(WinterSnowField.clock) }
    LaunchedEffect(running, still) {
        if (!running || still) return@LaunchedEffect
        var first = true
        while (true) withFrameNanos {
            WinterSnowField.frame(it, first)
            first = false
            clock = WinterSnowField.clock
        }
    }
    Canvas(modifier.graphicsLayer()) {
        val t = if (still) STILL else clock
        val width = size.width / density
        val floor = minOf(SnowRecipe.reach, size.height / density)
        for (i in WinterSnowField.flakes(width)) {
            val f = WinterSnowField.flake(i)
            if (f.crystal != front) continue
            val p = WinterSnowField.position(i, t, width)
            if (p.y >= floor) continue
            drawFlake(f, Offset(p.x * density, p.y * density), WinterSnowField.turn(i, t), density)
        }
    }
}

/** The snow behind the page's content: put it under the scroll area. [still]: Reduce Motion, one still picture. */
@Composable
fun WinterSnowBehind(running: Boolean = true, modifier: Modifier = Modifier, still: Boolean = false) =
    SnowLayerCanvas(false, running, still, modifier)

/** The crystals in front of the content: put it over the scroll area. */
@Composable
fun WinterSnowFront(running: Boolean = true, modifier: Modifier = Modifier, still: Boolean = false) =
    SnowLayerCanvas(true, running, still, modifier)
