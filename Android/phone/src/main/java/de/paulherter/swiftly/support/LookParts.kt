package de.paulherter.swiftly.support

import android.os.Handler
import android.os.Looper
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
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
import de.paulherter.swiftly.R
import de.paulherter.swiftly.Region
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.smoothRoundedShape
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
import de.paulherter.swiftly.design.parts.SwiftlyLookFan
import de.paulherter.swiftly.design.parts.SwiftlyLookFanIcon
import de.paulherter.swiftly.design.parts.SwiftlyLookMetric
import de.paulherter.swiftly.design.parts.SwiftlyPlanCard
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySegmented
import de.paulherter.swiftly.design.parts.SwiftlySegmentedItem
import kotlin.math.max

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
 */
@Composable
fun LookGlowLayer(color: Color, tint: Color?, strength: Float, modifier: Modifier = Modifier, scrolled: () -> Float = { 0f }) {
    val c by animateColorAsState(color, Motion.change(), label = "schein")
    val n by animateColorAsState(tint ?: color, Motion.change(), label = "schein2")
    val s by animateFloatAsState(strength, Motion.change(), label = "staerke")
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
     * The look's icon as a tile picture. iOS draws a copy of each look's app icon as an image (`LookIcon-*`, `look.tileName`), so the
     * tiles have the icon's own ground; the same pictures are `look_tile_*` here. An icon without one (none yet) falls back to the
     * adaptive layers: they are 108 wide, the launcher shows the middle 72, the same crop here.
     */
    val picture: (AppIcons.Icon) -> (@Composable (Modifier) -> Unit) = { icon ->
        val tile = when (icon.name) {
            "Standard" -> R.drawable.look_tile_original
            "LookNeonNight" -> R.drawable.look_tile_neonnight
            "LookSunset" -> R.drawable.look_tile_sunset
            "LookAurora" -> R.drawable.look_tile_aurora
            "LookIce" -> R.drawable.look_tile_ice
            "LookEmber" -> R.drawable.look_tile_ember
            "LookGold" -> R.drawable.look_tile_gold
            "LookEmerald" -> R.drawable.look_tile_emerald
            "LookHalloween" -> R.drawable.look_tile_halloween
            else -> null
        }
        val draw: @Composable (Modifier) -> Unit = { modifier ->
            if (tile != null) Image(painterResource(tile), null, modifier, contentScale = ContentScale.Crop)
            else Box(modifier) {
                Image(painterResource(icon.background), null, Modifier.fillMaxSize().graphicsLayer { scaleX = 1.5f; scaleY = 1.5f })
                Image(painterResource(icon.foreground), null, Modifier.fillMaxSize().graphicsLayer { scaleX = 1.5f; scaleY = 1.5f })
            }
        }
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

/** Dark glass without a live blur (`glassPill`): white 16 % at 92 %, a 1 px edge. */
fun Modifier.glassPill(): Modifier = this.clip(CircleShape)
    .background(Color(0xFF292929).copy(alpha = 0.92f), CircleShape)
    .border(Dp.Hairline, Color.White.copy(alpha = 0.14f), CircleShape)

/** "Look ausprobieren ›" as a glass pill. */
@Composable
fun LookTryPill(textSize: Float, height: Dp, modifier: Modifier = Modifier) {
    Row(modifier.height(height).glassPill().padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(translated("Look ausprobieren"), style = giftFont(textSize, FontWeight.SemiBold), color = Theme.font, maxLines = 1)
        Symbol(Glyph.AngleRight, 11.dp, color = Theme.font, strength = Strength.Bold)
    }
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
                Box(Modifier.size(26.dp).drawBehind {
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
fun LookMiniPhone(palette: Looks.Palette, delay: Float, modifier: Modifier = Modifier) {
    val up = bob(-6f, 2f, delay)
    val accent = palette.accent.main
    val shape = smoothRoundedShape(14.dp)
    Box(modifier.graphicsLayer { translationY = up() * density }
            .size(104.dp, 208.dp).clip(shape).background(Theme.reason)
            .border(1.dp, Theme.font.copy(alpha = 0.1f), shape)) {
        Box(Modifier.fillMaxWidth().height(64.dp).drawBehind {
            ellipseGradient(Offset(size.width / 2, 0f), size.width * 0.75f, size.height * 0.75f,
                0f to accent.copy(alpha = 0.34f), 1f to accent.copy(alpha = 0f))
        })
        // The title the Start page has instead of a logo, at the scale of this picture.
        Text(translated(Region.Start.title), style = giftFont(11f, FontWeight.Bold), color = Theme.font, maxLines = 1,
             modifier = Modifier.offset(9.dp, 14.dp))
        Symbol(Glyph.HeartFilled, 10.dp, color = Theme.font, modifier = Modifier.align(Alignment.TopEnd).padding(end = 9.dp).offset(y = 16.dp))
        Text(translated("Weiterschauen"), style = giftFont(7.5f, FontWeight.SemiBold), color = Theme.font, maxLines = 1,
             modifier = Modifier.offset(9.dp, 34.dp))
        MiniPoster(86.dp, 48.dp, 5.dp, Modifier.offset(9.dp, 47.dp), progress = 0.44f, accent = accent)
        MiniPoster(40.dp, 60.dp, 4.dp, Modifier.offset(9.dp, 104.dp))
        MiniPoster(40.dp, 60.dp, 4.dp, Modifier.offset(55.dp, 104.dp))
        // The tab bar: a line, four squares, the first in the accent.
        Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(24.dp).drawBehind {
                drawRect(Theme.line, size = androidx.compose.ui.geometry.Size(size.width, 1.dp.toPx()))
            }, horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
            repeat(4) { i ->
                Box(Modifier.size(8.dp).background(if (i == 0) accent else Color(0xFF555555), smoothRoundedShape(2.5.dp)))
            }
        }
    }
}

@Composable
private fun MiniPoster(width: Dp, height: Dp, corner: Dp, modifier: Modifier, progress: Float? = null, accent: Color = Color.Transparent) {
    Box(modifier.size(width, height).clip(smoothRoundedShape(corner))
            .background(Brush.verticalGradient(listOf(Theme.raised, Theme.area)))) {
        if (progress != null) {
            Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(2.5.dp).background(Theme.font.copy(alpha = 0.3f))) {
                Box(Modifier.width(width * progress).height(2.5.dp).background(accent))
            }
        }
    }
}

/**
 * **The support sheet's hero** (`LooksHero`): three small phones in three looks, the middle one in
 * front, fading out above "Look ausprobieren", 252 high.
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
    Box(modifier.fillMaxWidth().height(252.dp)) {
        // The phones end softly above the pill: opaque to 62 %, gone at 90 % of a mask from -40.
        Box(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    val top = -40.dp.toPx()
                    val span = size.height - top
                    drawRect(Brush.verticalGradient(0f to Color.Black, 0.62f to Color.Black, 0.9f to Color.Transparent,
                                                    startY = top, endY = top + span), blendMode = BlendMode.DstIn)
                }) {
            phones.forEach { (palette, at, z) ->
                LookMiniPhone(palette, at[3], Modifier.align(Alignment.TopCenter).zIndex(z)
                    .offset(at[0].dp, at[1].dp).graphicsLayer { rotationZ = at[2] })
            }
        }
        Box(Modifier.align(Alignment.BottomCenter).offset(y = 7.dp).heightIn(min = 44.dp).zIndex(3f).tapOn(tryLooks),
            contentAlignment = Alignment.Center) {
            LookTryPill(13f, 30.dp)
        }
    }
}

// MARK: - Profile

/** The icons of the fan (`IconFan`): name, turn, drop, size, delay. */
private val fanIcons = listOf(
    listOf("LookSunset", -10f, 12f, 60f, 0f),
    listOf("LookNeonNight", -4f, 4f, 60f, 0.3f),
    listOf("Standard", 0f, 0f, 70f, 0.6f),
    listOf("LookAurora", 4f, 4f, 60f, 0.9f),
    listOf("LookGold", 10f, 12f, 60f, 1.2f),
)

@Composable
private fun IconFan() {
    SwiftlyLookFan(fanIcons.map { f -> SwiftlyLookFanIcon(f[0] as String, f[1] as Float, f[2] as Float, f[3] as Float, (f[4] as Float).toDouble()) },
                   stopped = motionReduced(), image = { name, m -> AppLook.picture(AppIcons.forAlias(name))(m) }, corner = Theme.cornerCard.value)
}

/**
 * **"Wähl deinen Look" in the profile** (`SupportLooksCard`): the fan of icons, the line, the pill (`SwiftlyLookCard.Invite`).
 * Opens the panel on the home page.
 */
@Composable
fun SupportLooksCard(app: SwiftlyApplication) {
    SwiftlyLookCard.Invite(top = { IconFan() }, title = translated("Wähl deinen Look"),
        caption = translated("Looks und Icons für alle, die Swiftly am Laufen halten."), pill = translated("Look ausprobieren"),
        chevron = AppLook.glyph(Glyph.AngleRight, Strength.Bold), colors = AppLook.colors, onClick = { openLooksOnHome(app) })
}

/** **The look being worn, with "Ändern"** (`CurrentLook`) in the profile: `SwiftlyLookCard.Current`. */
@Composable
fun CurrentLookCard(app: SwiftlyApplication) {
    val looks = app.looks
    val look = looks.info(looks.palette.value.look)
    SwiftlyLookCard.Current(tile = { LookTileView(looks.tileIcon(look), SwiftlyLookMetric.currentIcon.dp) }, caption = translated("Dein Look"),
        name = look.name, actionTitle = translated("Ändern"), reserve = false, accessibility = translated("Dein Look: %@", look.name),
        colors = AppLook.colors, onClick = { openLooksOnHome(app) })
}

/** **What the support is** (`SupportStatusCard`), supporters only: heart or cup, plan, since when. */
@Composable
fun SupportStatusCard(app: SwiftlyApplication) {
    val support = app.support
    if (!support.isSupporter) return
    val plan = app.store.rememberValue(Support.PLAN).orEmpty()
    val since = support.sinceMillis ?: System.currentTimeMillis()
    val title = when (plan) {
        "monthly" -> translated("Monatlich dabei")
        else -> translated("Unterstützer für immer")
    }
    val locale = java.util.Locale.getDefault()
    fun format(millis: Long, skeleton: String) =
        java.text.SimpleDateFormat(android.text.format.DateFormat.getBestDateTimePattern(locale, skeleton), locale).format(java.util.Date(millis))
    val detail = when (plan) {
        "monthly" -> {
            val c = java.util.Calendar.getInstance().apply { timeInMillis = since; add(java.util.Calendar.MONTH, 1) }
            val price = support.channel.plans.value.firstOrNull { it.plan == "monthly" }?.price.orEmpty()
            translated("Verlängert sich am %@ für %@. Danke, dass du dabeibleibst.", format(c.timeInMillis, "dMMMM"), price)
        }
        else -> translated("Seit %@. Nichts verlängert sich, deine Extras bleiben.", format(since, "dMMMMyyyy"))
    }
    SwiftlyPlanCard.Status(title, detail, AppLook.glyph(Glyph.HeartFilled), AppLook.colors)
}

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
