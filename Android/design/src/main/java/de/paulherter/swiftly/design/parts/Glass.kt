// Twin of Parts/Glass.swift: one glass for the whole app and every device (Studio round 6, `design/tokens/tokens-final.json`
// glassLevels). Flat, no shadow inside, no bulge: blur, a tint that carries most of the glass (`glass.button`), a multiply that keeps
// the backdrop's colour (`glass.multiply`), a bright knee that lets a bright backdrop show through more (`glass.bright-scale` +
// `glass.bright-knee`), a darken cap that keeps white text readable on it (`glass.darken-cap`), an even light breath (`glass.lift`) and the hairline rim. Text and symbols on it are pure white (`text.on-glass`). Every button disc, chip, segment,
// menu and sheet takes it through `swiftlyGlass`; no other part builds its own material or button surface.
// Not glass: the tab bar, the mini player, the veil behind the hold menu.
package de.paulherter.swiftly.design.parts

import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.Zero
import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.isSupported
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.statusBars
import de.paulherter.swiftly.design.BackdropStop
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.ShadowToken
import de.paulherter.swiftly.design.SwiftlyLook
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.hazeBlur
import kotlin.math.cos
import kotlin.math.sin

object SwiftlyGlass {
    /**
     * Same names as the SwiftUI levels (Knopf, Chip, Menü, Blatt, Vollbild). One tint for buttons, chips, menus and sheets
     * (`glass.button`); only the player's full-screen menu keeps the sheet tint (it ends at the screen's edge over moving video).
     * [shared]: the recipe's backdrop layers (multiply, darken cap, light breath), every level but the full-screen menu.
     */
    enum class Level(val tint: ColorToken, val blurRadius: Float, val large: Boolean, val edgeToEdge: Boolean, val shadow: ShadowToken, val shared: Boolean = true) {
        Knopf(SwiftlyTokens.Colors.glassButton, SwiftlyTokens.Blur.glassSmall.radius, false, false, SwiftlyTokens.Shadows.glassSmall),
        Chip(SwiftlyTokens.Colors.glassButton, SwiftlyTokens.Blur.glassSmall.radius, false, false, SwiftlyTokens.Shadows.glassSmall),
        Menue(SwiftlyTokens.Colors.glassButton, SwiftlyTokens.Blur.glass.radius, true, false, SwiftlyTokens.Shadows.glassSheet),
        Blatt(SwiftlyTokens.Colors.glassButton, SwiftlyTokens.Blur.glass.radius, true, false, SwiftlyTokens.Shadows.glassSheet),
        Vollbild(SwiftlyTokens.Colors.glassSheet, SwiftlyTokens.Blur.glass.radius, true, true, SwiftlyTokens.Shadows.glassSmall, shared = false),
    }

    /** The hairline's width in dp: 0.5 on touch and desktop; the TV, seen from 3 m, takes `backdrop.glass.rim-width-tv` (tvOS points / 2). */
    @Composable
    @androidx.compose.runtime.ReadOnlyComposable
    fun rimWidth(): Dp =
        if (de.paulherter.swiftly.design.parts.SwiftlyDevice.current == de.paulherter.swiftly.design.parts.SwiftlyDevice.Tv)
            (SwiftlyTokens.Backdrop.glassRimWidthTv / SwiftlyTokens.TV.factor).dp
        else SwiftlyTokens.Backdrop.glassRimWidth.dp

    /** The rim runs along `glassRimAngle` (degrees, 0 = up): bright where it starts, faint where it ends. */
    fun rim(large: Boolean): Brush {
        val stops: List<BackdropStop> = if (large) SwiftlyTokens.Backdrop.glassRimLarge else SwiftlyTokens.Backdrop.glassRim
        val r = Math.toRadians(SwiftlyTokens.Backdrop.glassRimAngle.toDouble())
        // UnitPoints of the SwiftUI gradient: start at angle+180, end at angle.
        val sx = 0.5f - sin(r).toFloat() / 2; val sy = 0.5f + cos(r).toFloat() / 2
        val ex = 0.5f + sin(r).toFloat() / 2; val ey = 0.5f - cos(r).toFloat() / 2
        return RelativeLinearGradient(stops.map { it.at to SwiftlyTokens.Colors.baseWhite.color.copy(alpha = it.alpha) }, Offset(sx, sy), Offset(ex, ey))
    }

    /**
     * Haze's blur radius per iOS blur radius. A sheet or menu blurred at the token's radius spread a poster edge about half as far
     * as the iPhone's (iPhone: the grey of a poster reaches the gap between two posters, Android at 1x: a third of it); at 2.125x
     * (the factor the edge veils were measured at, see `EdgeBlur.kt`) the spread matches.
     */
    const val hazePerIosSigma = SwiftlyLook.Calibration.androidHazePerIosSigma

    /** Radius of the system's thin material on iOS, which the mini player's `.ultraThinMaterial` blurs with. */
    const val systemRadius = SwiftlyLook.Calibration.iosSystemRadius

    /**
     * The grey the iOS glass gets from the system material its blur is made of, between the blur and the tint. The recipe in the tokens
     * does not name it, so without it Android's glass stood at 31 on a black page against the iPhone's 36, and too bright over a
     * medium picture (75 against 66).
     */
    val glassMaterial = Color(red = SwiftlyLook.Calibration.androidGlassMaterialR, green = SwiftlyLook.Calibration.androidGlassMaterialG, blue = SwiftlyLook.Calibration.androidGlassMaterialB, alpha = (SwiftlyLook.Calibration.androidGlassMaterialAlpha * 255).toInt())

    /** Blur needs RenderEffect (API 31); below it, like Reduce Transparency on iOS, the tint turns nearly opaque. */
    val blurAvailable: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

    /**
     * Small glass over the video (the player's buttons and pills). Measured on iOS with the real blur pass (a still test frame of
     * fine vertical stripes, buttons fitted as `gain * gauss(picture, sigma) + lift`): sigma 6.5 to 8.5 pt for the radius-8 glass,
     * gain 0.63 to 0.64, lift 10 to 12 levels. Without a blur the stripes ran through the buttons at full contrast.
     */
    const val pictureSigmaPerRadius = SwiftlyLook.Calibration.androidPictureSigmaPerRadius

}

/**
 * A small, live copy of the video surface for the glass that stands over it, and [area], where that surface lies in the window
 * (px). The video is a `SurfaceView` that the system composes on its own, so no blur in the app's drawing can read it.
 */
class SwiftlyPlayerPicture(
    val image: androidx.compose.ui.graphics.ImageBitmap,
    val area: androidx.compose.ui.geometry.Rect,
    /** What the player draws over the video under its buttons (its veil), drawn here over the whole window. */
    val veil: (androidx.compose.ui.graphics.drawscope.DrawScope.() -> Unit)? = null,
)

/**
 * **The dark veil under controls that fade over a film (the players).** The controls, glass and signs, take the one presence as it is, the
 * veil the late part of it, so the film comes back bright only when they are nearly gone (Apple's `SwiftlyVeilCurve.veil`).
 */
object SwiftlyVeilCurve {
    fun veil(presence: Float): Float { val gone = 1f - presence.coerceIn(0f, 1f); return 1f - gone * gone }
}

/**
 * **Glass over a film** (Apple's `SwiftlyVideoGlass`): blur and one dark tint, no blend layers, nothing in it lighter than the tint. The
 * video is a surface the system composes on its own, and a fading group is a layer of its own: blend layers read "nothing" there and
 * show their bare grey (F-241). So over a film everything on the glass follows the opacity of its group alone.
 */
internal object SwiftlyVideoGlass {
    /** [blurred]: a blur of the picture lies under the tint. The TV has none, nor does a player whose copy of the picture is missing. */
    fun tint(blurred: Boolean): Color = Color(0xFF29292B).copy(alpha = if (blurred) 0.675f else 0.82f)
}

/** The player's live picture copy (see [SwiftlyPlayerPicture]); `null` outside the player and where the glass blurs something else. */
val LocalSwiftlyPlayerPicture = androidx.compose.runtime.compositionLocalOf<androidx.compose.runtime.State<SwiftlyPlayerPicture?>?> { null }

/**
 * Draws the part of the player's picture that lies under this element, blurred with a Gaussian of [sigma] (on the GPU, a margin of
 * three sigma around the element so its edges are fed like the middle). Draws nothing while no copy is there.
 */
fun Modifier.swiftlyPictureUnder(picture: androidx.compose.runtime.State<SwiftlyPlayerPicture?>, sigma: androidx.compose.ui.unit.Dp): Modifier = composed {
    val layer = androidx.compose.ui.graphics.rememberGraphicsLayer()
    val at = remember { androidx.compose.runtime.mutableStateOf(Offset.Zero) }
    val windowSize = remember { androidx.compose.runtime.mutableStateOf(androidx.compose.ui.geometry.Size.Zero) }
    onGloballyPositioned {
        at.value = it.positionInWindow()
        var root = it; while (true) { root = root.parentLayoutCoordinates ?: break }
        windowSize.value = androidx.compose.ui.geometry.Size(root.size.width.toFloat(), root.size.height.toFloat())
    }.drawBehind {
        val pic = picture.value ?: return@drawBehind
        val s = sigma.toPx()
        val margin = kotlin.math.ceil(3 * s)
        val w = (size.width + 2 * margin).toInt(); val h = (size.height + 2 * margin).toInt()
        if (w <= 0 || h <= 0) return@drawBehind
        // RenderEffect takes a radius and blurs with sigma = 0.57735 * radius + 0.5 (hwui `Blur::convertRadiusToSigma`).
        val radius = ((s - 0.5f) / 0.57735f).coerceAtLeast(0.1f)
        layer.renderEffect = androidx.compose.ui.graphics.BlurEffect(radius, radius, androidx.compose.ui.graphics.TileMode.Clamp)
        val origin = at.value
        val window = windowSize.value
        layer.record(androidx.compose.ui.unit.IntSize(w, h)) {
            drawRect(SwiftlyTokens.Colors.baseBlack.color)
            drawImage(
                pic.image,
                dstOffset = androidx.compose.ui.unit.IntOffset((pic.area.left - origin.x + margin).toInt(), (pic.area.top - origin.y + margin).toInt()),
                dstSize = androidx.compose.ui.unit.IntSize(pic.area.width.toInt(), pic.area.height.toInt()),
                filterQuality = androidx.compose.ui.graphics.FilterQuality.Low,
            )
            val veil = pic.veil
            if (veil != null && window.width > 0) translate(margin - origin.x, margin - origin.y) {
                // A scope of the window's size, so the veil's bands land where they lie on screen.
                val own = drawContext.size
                drawContext.size = window
                veil()
                drawContext.size = own
            }
        }
        translate(-margin, -margin) { drawLayer(layer) }
    }
}

/**
 * The opaque card a glass stands on (a sheet from below), or `null` on a page. iOS blurs what is drawn behind the glass, so on a
 * card the chip glass shows the card lifted by the material, lighter than the card with its rim; Haze blurs the page source,
 * which lies under the sheet, and the segments of the looks panel came out near-black (round 7, cell 19). On a card the glass
 * takes this colour as its blurred ground instead.
 */
val LocalSwiftlyGlassGround = androidx.compose.runtime.compositionLocalOf<Color?> { null }

/**
 * Set once around a whole player (phone, tablet and TV, film and live; Apple's `swiftlyGlassOverVideo()`): every glass in it, on the
 * film and on the player's sheets, is [SwiftlyVideoGlass]. The video is composed by the system under a see-through window, so the
 * recipe's blends would read "nothing" there and paint an opaque grey plate.
 */
val LocalSwiftlyOverVideo = androidx.compose.runtime.staticCompositionLocalOf { false }

/**
 * The glass behind content, in [shape]. [blur] 0…1 fades the blur in (sheets rising). [pressed] adds the pressed fill and
 * the press scale. [overPicture]: the glass stands on the player, over the video surface or the player's menu glass, which no
 * blur can read. iOS blurs the live picture there and the disc shows the video through its tint; the near-opaque fallback drew
 * a black disc (runde8 cells 13–15). So over the picture the glass is [SwiftlyVideoGlass], with or without a blur.
 */
fun Modifier.swiftlyGlass(level: SwiftlyGlass.Level, shape: Shape, pressed: Boolean = false, blur: Float = 1f, overPicture: Boolean = false,
                          /** Off: no edge line (the TV's open tab, as `SwiftlyTopTabTV`). */
                          rim: Boolean = true): Modifier = composed {
    val haze = LocalSwiftlyHaze.current
    val ground = LocalSwiftlyGlassGround.current
    // Small glass right on the video: the picture's live copy, blurred as the iPhone blurs the live picture.
    val picture = LocalSwiftlyPlayerPicture.current
        ?.takeIf { overPicture && !level.large && ground == null && SwiftlyGlass.blurAvailable }
    val blurred = SwiftlyGlass.blurAvailable && haze != null && ground == null && picture == null
    // On a card the blur of the card is the card itself (a flat ground): drawn as it, then lit and tinted like blurred glass.
    val lit = blurred || ground != null || overPicture
    val reduce = LocalReduceMotion.current
    val scale by animateFloatAsState(
        if (pressed && !reduce) SwiftlyTokens.State.pressedGlass else 1f,
        SwiftlyMotion.spec(if (pressed) SwiftlyMotion.Role.Instant else SwiftlyMotion.Role.Press, reduceMotion = reduce, visibilityThreshold = SwiftlyMotion.ScaleThreshold),
        label = "glassPress",
    )
    // The pressed tone comes at once and runs out with the scale (GlassButton.swift, one animation for both).
    val pressTone by animateAlphaAsState(
        if (pressed) 1f else 0f, if (pressed) SwiftlyMotion.spec(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), reduce, label = "glassPressTone",
    )
    var m: Modifier = this.graphicsLayer { scaleX = scale; scaleY = scale }
    val shadow = level.shadow
    if (shadow.alpha > 0f) m = m.shadow((shadow.blur / 2).dp, shape, clip = false, ambientColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = shadow.alpha), spotColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = shadow.alpha))
    m = m.clip(shape)
    if (ground != null) m = m.background(ground, shape)
    // The sheet from below: an opaque ground first, so nothing sharp shines through where the blurred page is transparent (Haze
    // blurs only the page's own drawing, not the tab bar or the window behind it; iOS blurs the whole screen).
    if (blurred && level == SwiftlyGlass.Level.Blatt) m = m.background(SwiftlyTokens.Colors.surfaceBase.color.copy(alpha = 1f), shape)
    if (picture != null) {
        m = m.swiftlyPictureUnder(picture, (level.blurRadius * SwiftlyGlass.pictureSigmaPerRadius * blur.coerceIn(0f, 1f)).dp)
    }
    if (blurred) {
        m = m.hazeBlur(
            input = HazeInput.Sources(haze!!),
            style = HazeBlurStyle { blurRadius((level.blurRadius * SwiftlyGlass.hazePerIosSigma * blur.coerceIn(0f, 1f)).dp); colorEffects(emptyList()) },
        )
    }
    // Under a header veil: the veil's tone at the glass's height over its blur (see [SwiftlyGlassVeil]).
    val veil = LocalSwiftlyGlassVeil.current
    if (blurred && veil != null) m = m.veilTone(veil)
    // The TV draws no blur (its pages carry no haze: a blur pass per frame is too much for a TV box): the glass is the tint and the
    // recipe's layers over the page as it is, at the token's real alpha, not the near-opaque fallback.
    val tv = SwiftlyDevice.current == SwiftlyDevice.Tv
    val litOrTv = lit || tv
    // Over a film: never the blend layers. A card under the glass (a sheet's ground) is no film.
    val plain = level.shared && ground == null && (overPicture || LocalSwiftlyOverVideo.current)
    if (plain) {
        // Without a copy (the picture is black, or the stream is being opened) nothing blurred lies under the glass.
        val copyMissing = picture != null && remember(picture) { androidx.compose.runtime.derivedStateOf { picture.value == null } }.value
        m = m.background(SwiftlyVideoGlass.tint(blurred || (picture != null && !copyMissing)), shape)
    } else {
        // The blur material's grey, the same under every glass on a page, sheet or card (iOS draws all of them with the one pass,
        // `SwiftlyGlassBlurHost`).
        if (level.shared && litOrTv) {
            m = m.background(SwiftlyGlass.glassMaterial.copy(alpha = SwiftlyGlass.glassMaterial.alpha * blur.coerceIn(0f, 1f)), shape)
        }
        m = m.background(level.tint.color.copy(alpha = if (litOrTv) level.tint.alpha else SwiftlyTokens.Backdrop.glassFallback), shape)
        if (level.shared) m = m.swiftlyGlassBackdropLayers(shape, multiplyAndCap = litOrTv)
    }
    if (pressTone > 0f) m = m.background(SwiftlyTokens.Colors.glassPlayerPressed.color.times(pressTone), shape)
    if (rim && !level.edgeToEdge) m = m.border(SwiftlyGlass.rimWidth(), SwiftlyGlass.rim(level.large), shape)
    m
}

/**
 * The recipe's layers over the tinted backdrop (Glass.swift layers 4 to 6): the backdrop keeps its colour and 12 % of its light goes
 * (`glass.multiply`, multiply), the bright knee lets only a bright backdrop show through more (`glass.bright-scale`, color dodge, then
 * `glass.bright-knee`, overlay; below the knee the two cancel out), only a backdrop brighter than the cap is darkened to it
 * (`glass.darken-cap`, darken), then the even light breath (`glass.lift`) so a button stands out on a dark page too. The blends read what is already drawn under the
 * glass in this layer, so they run only where the glass has a backdrop to read ([multiplyAndCap]); the near-opaque fallback
 * (no blur, no ground) takes the light breath alone.
 */
internal fun Modifier.swiftlyGlassBackdropLayers(shape: Shape, multiplyAndCap: Boolean): Modifier = drawBehind {
    val outline = shape.createOutline(size, layoutDirection, this)
    if (multiplyAndCap) {
        drawOutline(outline, SwiftlyTokens.Colors.glassMultiply.color, blendMode = BlendMode.Multiply)
        // Always both or none: each alone changes every backdrop. Android 9 has neither blend (Compose would paint the opaque grey).
        if (BlendMode.ColorDodge.isSupported() && BlendMode.Overlay.isSupported()) {
            drawOutline(outline, SwiftlyTokens.Colors.glassBrightScale.color, blendMode = BlendMode.ColorDodge)
            drawOutline(outline, SwiftlyTokens.Colors.glassBrightKnee.color, blendMode = BlendMode.Overlay)
        }
        drawOutline(outline, SwiftlyTokens.Colors.glassDarkenCap.color, blendMode = BlendMode.Darken)
    }
    drawOutline(outline, SwiftlyTokens.Colors.glassLift.color.copy(alpha = SwiftlyTokens.Colors.glassLift.alpha))
}

/**
 * A surface that lies ON glass (the TV search field on its keyboard sheet): no second glass (no blur, no tint, no multiply), only
 * the shared selection surface (`surface.selected`) and the glass's own rim. Twin of `swiftlyOnGlass(in:)`.
 */
fun Modifier.swiftlyOnGlass(shape: Shape): Modifier = composed {
    clip(shape).background(SwiftlyTokens.Colors.surfaceSelected.color.copy(alpha = SwiftlyTokens.Colors.surfaceSelected.alpha), shape)
        .border(SwiftlyGlass.rimWidth(), SwiftlyGlass.rim(false), shape)
}

/** The tone of [veil] at this element's height, drawn over what lies behind it (the blur of the page without the veil). */
internal fun Modifier.veilTone(veil: SwiftlyGlassVeil): Modifier = composed {
    // A state, read while drawing: a glass that never moves again still redraws once it is placed.
    val center = remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val ground = SwiftlyTokens.Colors.surfaceBase.color
    // The veil runs further down on a page whose header carries more rows than the title (see `LocalSwiftlyTopVeilReach`), and a
    // little less far where it hangs from the screen's top under a shorter status bar (see `SwiftlyEdgeBlur`).
    val pageReach = if (veil.edge == SwiftlyEdge.Top) LocalSwiftlyTopVeilReach.current else Dp.Zero
    val statusReach = if (veil.edge == SwiftlyEdge.Top && veil.mode == SwiftlyEdgeMode.Phone && veil.edgePx() < 1f) {
        (androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + SwiftlyEdgeFade.extraReach - SwiftlyEdgeFade.referenceStatusBar).coerceAtMost(Dp.Zero)
    } else Dp.Zero
    onGloballyPositioned { center.floatValue = it.boundsInRoot().center.y }.drawBehind {
        val height = (SwiftlyEdgeFade.height(veil.edge, veil.mode) + pageReach + statusReach).toPx()
        val fromEdge = if (veil.edge == SwiftlyEdge.Top) center.floatValue - veil.edgePx() else veil.edgePx() - center.floatValue
        val a = SwiftlyEdgeFade.toneAt(veil.edge, fromEdge / height, veil.strength(), veil.mode)
        if (a > 0f) drawRect(ground.copy(alpha = a))
    }
}
