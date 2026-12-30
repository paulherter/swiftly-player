// Twin of Parts/SupportTicket.swift: the cinema ticket of the thank-you page, for Player and Music. It flies in and turns, its stub is
// torn off, a hand-heart sticker lands on its corner. A tap turns it into the next look's colour, a pull tilts it. Everything lies in
// the ticket's own plane, so one projection per frame draws it; the frames run in the draw phase alone.
package de.paulherter.swiftly.design.parts

import android.graphics.BlurMaskFilter
import android.os.Build
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Matrix
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.delay

/** Whose ticket it is: the wordmark at its top, the sign in its middle and on its back. */
enum class SwiftlyTicketBrand(internal val title: String) { Player("Swiftly Player"), Music("Swiftly Music") }

/**
 * What stands on the ticket.
 * @param name the profile's name, or the word that stands there without one ("Danke").
 * @param plan null for a tip, or a purchase whose kind is not known; the stub then has the date alone.
 * @param date day, month and year in the device's own order.
 */
data class SwiftlyTicket(val brand: SwiftlyTicketBrand, val name: String, val plan: String?, val date: String) {
    internal val spoken get() = listOfNotNull(brand.title, name, plan, date).joinToString(", ")

    internal companion object {
        /** The name in its two most even lines; null for a single word. */
        fun halves(name: String): Pair<String, String>? {
            val words = name.split(" ").filter { it.isNotEmpty() }
            return (1 until words.size).map { words.take(it).joinToString(" ") to words.drop(it).joinToString(" ") }
                .minByOrNull { max(it.first.length, it.second.length) }
        }
    }
}

// MARK: - Measures and moments

/** The design's numbers, in its own points (a phone's); a television shows them larger as a whole. */
internal object SwiftlyTicketMetric {
    const val width = 280f
    /** The part that stays, and the stub below the perforation. */
    const val main = 360f
    const val stub = 84f
    const val height = main + stub
    const val corner = 28f
    const val notch = 11f
    const val holes = 17
    const val hole = 3.1f
    const val depth = 1100.0
    const val sticker = 108f
    val name = TypeToken(36f, TypeWeight.Bold, -1.2f, 38f)
    /** One line first, then two: small enough to stay clear of the sign. */
    val nameSteps = listOf(36f to false, 32f to false, 28f to false, 24f to false, 24f to true, 20f to false, 20f to true, 17f to false, 17f to true)
    const val nameWidth = 232f
    val stubText = TypeToken(15f, TypeWeight.Semibold, 0f, 20f)
    val title = TypeToken(36f, TypeWeight.Bold, -1f, 42f)
    val text = TypeToken(16f, TypeWeight.Regular, 0f, 22f)

    /** How large the ticket stands in a room of this height. */
    fun fit(room: Double) = min(1.12, max(0.3, (room - 104) / main))
}

/** When something happens, in seconds from the page's opening. */
internal object SwiftlyTicketTime {
    const val fly = 1.15
    const val tear = 1.45
    const val pull = 0.38
    const val part = 0.36
    const val stick = 2.25
    const val words = 2.35
    const val buttons = 2.55
    /** From here on a tap turns the ticket. */
    const val ready = 2.8
    const val turn = 0.85
    /** The share of a turn, eased, at which the ticket stands on its edge and takes the next colour. */
    const val edge = 0.25
    /** Finished and at rest: Reduce Motion, and everything after it only sways. */
    const val rest = 9.0

    fun out(v: Double) = 1 - (1 - v.coerceIn(0.0, 1.0)).pow(4)
    fun inOut(v: Double): Double = v.coerceIn(0.0, 1.0).let { if (it < 0.5) 4 * it * it * it else 1 - (-2 * it + 2).pow(3) / 2 }
    /** 0 to 1 with a small overshoot, [q] seconds after the start. */
    fun settle(q: Double, f: Double, d: Double) = if (q < 0) 0.0 else 1 - exp(-q * d) * (cos(q * f) + d / f * sin(q * f))
}

/**
 * How ticket, stub and sticker stand at one moment. Pure, so a test can read it.
 * @param turn 0 to 1 through a turn begun by a tap, eased; [way] its direction.
 * @param pullX how far the finger tilts it up and down, [pullY] across (-1.3 to 1.3).
 */
internal class SwiftlyTicketPose(t: Double, room: Double, turn: Double = 0.0, way: Double = 1.0, pullX: Double = 0.0, pullY: Double = 0.0, sways: Boolean = true) {
    /** Degrees; [z] lies in the ticket's plane. */
    val x: Double; val y: Double; val z: Double
    val lift: Double; val scale: Double
    val stubX: Double; val stubY: Double; val stubTurn: Double; val stubGone: Boolean
    val sticker: Double; val stickerTurn: Double; val stickerScale: Double
    val sheen: Double

    init {
        val time = SwiftlyTicketTime
        // 1: it flies up from below, turning from its back to its front.
        val away = 1 - time.out(t / time.fly)
        // 2: somebody tears the stub, a pull from left to right, then it drops; the ticket settles larger.
        val p = time.inOut((t - time.tear) / time.pull)
        val q = t - time.tear - time.part
        val fall = max(0.0, q)
        val settled = time.settle(q, 15.0, 8.0)
        // 3: the sticker is slapped on and the ticket gives way under it.
        val k = t - time.stick
        val on = (k / 0.11).coerceIn(0.0, 1.0)
        val hit = if (k > 0.1) exp(-(k - 0.1) * 7) * sin((k - 0.1) * 22) else 0.0
        val sway = if (sways) ((t - 3) / 1.5).coerceIn(0.0, 1.0) else 0.0
        y = -540 * away + way * 360 * turn + pullY * 30 + sway * 4.5 * sin(t * 0.9) + hit * 9
        x = 16 * away - pullX * 24 + sway * 2.6 * sin(t * 0.7 + 1) - hit * 11
        z = -3.5 * settled - 14 * away - 1.2 * p * (1 - settled)
        lift = away * (room * 0.5 + 480) + 42 * settled + 12
        scale = SwiftlyTicketMetric.fit(room) * (0.83 + 0.17 * settled) * (1 + 0.05 * sin(PI * turn.coerceIn(0.0, 1.0)))
        stubX = fall * 40; stubY = p * 7 + fall * 60 + 1500 * fall * fall; stubTurn = -p * 9 - fall * 95; stubGone = fall > 1
        sticker = on; stickerTurn = 14 - 10 * (1 - on); stickerScale = 1.9 - 0.9 * on + hit * 0.05
        // Kotlin's % keeps the sign, as `truncatingRemainder` does.
        sheen = (((y % 360) + 540) % 360 - 180) * 3.2 + pullX * 60 - 30 + away * 300
    }

    /**
     * The projection of the ticket's plane, the nine values of a [android.graphics.Matrix]: from the design's points to the screen's,
     * [unit] of them for one of the design's. The middle of the ticket's frame (280 by 444, before and after) is the room's.
     */
    fun projection(unit: Double): FloatArray {
        val ca = cos(x * PI / 180); val sa = sin(x * PI / 180); val cb = cos(y * PI / 180); val sb = sin(y * PI / 180)
        val cc = cos(z * PI / 180); val sc = sin(z * PI / 180)
        // Where one point to the right (u) and one down (v) in the plane go: turned in the plane, about the upright, about the level axis.
        val ux = cc * cb; val uy = sc * ca + cc * sb * sa; val uz = sc * sa - cc * sb * ca
        val vx = -sc * cb; val vy = cc * ca - sc * sb * sa; val vz = cc * sa + sc * sb * ca
        val size = unit * scale
        val mx = SwiftlyTicketMetric.width / 2.0; val my = SwiftlyTicketMetric.height / 2.0
        val wu = -uz / SwiftlyTicketMetric.depth; val wv = -vz / SwiftlyTicketMetric.depth; val w0 = 1 - wu * mx - wv * my
        val xu = size * ux; val xv = size * vx; val yu = size * uy; val yv = size * vy
        return doubleArrayOf(
            xu + mx * wu, xv + mx * wv, -xu * mx - xv * my + mx * w0,
            yu + my * wu, yv + my * wv, -yu * mx - yv * my + unit * lift + my * w0,
            wu, wv, w0,
        ).let { m -> FloatArray(9) { m[it].toFloat() } }
    }

    /** The front is towards the viewer (the projected ticket is not mirrored). */
    val showsFront: Boolean
        get() {
            val m = projection(1.0).map { it.toDouble() }
            return m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]) > 0
        }
}

// MARK: - Outlines

/** Reads an outline of absolute M, L, Q, C and Z ([SwiftlyTicketOutlines]): the commands with their numbers. */
internal fun swiftlyOutlineParts(data: String): List<Pair<Char, List<Float>>> =
    Regex("([MLQCZ])([^MLQCZ]*)").findAll(data).map { m ->
        m.groupValues[1][0] to m.groupValues[2].split(' ').filter { it.isNotEmpty() }.map { it.toFloat() }
    }.toList()

private fun outline(data: String) = Path().apply {
    for ((command, n) in swiftlyOutlineParts(data)) when (command) {
        'M' -> moveTo(n[0], n[1])
        'L' -> lineTo(n[0], n[1])
        'Q' -> quadraticTo(n[0], n[1], n[2], n[3])
        'C' -> cubicTo(n[0], n[1], n[2], n[3], n[4], n[5])
        'Z' -> close()
    }
}

private fun Path.placed(x: Float, y: Float, scale: Float = 1f): Path = Path().also { p ->
    p.addPath(this)
    p.transform(Matrix().apply { translate(x, y); scale(scale, scale) })
}

private fun circle(x: Float, y: Float, r: Float) = Rect(x - r, y - r, x + r, y + r)

private object Shapes {
    private val M = SwiftlyTicketMetric
    private const val step = (SwiftlyTicketMetric.width - 2 * SwiftlyTicketMetric.notch) / SwiftlyTicketMetric.holes

    /** The part that stays: round at the top, half holes along its lower edge. */
    val main = Path().apply {
        val w = M.width; val h = M.main; val c = M.corner; val n = M.notch
        moveTo(c, 0f)
        arcTo(circle(w - c, c, c), -90f, 90f, false)
        arcTo(circle(w, h, n), -90f, -90f, false)
        for (i in 0 until M.holes) arcTo(circle(w - n - step * (i + 0.5f), h, M.hole), 0f, -180f, false)
        arcTo(circle(0f, h, n), 0f, -90f, false)
        arcTo(circle(c, c, c), 180f, 90f, false)
        close()
    }

    val stub = Path().apply {
        val w = M.width; val h = M.stub; val c = M.corner; val n = M.notch
        moveTo(n, 0f)
        for (i in 0 until M.holes) arcTo(circle(n + step * (i + 0.5f), 0f, M.hole), 180f, -180f, false)
        arcTo(circle(w, 0f, n), 180f, -90f, false)
        arcTo(circle(w - c, h - c, c), 0f, 90f, false)
        arcTo(circle(c, h - c, c), 90f, 90f, false)
        arcTo(circle(0f, 0f, n), 90f, -90f, false)
        close()
    }

    /** The brand's sign with its middle at zero, in the icon's own size. */
    private val play by lazy { outline(SwiftlyTicketOutlines.play).placed(-538.5f, -507f) }
    private val bars by lazy {
        Path().apply {
            for ((x, y, h) in listOf(Triple(271.36f, 424.96f, 174.08f), Triple(448f, 266.24f, 491.52f), Triple(624.64f, 353.28f, 317.44f)))
                addRoundRect(androidx.compose.ui.geometry.RoundRect(x - 512, y - 512, x - 512 + 128, y - 512 + h, 64f, 64f))
        }
    }

    private fun sign(brand: SwiftlyTicketBrand) = if (brand == SwiftlyTicketBrand.Player) play else bars

    /** Everything printed on the front except the name. The wordmark is 112 high, from the brand files. */
    fun print(brand: SwiftlyTicketBrand): Path {
        val player = brand == SwiftlyTicketBrand.Player
        val words = Path().apply {
            addPath(if (player) sign(brand).placed(49.185f, 49.136f, 0.15193f * 1.14f) else sign(brand).placed(50f, 50f, 0.1709f))
            addPath(outline(if (player) SwiftlyTicketOutlines.player else SwiftlyTicketOutlines.music), Offset(116f, 0f))
        }
        return words.placed(22f, 22f, 112 / 298.44f).apply { addPath(sign(brand).placed(if (player) 147f else 140f, 176f, 0.335f)) }
    }

    /** The small signs on the back, every second row moved by half a step. */
    fun pattern(brand: SwiftlyTicketBrand) = Path().apply {
        val small = sign(brand).placed(0f, 0f, 0.045f)
        for (row in 0 until 9) for (column in 0 until 7) addPath(small, Offset(column * 44f + row % 2 * 22 + 4, row * 44f + 4))
    }
}

// MARK: - State

/** The ticket of an open thank-you page: which look's colour it has, the turn it is in, the finger on it. Hoisted, because the page's light reads the colour too. */
@Stable
class SwiftlyTicketState(chosen: Int) {
    /** Counted on past the last look. */
    internal var look by mutableIntStateOf(chosen)
    internal var time by mutableDoubleStateOf(0.0)
    /** The ticket may be turned; on a television the remote reaches it from here on. */
    internal var ready by mutableStateOf(false)
    internal var still = false
    private var turnedAt = Double.NEGATIVE_INFINITY
    private var way = 1.0
    internal var goalX = 0.0; internal var goalY = 0.0
    private var nowX = 0.0; private var nowY = 0.0; private var speedX = 0.0; private var speedY = 0.0

    /** One look further, whatever the side; not before the ticket stands, and one turn after the other. */
    internal fun turn(way: Double) {
        if (!ready || (!still && time - turnedAt <= SwiftlyTicketTime.turn)) return
        if (!still) { turnedAt = time; this.way = way }
        look += 1
    }

    /** The ticket follows the finger on a spring (stiffness 190, damping 17). */
    internal fun step(to: Double) {
        val dt = (to - time).coerceIn(0.0, 0.033)
        speedX += ((goalX - nowX) * 190 - speedX * 17) * dt; speedY += ((goalY - nowY) * 190 - speedY * 17) * dt
        nowX += speedX * dt; nowY += speedY * dt
        time = to
    }

    private val share get() = SwiftlyTicketTime.inOut((time - turnedAt) / SwiftlyTicketTime.turn)
    /** Until it stands on its edge the turning ticket keeps the colour it had. */
    internal val shownLook get() = if (!still && share <= SwiftlyTicketTime.edge) look - 1 else look
    internal fun pose(room: Double) = SwiftlyTicketPose(time, room, share.takeIf { it < 1 } ?: 0.0, way, nowX, nowY, sways = !still)
}

internal fun List<SwiftlySupportLook>.ticketColor(look: Int): Color = this[look.mod(size)].accent

// MARK: - The ticket

private const val HEART_HANDS = "🫶"
/** Text is laid out this much larger than it stands in the design, so no glyph sits on a whole point. */
private const val FINE = 4f
private val ink = SwiftlyTokens.Colors.surfaceBase.color

/** The name, smaller until it fits, and the words of the stub: laid out once, the frames only move them. */
private class TicketWords(measurer: TextMeasurer, ticket: SwiftlyTicket, style: (TypeToken) -> TextStyle) {
    private val grid = Density(FINE, 1f)
    val name: List<TextLayoutResult>
    val plan: TextLayoutResult?
    val date: TextLayoutResult
    val stubScale: Float

    init {
        fun line(words: String, token: TypeToken, widest: Int = Constraints.Infinity) =
            measurer.measure(words, style(token), TextOverflow.Ellipsis, softWrap = false, maxLines = 1, constraints = Constraints(maxWidth = widest), density = grid)
        val room = SwiftlyTicketMetric.nameWidth * FINE
        val halves = SwiftlyTicket.halves(ticket.name)
        fun token(size: Float) = SwiftlyTicketMetric.name.scaled(size / 36f)
        name = SwiftlyTicketMetric.nameSteps.asSequence().mapNotNull { (size, two) ->
            when {
                !two -> listOf(line(ticket.name, token(size)))
                halves != null -> listOf(line(halves.first, token(size)), line(halves.second, token(size)))
                else -> null
            }
        }.firstOrNull { lines -> lines.all { it.size.width <= room } } ?: listOf(line(ticket.name, token(17f), room.toInt()))
        plan = ticket.plan?.let { line(it, SwiftlyTicketMetric.stubText) }
        date = line(ticket.date, SwiftlyTicketMetric.stubText)
        val wide = (plan?.let { it.size.width + 8 * FINE } ?: 0f) + date.size.width
        stubScale = min(1f, room / wide)
    }
}

private fun DrawScope.words(text: TextLayoutResult, x: Float, y: Float, size: Float = 1f) =
    withTransform({ translate(x, y); scale(size / FINE, size / FINE, Offset.Zero) }) { drawText(text, ink) }

/**
 * The hand heart as a sticker: a white rim around the system's emoji, a small shadow under it. Null where the system has no such emoji
 * (it came with Android 13; some older phones got it with an update): the ticket then stands without a sticker.
 */
private fun sticker(k: Float): ImageBitmap? {
    val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { textSize = 78 * k; textAlign = android.graphics.Paint.Align.CENTER }
    if (!paint.hasGlyph(HEART_HANDS)) return null
    val side = (SwiftlyTicketMetric.sticker * k).roundToInt().coerceAtLeast(1)
    val heart = android.graphics.Bitmap.createBitmap(side, side, android.graphics.Bitmap.Config.ARGB_8888)
    val metrics = paint.fontMetrics
    android.graphics.Canvas(heart).drawText(HEART_HANDS, side / 2f, side / 2f - (metrics.ascent + metrics.descent) / 2, paint)
    val rimmed = android.graphics.Bitmap.createBitmap(side, side, android.graphics.Bitmap.Config.ARGB_8888)
    android.graphics.Canvas(rimmed).apply {
        val alpha = heart.extractAlpha()
        val white = android.graphics.Paint().apply { color = android.graphics.Color.WHITE }
        val rim = 2.6f * k
        for (dx in -1..1) for (dy in -1..1) drawBitmap(alpha, dx * rim, dy * rim, white)
        drawBitmap(heart, 0f, 0f, null)
    }
    val whole = android.graphics.Bitmap.createBitmap(side, side, android.graphics.Bitmap.Config.ARGB_8888)
    android.graphics.Canvas(whole).apply {
        val at = IntArray(2)
        val soft = rimmed.extractAlpha(android.graphics.Paint().apply { maskFilter = BlurMaskFilter(max(0.1f, 5.2f * k), BlurMaskFilter.Blur.NORMAL) }, at)
        drawBitmap(soft, at[0].toFloat(), at[1] + 5 * k, android.graphics.Paint().apply { color = android.graphics.Color.BLACK; alpha = 79 })
        drawBitmap(rimmed, 0f, 0f, null)
    }
    return whole.asImageBitmap()
}

/**
 * **The ticket in its room.** It fills what it is given and may draw beyond it: it comes from below, the stub falls out of the page.
 * @param unit points of the screen for one of the design's.
 * @param marked the remote stands on it.
 * @param touch a finger can tilt and turn it; a television's remote presses the surface around it instead.
 */
@Composable
internal fun SwiftlyTicketStage(ticket: SwiftlyTicket, looks: List<SwiftlySupportLook>, state: SwiftlyTicketState, unit: Float, modifier: Modifier = Modifier,
                                marked: Boolean = false, touch: Boolean = true) {
    val reduce = LocalReduceMotion.current
    LaunchedEffect(state, reduce) {
        state.still = reduce
        if (reduce) {
            state.time = SwiftlyTicketTime.rest
            delay(600)
            state.ready = true
        } else {
            val from = withInfiniteAnimationFrameNanos { it } - (state.time * 1e9).toLong()
            while (true) withInfiniteAnimationFrameNanos {
                state.step((it - from) / 1e9)
                if (state.time >= SwiftlyTicketTime.ready) state.ready = true
            }
        }
    }
    val face = LocalSwiftlyTypeface.current
    val measurer = rememberTextMeasurer()
    val words = remember(ticket, face) { TicketWords(measurer, ticket) { face.style(it, false, Density(FINE, 1f)) } }
    val print = remember(ticket.brand) { Shapes.print(ticket.brand) }
    val pattern = remember(ticket.brand) { Shapes.pattern(ticket.brand) }
    val screen = androidx.compose.ui.platform.LocalDensity.current.density
    val heart = remember(screen, unit) { sticker(unit * screen) }
    Canvas(
        modifier.fillMaxSize()
            .then(if (touch && !reduce) Modifier.pointerInput(state) { follow(state) } else if (touch) Modifier.pointerInput(state) { press(state) } else Modifier)
            .clearAndSetSemantics {
                contentDescription = ticket.spoken
                role = Role.Image
                if (touch) onClick { state.turn(1.0); true }
            },
    ) {
        val points = density * unit
        val pose = state.pose((size.height / points).toDouble())
        val color = looks.ticketColor(state.shownLook)
        val front = pose.showsFront
        val matrix = android.graphics.Matrix().apply { setValues(pose.projection(points.toDouble())) }
        val canvas = drawContext.canvas.nativeCanvas
        val saved = canvas.save()
        canvas.translate((size.width - SwiftlyTicketMetric.width) / 2, (size.height - SwiftlyTicketMetric.height) / 2)
        canvas.concat(matrix)
        if (!pose.stubGone && !reduce) stub(words, color, front, pose)
        if (front) {
            front(words, print, color, pose.sheen.toFloat())
            if (marked) drawPath(Shapes.main, Color.White, style = Stroke(4f))
            if (pose.sticker > 0 && heart != null) heart(heart, pose)
        } else back(pattern, color)
        canvas.restoreToCount(saved)
    }
}

private fun DrawScope.front(words: TicketWords, print: Path, color: Color, sheen: Float) {
    val w = SwiftlyTicketMetric.width; val h = SwiftlyTicketMetric.main
    drawPath(Shapes.main, color)
    drawPath(Shapes.main, Brush.linearGradient(listOf(Color.Black.copy(alpha = 0f), Color.Black.copy(alpha = 0.13f)), Offset.Zero, Offset(0.35f * w, h)))
    drawPath(print, ink)
    var bottom = 256f + 80f
    for (line in words.name.asReversed()) { bottom -= line.size.height / FINE; words(line, 24f, bottom) }
    // The light that runs over it as it turns: a band 15 degrees off the upright. Older systems have no soft light and get a thin white.
    val soft = Build.VERSION.SDK_INT >= 29
    val light = Color.White.copy(alpha = if (soft) 0.42f else 0.14f)
    val none = Color.White.copy(alpha = 0f)
    drawPath(Shapes.main, Brush.linearGradient(0.4f to none, 0.5f to light, 0.6f to none,
        start = Offset(sheen - 112 - 0.127f * 504, -144 + 0.369f * 648), end = Offset(sheen - 112 + 1.127f * 504, -144 + 0.631f * 648)),
        blendMode = if (soft) BlendMode.Softlight else BlendMode.SrcOver)
}

private fun DrawScope.back(pattern: Path, color: Color) = scale(-1f, 1f, Offset(SwiftlyTicketMetric.width / 2, 0f)) {
    drawPath(Shapes.main, color)
    clipPath(Shapes.main) { drawPath(pattern, ink.copy(alpha = 0.16f)) }
}

private fun DrawScope.stub(words: TicketWords, color: Color, front: Boolean, pose: SwiftlyTicketPose) = withTransform({
    translate(pose.stubX.toFloat(), SwiftlyTicketMetric.main + pose.stubY.toFloat())
    rotate(pose.stubTurn.toFloat(), Offset(SwiftlyTicketMetric.width, 0f))
    if (!front) scale(-1f, 1f, Offset(SwiftlyTicketMetric.width / 2, 0f))
}) {
    drawPath(Shapes.stub, color)
    if (front) {
        drawPath(Shapes.stub, Color.Black.copy(alpha = 0.13f))
        val s = words.stubScale
        fun top(line: TextLayoutResult) = (SwiftlyTicketMetric.stub - line.size.height / FINE * s) / 2
        words.plan?.let { words(it, 24f, top(it), s) }
        words(words.date, SwiftlyTicketMetric.width - 24 - words.date.size.width / FINE * s, top(words.date), s)
    }
}

private fun DrawScope.heart(picture: ImageBitmap, pose: SwiftlyTicketPose) {
    val side = SwiftlyTicketMetric.sticker
    val s = pose.stickerScale.toFloat()
    translate(SwiftlyTicketMetric.width - (side - 20), -22f) {
        withTransform({
            rotate(pose.stickerTurn.toFloat(), Offset(side / 2, side / 2))
            scale(s, s, Offset(side / 2, side / 2))
            scale(side / picture.width, side / picture.height, Offset.Zero)
        }) { drawImage(picture, IntOffset.Zero, IntSize(picture.width, picture.height), alpha = pose.sticker.toFloat()) }
    }
}

/** The finger tilts the ticket, a tap or a quick swipe turns it. Every move is taken, or the sheet would follow instead. */
private suspend fun androidx.compose.ui.input.pointer.PointerInputScope.follow(state: SwiftlyTicketState) = awaitEachGesture {
    val down = awaitFirstDown()
    down.consume()
    val point = 1.dp.toPx()
    var way = Offset.Zero
    var tilted = false
    try {
        while (true) {
            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
            way = (change.position - down.position) / point
            change.consume()
            if (!change.pressed) {
                val quick = change.uptimeMillis - down.uptimeMillis < 350
                if (hypot(way.x, way.y) <= 5) state.turn(1.0) else if (kotlin.math.abs(way.x) > 50 && quick) state.turn(if (way.x < 0) -1.0 else 1.0)
                break
            }
            if (tilted || hypot(way.x, way.y) > 5) {
                tilted = true
                state.goalX = (way.y / 110.0).coerceIn(-1.1, 1.1); state.goalY = (way.x / 110.0).coerceIn(-1.3, 1.3)
            }
        }
    } finally { state.goalX = 0.0; state.goalY = 0.0 }
}

/** With Reduce Motion a tap still changes the colour; the ticket stands. */
private suspend fun androidx.compose.ui.input.pointer.PointerInputScope.press(state: SwiftlyTicketState) = awaitEachGesture {
    val down = awaitFirstDown()
    while (true) {
        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
        if (change.isConsumed || (change.position - down.position).getDistance() > viewConfiguration.touchSlop) break
        if (!change.pressed) { change.consume(); state.turn(1.0); break }
    }
}

// MARK: - The page around it

/** The ticket's colour from the top of the page, over its upper 62 %. */
@Composable
internal fun SwiftlyTicketLight(looks: List<SwiftlySupportLook>, state: SwiftlyTicketState, modifier: Modifier = Modifier) {
    val reduce = LocalReduceMotion.current
    val color by animateColorAsState(looks.ticketColor(state.look), SwiftlyMotion.Support.ticketGlow(if (reduce) 0 else 340), label = "ticketGlow")
    Canvas(modifier.fillMaxSize()) {
        val h = size.height * 0.62f
        val across = size.width * 0.9f
        withTransform({ clipRect(0f, 0f, size.width, h); translate(size.width / 2, 0f); scale(across / h, 1f, Offset.Zero) }) {
            drawRect(Brush.radialGradient(0f to color.copy(alpha = 0.26f), 0.75f to color.copy(alpha = 0f), center = Offset.Zero, radius = h),
                     topLeft = Offset(-h, 0f), size = Size(2 * h, h))
        }
    }
}

/**
 * Words and buttons rise into place [after] so many seconds. Until they show no finger reaches them.
 * @param least what is seen from the first moment: a television needs a place for the remote.
 */
internal fun Modifier.swiftlyTicketArrival(after: Double, unit: Float, least: Float = 0f): Modifier = composed {
    val reduce = LocalReduceMotion.current
    val there = remember { Animatable(if (reduce) 1f else 0f) }
    var begun by remember { mutableStateOf(reduce) }
    LaunchedEffect(Unit) {
        if (begun) return@LaunchedEffect
        delay((after * 1000).toLong())
        begun = true
        there.animateTo(1f, SwiftlyMotion.Support.ticketWords())
    }
    (if (begun) Modifier else Modifier.pointerInput(Unit) {
        awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
    }).graphicsLayer { alpha = max(there.value, least); translationY = (1 - there.value) * 18 * unit * density }
}
