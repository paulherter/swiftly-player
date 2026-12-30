package de.paulherter.swiftly

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.platform.testTag
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.text.Layout
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.BackgroundColorSpan
import android.text.style.CharacterStyle
import android.text.style.ForegroundColorSpan
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.text.style.UnderlineSpan
import android.util.AttributeSet
import android.view.View
import android.widget.FrameLayout
import androidx.annotation.OptIn
import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.SubtitleView
import de.paulherter.swiftly.design.SwiftlyMotion
import org.json.JSONObject
import kotlinx.coroutines.launch
import kotlin.math.max
import kotlin.math.min
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/**
 * **The text subtitles, drawn like the Apple overlay draws them** (`SubtitleOverlay.swift`), on phone and TV.
 *
 * Media3's own `SubtitleView` paints the outline and shadow at a fixed 2 dp and in the system's regular
 * typeface, so on a big picture the outline was thin next to the Apple one and the letters lighter
 *. This view draws the same recipe as the shared overlay:
 * Inter SemiBold; size = picture height x 6.25 % x the look's scale; the outline is the look's percent of
 * the font size (the Apple stroke width is `2 x percent`, centred on the edge, drawn behind the fill, black
 * at 90 %); Hebrew, Indic and South-East-Asian runs get 75 %, Arabic-like runs 60 % of it (`SubtitleScript`). Bitmap cues (PGS, VobSub) stay with Media3's own view.
 */
@OptIn(UnstableApi::class)
class CaptionLayer @JvmOverloads constructor(context: Context, attrs: AttributeSet? = null) : FrameLayout(context, attrs) {
    private val bitmaps = SubtitleView(context).apply {
        setApplyEmbeddedStyles(true)
        setApplyEmbeddedFontSizes(false)
    }
    val text = TextCaptionView(context)

    init {
        addView(bitmaps, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(text, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    /** Media3's cue output: pictures go to Media3's view, text to ours. */
    fun setCues(cues: List<Cue>) {
        bitmaps.setCues(cues.filter { it.bitmap != null })
        text.setCues(cues.filter { it.bitmap == null }.mapNotNull { it.text })
    }

    /** The look as `Kern.subtitleLookFacts` hands it out. */
    fun apply(facts: JSONObject?) {
        raised = facts?.optBoolean("raised") ?: false
        text.apply(facts)
        bitmapMarginApply()
    }

    private var raised = false

    /**
     * **Clearance above the controls** (px from the bottom edge): while the controls show, the captions stand at least this far up
     * (`swiftly_rules::subtitle_lift`, the rule Apple's overlay uses too); the larger of this and the look's margin wins. The move there
     * is [SubtitleClearanceEffect]'s, which sets it on every frame.
     */
    private var clearance = 0f

    fun clearanceSet(px: Float) {
        if (px == clearance) return
        clearance = px
        clearanceApply()
    }

    private fun clearanceApply() {
        text.clearancePx = clearance
        bitmapMarginApply()
    }

    /** Picture cues (PGS) that carry no position of their own sit at the same margin as the text. */
    private fun bitmapMarginApply() {
        if (height > 0) bitmaps.setBottomPaddingFraction(maxOf(SubtitleMargin.px(height, resources.displayMetrics.density, raised), clearance) / height)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        bitmapMarginApply()
    }
}

/**
 * Contract line 8a, the same on every platform (Apple: `SubtitleOverlay.margin(raised:pictureHeight:)`): the text's lowest
 * edge is 16 dp above the bottom edge of the picture; raised, 7 % of the picture height more.
 */
object SubtitleMargin {
    const val BASE_DP = 16f
    const val RAISED_FRACTION = 0.07f
    fun px(pictureHeight: Int, density: Float, raised: Boolean): Float =
        BASE_DP * density + if (raised) RAISED_FRACTION * pictureHeight else 0f
}

/** One sort of script, as `SubtitleScript.Density`. */
internal enum class ScriptDensity(val outlineScale: Float) { PLAIN(1f), DENSE(0.75f), CONNECTED(0.6f) }

internal object CaptionScript {
    fun densityOf(cp: Int): ScriptDensity? = when (cp) {
        in 0x0600..0x06FF, in 0x0700..0x074F, in 0x0750..0x077F, in 0x0780..0x07BF, in 0x07C0..0x07FF,
        in 0x08A0..0x08FF, in 0xFB50..0xFDFF, in 0xFE70..0xFEFF -> ScriptDensity.CONNECTED
        in 0x0590..0x05FF, in 0xFB1D..0xFB4F, in 0x0900..0x0DFF, in 0x0E00..0x0EFF, in 0x0F00..0x0FFF,
        in 0x1000..0x109F, in 0x1780..0x17FF, in 0x19E0..0x19FF -> ScriptDensity.DENSE
        else -> when (Character.getType(cp).toByte()) {
            Character.UPPERCASE_LETTER, Character.LOWERCASE_LETTER, Character.TITLECASE_LETTER,
            Character.MODIFIER_LETTER, Character.OTHER_LETTER -> ScriptDensity.PLAIN
            else -> null
        }
    }

    /** The line cut into runs of one density (UTF-16 ranges); neutral characters join the run before them. */
    fun runs(line: CharSequence): List<Triple<Int, Int, ScriptDensity>> {
        val out = ArrayList<Triple<Int, Int, ScriptDensity>>()
        var start = 0
        var current: ScriptDensity? = null
        var i = 0
        while (i < line.length) {
            val cp = Character.codePointAt(line, i)
            val found = densityOf(cp)
            if (found != null) {
                val now = current
                if (now != null && now != found) { out.add(Triple(start, i, now)); start = i }
                current = found
            }
            i += Character.charCount(cp)
        }
        if (line.isNotEmpty()) out.add(Triple(start, line.length, current ?: ScriptDensity.PLAIN))
        return out
    }
}

/** Draws a stroke (outline) of the characters it covers: used for the outline passes. */
private class StrokeSpan(private val width: Float, private val color: Int) : CharacterStyle() {
    override fun updateDrawState(ds: TextPaint) {
        ds.style = Paint.Style.STROKE
        ds.strokeWidth = width
        ds.strokeJoin = Paint.Join.ROUND
        ds.color = color
        // The shadow stays: like the Apple layer it falls from the outline's own silhouette (the paint carries it).
        ds.bgColor = Color.TRANSPARENT
    }
}

/** Draws nothing for the characters it covers (they belong to another pass). */
private class InvisibleSpan : CharacterStyle() {
    override fun updateDrawState(ds: TextPaint) { ds.color = Color.TRANSPARENT; ds.bgColor = Color.TRANSPARENT; ds.clearShadowLayer() }
}

class TextCaptionView @JvmOverloads constructor(context: Context, attrs: AttributeSet? = null) : View(context, attrs) {
    /** Last cue text on screen, for tests and logs. */
    var shownText: String = ""
        private set

    private var cues: List<CharSequence> = emptyList()
    private var fraction = 0.0625f * 0.82f
    private var fill = Color.WHITE
    private var thickness = 3
    private var shadow = false
    private var background = false
    private var boxAlpha = 160
    private var boxRgb = 0
    /** The system's own caption typeface ("Wie im System"), `null`: ours. */
    private var face: Typeface? = null
    private var keepFileStyle = true
    private var raised = false

    /** The captions stand at least this far (px) from the bottom: the clearance above the controls ([CaptionLayer.clearanceSet]). */
    var clearancePx = 0f
        set(v) { if (field != v) { field = v; invalidate() } }

    private val typeface: Typeface by lazy { inter(context) }

    fun setCues(c: List<CharSequence>) {
        cues = c.filter { it.isNotBlank() }
        shownText = cues.joinToString("\n") { it.toString() }
        invalidate()
    }

    fun apply(f: JSONObject?) {
        if (f != null) {
            fraction = f.optDouble("fraction", 0.0625 * 0.82).toFloat()
            fill = 0xFF000000.toInt() or f.optInt("rgb", 0xFFFFFF)
            thickness = if (f.optString("edge") == "outline") f.optInt("thickness", 3) else 0
            // The switch adds the shadow to the outline too (SubtitleOverlay.swift `show`), as the example shows it.
            shadow = f.optBoolean("shadow", f.optString("edge") == "shadow")
            background = f.optBoolean("background")
            boxAlpha = f.optInt("boxAlpha", 160)
            boxRgb = f.optInt("boxRgb", 0)
            face = if (f.optBoolean("systemFace")) SystemCaptions.typeface ?: Typeface.DEFAULT else null
            keepFileStyle = f.optBoolean("keepFileStyle", true)
            raised = f.optBoolean("raised")
        }
        invalidate()
    }

    /** One cue placed on the picture: its layouts and the whole-pixel spot of its top left corner. */
    private class Placed(val layouts: Layouts, val x: Float, val top: Float)

    /** Draws the captions on top of whatever `canvas` holds, the picture being `w` x `h`. */
    private fun paint(canvas: Canvas, w: Int, h: Int) {
        if (cues.isEmpty() || w < 2 || h < 2) return
        val size = h * fraction
        var bottom = h - maxOf(SubtitleMargin.px(h, resources.displayMetrics.density, raised), clearancePx)
        val placed = ArrayList<Placed>()
        for (cue in cues.asReversed()) {
            val layouts = layoutsFor(cue, size, (w * 0.9f).roundToInt())
            val top = bottom - layouts.fill.height.toFloat()
            // Whole pixels: a line that starts on half a pixel is blurred on both edges of every stem.
            placed.add(Placed(layouts, ((w - layouts.fill.width) / 2f).roundToInt().toFloat(), top.roundToInt().toFloat()))
            bottom = top - size * 0.25f
        }
        // The box first, behind every cue, in one go: the caption box is ONE surface (`SubtitleOverlay.boxPath`).
        if (background) drawBox(canvas, placed, size)
        for (p in placed) {
            canvas.save()
            canvas.translate(p.x, p.top)
            // **Both outline passes lie behind the letters** (as on Apple since the thin-letter fix, and as VLC and
            // libass draw it): a stroke centred on the edge and painted over the fill ate half its width out of
            // every Latin letter, so a thick outline left thin letters.
            p.layouts.behind?.draw(canvas)
            p.layouts.latin?.draw(canvas)
            p.layouts.fill.draw(canvas)
            canvas.restore()
        }
    }

    override fun onDraw(canvas: Canvas) = paint(canvas, width, height)

    /** The captions on a flat ground, `w` x `h`: what the player draws, for tests. */
    fun renderOn(ground: Int, w: Int, h: Int): Bitmap {
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        c.drawColor(ground)
        paint(c, w, h)
        return bmp
    }

    /** The captions on a copy of `base` (a video frame), the picture being its size: what the player draws over that frame, for tests. */
    fun renderOver(base: Bitmap): Bitmap {
        val bmp = base.copy(Bitmap.Config.ARGB_8888, true)
        paint(Canvas(bmp), bmp.width, bmp.height)
        return bmp
    }

    private class Layouts(val behind: StaticLayout?, val fill: StaticLayout, val latin: StaticLayout?)

    private fun paintOf(size: Float, style: Paint.Style = Paint.Style.FILL) = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG).apply {
        this.typeface = face ?: this@TextCaptionView.typeface
        textSize = size
        color = fill
        this.style = style
    }

    private fun layoutsFor(cue: CharSequence, size: Float, maxWidth: Int): Layouts {
        val plain = cue.toString()
        val runs = CaptionScript.runs(plain)
        // The Apple stroke is `2 x percent` of the font size; Skia strokes come out about 10 % lighter than CoreText's at the
        // same width, measured against the Apple render (`STROKE_MATCH`).
        val strokeWidth = size * thickness * 2f / 100f * STROKE_MATCH
        val outlineColor = Color.argb(230, 0, 0, 0)
        fun make(spannable: CharSequence, p: TextPaint, width: Int): StaticLayout =
            StaticLayout.Builder.obtain(spannable, 0, spannable.length, p, width)
                .setAlignment(Layout.Alignment.ALIGN_CENTER).setIncludePad(false).build()

        // The file's colours and slants only with "keep the file's style"; its sizes never apply.
        val styled = SpannableStringBuilder(plain)
        if (keepFileStyle && cue is android.text.Spanned) {
            for (span in cue.getSpans(0, cue.length, Any::class.java)) {
                val keep = span is ForegroundColorSpan || span is BackgroundColorSpan || span is StyleSpan ||
                    span is UnderlineSpan || span is StrikethroughSpan
                if (keep) styled.setSpan(span, cue.getSpanStart(span), cue.getSpanEnd(span), cue.getSpanFlags(span))
            }
        }
        fun shadowed(p: TextPaint) = p.also { if (shadow) it.setShadowLayer(0.01f, 0f, size * 0.04f, Color.argb(160, 0, 0, 0)) }
        // With an outline the shadow belongs to the outline pass (Apple: the shadow is the outline layer's), without it to the letters.
        val paint = if (thickness == 0) shadowed(paintOf(size)) else paintOf(size)
        val probe = make(styled, paint, maxWidth)
        var widest = 0f
        for (i in 0 until probe.lineCount) widest = max(widest, probe.getLineWidth(i))
        val width = min(maxWidth, widest.roundToInt() + (size * 0.0f).roundToInt() + 2)
        val fillLayout = if (width == probe.width) probe else make(styled, paint, width)
        if (thickness == 0) return Layouts(null, fillLayout, null)

        fun pass(forComplex: Boolean): StaticLayout? {
            val s = SpannableStringBuilder(plain)
            if (keepFileStyle && cue is android.text.Spanned) {
                for (span in cue.getSpans(0, cue.length, StyleSpan::class.java)) {
                    s.setSpan(span, cue.getSpanStart(span), cue.getSpanEnd(span), cue.getSpanFlags(span))
                }
            }
            var any = false
            for ((from, to, density) in runs) {
                val complex = density != ScriptDensity.PLAIN
                if (complex == forComplex) {
                    // Behind the letters only the outside is seen: `outlineScale` of the outline, as on Apple.
                    s.setSpan(StrokeSpan(strokeWidth * (if (complex) density.outlineScale else 1f), outlineColor), from, to, Spannable.SPAN_INCLUSIVE_INCLUSIVE)
                    any = true
                } else {
                    s.setSpan(InvisibleSpan(), from, to, Spannable.SPAN_INCLUSIVE_INCLUSIVE)
                }
            }
            return if (any) make(s, shadowed(paintOf(size)), width) else null
        }
        return Layouts(behind = pass(true), fill = fillLayout, latin = pass(false))
    }

    /** One rounded box behind all lines of a cue, in one piece (the core's `subtitle_box`, the same on every platform); cues stand apart. */
    private fun drawBox(canvas: Canvas, placed: List<Placed>, size: Float) {
        val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(boxAlpha, Color.red(boxRgb), Color.green(boxRgb), Color.blue(boxRgb)) }
        for (p in placed) {
            val layout = p.layouts.fill
            val lines = (0 until layout.lineCount).flatMap { i ->
                listOf(p.x + layout.getLineLeft(i), p.top + layout.getLineTop(i), layout.getLineWidth(i), (layout.getLineBottom(i) - layout.getLineTop(i)).toFloat())
            }
            val points = KernRules.subtitleBox(lines, size)
            if (points.size < 6) continue
            canvas.drawPath(android.graphics.Path().apply {
                moveTo(points[0], points[1])
                for (k in 2 until points.size step 2) lineTo(points[k], points[k + 1])
                close()
            }, fill)
        }
    }

    companion object {
        /** Skia-to-CoreText stroke match, fitted on the standard, "Paul" and shadow looks (subtitle-reference.json). */
        const val STROKE_MATCH = 1.1f
        @Volatile private var cached: Typeface? = null

        /** Inter 18pt SemiBold, the very file the Apple overlay draws with (shipped as `assets/fonts/Inter-SemiBold.ttf`). */
        fun inter(context: Context): Typeface {
            cached?.let { return it }
            val built = runCatching { Typeface.createFromAsset(context.assets, "fonts/Inter-SemiBold.ttf") }.getOrNull()
                ?: Typeface.create(Typeface.DEFAULT, 600, false)
            cached = built
            return built
        }
    }
}

/** The player follows the stored look: a change (settings page, sync from another device, the system's caption settings) applies at once. */
fun PlayerEngine.followLook(settings: Settings, scope: kotlinx.coroutines.CoroutineScope): kotlinx.coroutines.Job =
    scope.launch { androidx.compose.runtime.snapshotFlow { settings.subtitleLook to SystemCaptions.version }.collect { (look, _) -> lookSet(look) } }

/** Where the bottom controls start, measured in the window (`top` from the window's top edge); `top < 0` until the first measure. */
class ControlsTop {
    var top by androidx.compose.runtime.mutableFloatStateOf(-1f)
    var rootHeight by androidx.compose.runtime.mutableFloatStateOf(0f)
}

/** Put on the bottom controls (the seek bar): reports their top edge into [into]. */
fun androidx.compose.ui.Modifier.measureControlsTop(into: ControlsTop): androidx.compose.ui.Modifier =
    this.onGloballyPositioned { c ->
        into.top = c.positionInRoot().y
        into.rootHeight = c.findRootCoordinates().size.height.toFloat()
    }

/**
 * **The subtitles stand above the seek bar while the controls show**, and settle back when they fade: the clearance is the core's rule
 * (`KernRules.subtitleClearance`). 8 dp stay between the lowest line and the bar.
 *
 * On the phone they move on the controls' own springs, so both move as one (iOS `controlsSpring`): up, and down for a [layer], on the
 * select role, else down on the sheet role. The TV keeps its one move. With Reduce Motion they jump (the system's zero duration scale).
 */
@androidx.compose.runtime.Composable
fun SubtitleClearanceEffect(engine: PlayerEngine, controlsUp: Boolean, measured: ControlsTop, layer: Boolean = false, tv: Boolean = false) =
    SubtitleClearanceEffect(engine, controlsUp, measured, layer, tv) { engine.captionClearanceSet(it) }

/** The same move for captions outside the film player (the TV's live picture): [set] places them, [owner] is what carries them. */
@androidx.compose.runtime.Composable
fun SubtitleClearanceEffect(owner: Any, controlsUp: Boolean, measured: ControlsTop, layer: Boolean, tv: Boolean, set: (Float) -> Unit) {
    val spacing = with(androidx.compose.ui.platform.LocalDensity.current) { 8.dp.toPx() }
    val stand = androidx.compose.runtime.remember(owner) { androidx.compose.animation.core.Animatable(0f) }
    androidx.compose.runtime.LaunchedEffect(owner, controlsUp, measured.top, measured.rootHeight) {
        val px = if (controlsUp && measured.top >= 0f && measured.rootHeight > 0f) KernRules.subtitleClearance(measured.rootHeight, measured.top, spacing) else 0f
        val curve: androidx.compose.animation.core.FiniteAnimationSpec<Float> = when {
            tv -> androidx.compose.animation.core.tween(250, easing = { t -> 1f - (1f - t) * (1f - t) * (1f - t) })
            controlsUp || layer -> SwiftlyMotion.spec(SwiftlyMotion.Role.Select)
            else -> SwiftlyMotion.spec(SwiftlyMotion.Role.Sheet)
        }
        stand.animateTo(px, curve) { set(value) }
        set(px)
    }
}

/**
 * The host of the captions in the player's Compose stack (r12-r8): placed after the controls' veil and before the control buttons, so the
 * captions stand above the scrim (full brightness) and below the buttons, as `SubtitleOverlay` does on Apple. It takes no touches.
 * Not [shown] behind the start's loader: a film resumed with a subtitle has its line before its picture.
 */
@androidx.compose.runtime.Composable
fun CaptionHost(player: PlayerEngine, area: Array<android.widget.FrameLayout?>, shown: Boolean) {
    androidx.compose.ui.viewinterop.AndroidView(
        factory = { ctx -> android.widget.FrameLayout(ctx).also { area[0] = it; player.attachCaptions(it) } },
        update = { it.visibility = if (shown) android.view.View.VISIBLE else android.view.View.INVISIBLE },
        modifier = androidx.compose.ui.Modifier.fillMaxSize().testTag(CAPTION_HOST_TAG))
}

/** The semantics tag the z-order test finds the host by. */
const val CAPTION_HOST_TAG = "caption-host"
