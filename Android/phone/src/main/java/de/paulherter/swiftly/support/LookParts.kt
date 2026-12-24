package de.paulherter.swiftly.support

import android.os.Handler
import android.os.Looper
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import androidx.compose.ui.layout.ContentScale
import de.paulherter.swiftly.Region
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tapOn
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.AppLogin
import de.paulherter.swiftly.AppRow
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonSize
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyGlyphSlot
import de.paulherter.swiftly.design.parts.SwiftlyLookCard
import de.paulherter.swiftly.design.parts.SwiftlyLookColors
import de.paulherter.swiftly.design.parts.SwiftlyLookMiniature
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySegmented
import de.paulherter.swiftly.design.parts.SwiftlySegmentedItem

// The parts the looks panel, the support sheet and the profile share (`LookGiftSheet`,
// `SupportGrowSheet`, `SupportProfileParts`, `LookAccentDots` on iPhone).

/** The sheets' text: `giftFont(size, weight)`. */
internal fun giftFont(size: Float, weight: FontWeight = FontWeight.Normal) =
    TextStyle(fontFamily = de.paulherter.swiftly.shared.AppFont, fontSize = size.sp, fontWeight = weight)

// MARK: - Light

/**
 * SwiftUI's `EllipticalGradient`: a radial gradient squeezed to `rx` by `ry`. Drawn as a circle of
 * radius `rx`, scaled vertically by `ry / rx` around its center; the rectangle covers the whole area.
 */
internal fun DrawScope.ellipseGradient(center: Offset, rx: Float, ry: Float, vararg stops: Pair<Float, Color>) {
    if (rx <= 0f || ry <= 0f) return
    val k = ry / rx
    scale(1f, k, pivot = center) {
        val top = center.y + (0f - center.y) / k
        val bottom = center.y + (size.height - center.y) / k
        drawRect(Brush.radialGradient(*stops, center = center, radius = rx),
                 topLeft = Offset(0f, top), size = androidx.compose.ui.geometry.Size(size.width, bottom - top))
    }
}

/**
 * **The light at the top of the looks sheets** (`CardLight`): the look's color from the top
 * center, its second tone from the top right corner, 260 high. Moves with `Motion.change`.
 */
@Composable
fun BoxScope.CardLightBackdrop(tone: Color, tint: Color?) {
    val t by animateColorAsState(tone, Motion.change(), label = "licht")
    val n by animateColorAsState(tint ?: tone, Motion.change(), label = "licht2")
    val density = LocalDensity.current
    Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(260.dp).drawBehind {
        val w = size.width
        with(density) {
            ellipseGradient(Offset(w / 2, 0f), w * 0.5f, 130.dp.toPx(),
                0f to t.copy(alpha = 0.30f), 0.45f to t.copy(alpha = 0.12f), 0.75f to t.copy(alpha = 0.03f), 1f to t.copy(alpha = 0f))
            ellipseGradient(Offset(w, 0f), w * 0.6f, 156.dp.toPx(),
                0f to n.copy(alpha = 0.11f), 0.5f to n.copy(alpha = 0.05f), 1f to n.copy(alpha = 0f))
        }
    })
}

/**
 * **The glow of the home page** (`LookGlowLayer`): the look's color from the top center, the
 * second tone from beyond the right edge, as tall as the screen is wide (at least 390 counted).
 * `scrolled` moves it up with the page (read while drawing, so scrolling never recomposes).
 * `fromPicture`: the colour is a picture's and comes in with the soft reveal of the detail pages (`ContentGlow`), not like a change of look.
 */
@Composable
fun LookGlowLayer(color: Color, tint: Color?, strength: Float, modifier: Modifier = Modifier, fromPicture: Boolean = false,
                  scrolled: () -> Float = { 0f }) {
    val calm = de.paulherter.swiftly.shared.motionReduced()
    fun <T> move(): androidx.compose.animation.core.FiniteAnimationSpec<T> =
        if (!fromPicture) Motion.change() else if (calm) Motion.fadeReduced() else de.paulherter.swiftly.design.SwiftlyTokens.Motion.glowFade.spec()
    val c by animateColorAsState(color, move(), label = "schein")
    val n by animateColorAsState(tint ?: color, move(), label = "schein2")
    val s by animateFloatAsState(strength, move(), label = "staerke")
    val width = LocalConfiguration.current.screenWidthDp
    val reach = de.paulherter.swiftly.design.parts.swiftlyGlowReach(de.paulherter.swiftly.design.parts.SwiftlyDevice.current, width.toFloat())
    val density = LocalDensity.current
    Box(modifier.fillMaxWidth().height((reach * 2).dp).drawBehind {
        if (s <= 0.001f) return@drawBehind
        val w = size.width
        val r = with(density) { reach.dp.toPx() }
        val y = -with(density) { scrolled().dp.toPx() }
        ellipseGradient(Offset(w / 2, y), w * 0.75f, r,
            0f to c.copy(alpha = s), 0.35f to c.copy(alpha = 0.62f * s), 0.7f to c.copy(alpha = 0.22f * s), 1f to c.copy(alpha = 0f))
        ellipseGradient(Offset(w * 1.25f, y), w * 0.9f, r * 1.2f,
            0f to n.copy(alpha = 0.36f * s), 0.5f to n.copy(alpha = 0.16f * s), 1f to n.copy(alpha = 0f))
    })
}

// MARK: - Tiles and buttons

/** The colours of the user's look for the looks and support parts (iOS `SwiftlyLookColors.app`). */
object AppLook {
    val colors: SwiftlyLookColors
        @Composable get() = SwiftlyLookColors(page = Theme.reason, surface = Theme.groupsArea, control = Theme.area, raised = Theme.raised,
            text = Theme.font, quiet = Theme.fontQuiet, veryQuiet = Theme.fontVeryQuiet, line = Theme.line,
            border = Color.White.copy(alpha = 0.08f), accent = Theme.accent, onAccent = Theme.onAccent)

    /**
     * The look's icon as a tile picture: the copy of the iPhone's app icon (`LookIcon-*`, `look.tileName`) that `AppIcons` names.
     */
    val picture: (AppIcons.Icon) -> (@Composable (Modifier) -> Unit) = { icon ->
        val draw: @Composable (Modifier) -> Unit = { modifier -> Image(painterResource(icon.tile), null, modifier, contentScale = ContentScale.Crop) }
        draw
    }

    /** An icon of the app in the tone of the place it stands in. */
    fun glyph(glyph: Glyph, strength: Strength = Strength.Normal, filled: Boolean = glyph.filled): SwiftlyGlyphSlot =
        { Symbol(glyph, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = strength, filled = filled) }
}

/** The look's icon as a tile, rounded like an app icon (`SwiftlyLookCard.Tile`). */
@Composable
fun LookTileView(icon: AppIcons.Icon, size: Dp, modifier: Modifier = Modifier) {
    SwiftlyLookCard.Tile(AppLook.picture(icon), size.value, AppLook.colors, modifier)
}

/** The two buttons of the looks sheets (`GiftButton`): the package's primary (white) or secondary (raised) button. */
@Composable
fun GiftButton(text: String, primary: Boolean, modifier: Modifier = Modifier, play: Boolean = false, action: () -> Unit) {
    val look = AppLogin.buttons.copy(surface = Theme.raised)
    SwiftlyButton(text, SwiftlyButtonStyle(if (primary && play) SwiftlyButtonMode.Play else if (primary) SwiftlyButtonMode.Primary else SwiftlyButtonMode.Secondary, look = look), action, modifier.fillMaxWidth())
}

/** The X of a sheet: the family's compact icon button on a surface, 44 to hit. Raised and quiet in the panel, dark glass on the support sheet. */
@Composable
fun LookCloseButton(modifier: Modifier = Modifier, dark: Boolean = false, action: () -> Unit) {
    val look = AppLogin.buttons.copy(surface = if (dark) Color.Black.copy(alpha = 0.4f) else Theme.raised)
    SwiftlyButton(translated("Schließen"), SwiftlyButtonStyle(SwiftlyButtonMode.Icon, size = SwiftlyButtonSize.Compact, stretches = false, look = look), action, modifier,
                  glyph = AppLook.glyph(Glyph.Cross, Strength.Bold))
}

/** The package's segmented control on the raised card of the looks panel (`SwiftlySegmented`). */
@Composable
fun Segments(options: List<Pair<String, String>>, value: String, choose: (String) -> Unit, fit: Boolean = false) {
    // `AppParts.segments` does not set `onCard`: the track is the chip glass with its rim, the thumb the raised surface.
    SwiftlySegmented(options.map { (id, label) -> SwiftlySegmentedItem(id, label) }, value, choose, fit = fit)
}

/** The accent dots (`AccentDots`): 22 each with a ring when chosen, overlapping by 10, 44 to hit. */
@Composable
fun AccentDots(accents: List<Looks.Accent>, chosen: String, choose: (Looks.Accent) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy((-10).dp)) {
        accents.forEach { accent ->
            val on = accent.id == chosen
            val ring by animateFloatAsState(if (on) 1f else 0f, Motion.select(), label = "ring")
            Box(Modifier.size(44.dp).tapOn { choose(accent) }
                    .semantics { role = Role.RadioButton; selected = on; contentDescription = accentName(accent.id) },
                contentAlignment = Alignment.Center) {
                Box(Modifier.size((22f + 2 * SwiftlyTokens.Spacing.xs).dp).drawBehind {
                    val stroke = 1.5.dp.toPx()
                    drawCircle(accent.main, radius = 11.dp.toPx())
                    if (ring > 0f) drawCircle(Theme.font.copy(alpha = ring), radius = size.minDimension / 2 - stroke / 2, style = Stroke(stroke))
                })
            }
        }
    }
}

private fun accentName(id: String): String = when (id) {
    "violet" -> translated("Violett")
    "coral" -> translated("Koralle")
    "gold" -> translated("Gold")
    "emerald" -> translated("Smaragd")
    else -> translated("Türkis")
}

// MARK: - Motion helpers

/** Bobbing up and down forever after `delay` (`easeInOut`, autoreversing); still when motion is reduced. */
@Composable
private fun bob(distance: Float, seconds: Float, delay: Float): () -> Float {
    if (motionReduced()) return { 0f }
    val value = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        kotlinx.coroutines.delay((delay * 1000).toLong())
        value.animateTo(1f, infiniteRepeatable(tween((seconds * 1000).toInt(), easing = EaseInOut), RepeatMode.Reverse))
    }
    return { value.value * distance }
}

// MARK: - The small phones of the support sheet

/** A home page in miniature in a look's colors (`LookMiniPhone`), 104 × 208, bobbing. */
@Composable
private fun LookMiniPhone(palette: Looks.Palette, delay: Float, modifier: Modifier = Modifier) {
    val up = bob(-6f, 2f, delay)
    SwiftlyLookMiniature(AppLook.colors.copy(accent = palette.accent.main), translated(Region.Start.title), translated("Weiterschauen"),
                         AppLook.glyph(Glyph.HeartFilled), Theme.cornerCard.value,
                         modifier.graphicsLayer { translationY = up() * density })
}

/**
 * **The support sheet's hero** (`LooksHero`): three small phones in three looks, the middle one in
 * front, in a 250 high field fading out, and "Look ausprobieren" under them.
 */
@Composable
fun LooksHero(app: SwiftlyApplication, modifier: Modifier = Modifier, tryLooks: () -> Unit) {
    val looks = app.looks
    val phones = remember {
        listOf(
            Triple(looks.paletteFor("""{"look":"original","glow":"soft"}"""), floatArrayOf(-104f, 34f, -8f, 0f), 1f),
            Triple(looks.paletteFor("""{"look":"neonNight","accent":"coral"}"""), floatArrayOf(104f, 34f, 8f, 0.8f), 1f),
            Triple(looks.paletteFor("""{"look":"neonNight"}"""), floatArrayOf(0f, 16f, 0f, 0.4f), 2f),
        )
    }
    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xs / 2).dp)) {
        // The phones end softly above the pill: opaque to 58 %, gone at 88 % of the field.
        Box(Modifier.fillMaxWidth().height(250.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    drawRect(Brush.verticalGradient(0f to Color.Black, 0.58f to Color.Black, 0.88f to Color.Transparent), blendMode = BlendMode.DstIn)
                }) {
            phones.forEach { (palette, at, z) ->
                LookMiniPhone(palette, at[3], Modifier.align(Alignment.TopCenter).zIndex(z)
                    .offset(at[0].dp, at[1].dp).graphicsLayer { rotationZ = at[2] })
            }
        }
        SwiftlyLookCard.Pill(translated("Look ausprobieren"), AppLook.colors, tryLooks,
                             mark = { Symbol(Glyph.Play, 9.dp, color = Theme.accent) })
    }
}

// MARK: - Profile

/** **"Looks" in Darstellung: the look worn, with "Ändern"** (`currentLookRow`), 52 high. */
@Composable
fun CurrentLookRow(app: SwiftlyApplication) {
    val looks = app.looks
    val look = looks.info(JSONObjectOrEmpty(looks.saved.value).optString("look", "original"))
    SwiftlyRow(SwiftlyRowMode.Action, look.name, look = AppRow.look, mark = { LookTileView(looks.tileIcon(look), 32.dp) },
               titleToken = SwiftlyTokens.TypeScale.labelRow.copy(weight = TypeWeight.Medium),
               action = { openLooksOnHome(app) }) {
        Text(translated("Ändern"), style = giftFont(15f, FontWeight.SemiBold), color = Theme.accent)
    }
}

internal fun JSONObjectOrEmpty(json: String): org.json.JSONObject = runCatching { org.json.JSONObject(json) }.getOrElse { org.json.JSONObject() }

// MARK: - Flow

/**
 * **The panel opens on the home page** (`GiftFlow.openLooksOnHome`): home first, the panel 0.18 s
 * later, so the change is seen where it happens. A look that may not be worn is tried on.
 */
fun openLooksOnHome(app: SwiftlyApplication, tryLook: String? = null) {
    val looks = app.looks
    looks.goHome()
    val wait = if (Motion.reduced(app)) 0L else Motion.PageBeforeSheetMs
    Handler(Looper.getMainLooper()).postDelayed({
        val tryOn = tryLook?.takeIf { !looks.mayWear(org.json.JSONObject(looks.switching(it))) }
        looksPanelShow(app, tryOn)
    }, wait)
}

/**
 * **The accent tones move with `Motion.change`** (phone only): `Looks.run` leaves the tones to
 * this, which carries them over in 0.28 s; with reduced motion the change is a short fade.
 */
@Composable
fun LookToneAnimator(app: SwiftlyApplication) {
    val looks = app.looks
    DisposableEffect(Unit) {
        looks.tonesAnimated = true
        onDispose { looks.tonesAnimated = false; Theme.applyTones(looks.palette.value.accent.tones()) }
    }
    val target = looks.palette.value.accent
    val spec = if (motionReduced()) Motion.fadeReduced<Color>() else Motion.change<Color>()
    val main by animateColorAsState(target.main, spec, label = "akzent")
    val light by animateColorAsState(target.light, spec, label = "akzent2")
    val quiet by animateColorAsState(target.quiet, spec, label = "akzent3")
    val on by animateColorAsState(target.on, spec, label = "akzent4")
    val warning = target.tones().warning
    // The animated values are read here, in composition: read only inside `SideEffect` they were not observed, so the tones
    // stopped after the first frame and a look's accent (Neon's violet) never reached the tab bar.
    val tones = Theme.Tones(main, light, quiet, on, warning)
    SideEffect { Theme.applyTones(tones) }
}
