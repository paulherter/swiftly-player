package de.paulherter.swiftly.support

import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.ImageTone
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.BuildConfig
import de.paulherter.swiftly.SheetRequest
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tapOn
import de.paulherter.swiftly.design.parts.SwiftlyLookCard
import de.paulherter.swiftly.design.parts.SwiftlyLookDivider
import de.paulherter.swiftly.design.parts.SwiftlyLookMetric
import de.paulherter.swiftly.design.parts.SwiftlyLookGlow
import de.paulherter.swiftly.design.parts.SwiftlyPlanCard
import de.paulherter.swiftly.design.parts.SwiftlyPlanMetric
import androidx.compose.foundation.layout.widthIn
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyLookRow
import de.paulherter.swiftly.design.parts.SwiftlyLookToggleRow
import de.paulherter.swiftly.design.parts.swiftlyLookGroup
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.unit.DpSize
import de.paulherter.swiftly.Jerk
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.rememberJerk
import de.paulherter.swiftly.rustcore.giftClaimMs
import de.paulherter.swiftly.shared.motionReduced
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import org.json.JSONObject

// MARK: - The looks panel

/** The sheets' side margin (`Theme.sheetInset`). */
private val SheetInset = Theme.sheetInset

/** Android's handle takes 13 dp at the top of every sheet; iOS lays its grabber over the content. */
private val HandleSpace = 13.dp

/**
 * **One looks panel for everything** (profile "Ändern", "Look ausprobieren", Settings, the gift):
 * a strip with every look, what can be changed on it, and one button. A look this person may not
 * wear is only tried on; nothing is stored until the support came through. Rules: `Looks`
 * (the package's `LookTryOn`). Like on iPhone it lies over the home page **without a scrim**, with
 * the look's light at its top, so every change is seen at once.
 */
fun looksPanelShow(app: SwiftlyApplication, tryLook: String? = null) {
    app.sheet.value = SheetRequest(translated("Wähl deinen Look"), emptyList(), null, dimmed = false, heading = false,
        backdrop = { val p = app.looks.palette.value; CardLightBackdrop(p.glowColor, p.glowTint) },
        content = { close -> LooksPanel(app, tryLook, close) }) { }
}

@Composable
private fun LooksPanel(app: SwiftlyApplication, tryLook: String?, close: () -> Unit) {
    val looks = app.looks
    val context = LocalContext.current
    DisposableEffect(Unit) { onDispose { looks.panelClosed(context) } }
    LaunchedEffect(tryLook) { if (tryLook != null) looks.pick(looks.switching(tryLook)) }
    // A look this person may not wear: the panel gives way to the try-on bar, the preview stays.
    LaunchedEffect(looks.previewing.value) { if (looks.previewing.value) { looks.previewKeeps = true; close() } }

    val shown = JSONObject(looks.shown.value)
    val look = looks.info(shown.optString("look", "original"))
    val wearable = looks.mayWear(shown)
    val owned = looks.owned.value
    val list = looks.availableLooks()

    Box(Modifier.fillMaxWidth()) {
    Column(Modifier.fillMaxWidth().heightIn(max = 720.dp).verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
        Box(Modifier.fillMaxWidth()) {
            Text(translated("Wähl deinen Look"), style = giftFont(22f, FontWeight.Bold).copy(letterSpacing = (-0.44f).sp), color = Theme.font,
                 modifier = Modifier.padding(start = SheetInset, end = SheetInset + 40.dp)
                     // iOS's content starts about 12 pt below the card's edge, then `panelTop`: the handle's 13 dp here are that room, so `panelTop` stays whole.
                     .padding(top = SwiftlyLookMetric.panelTop.dp).semantics { heading() })
        }

        // A look only for supporters says so, quietly. The line's room is always there, so the panel keeps its height
        // (iOS `LooksPanel`: `panelNoteHeight` minimum, `panelNoteTop` above).
        Row(Modifier.padding(horizontal = SheetInset).padding(top = SwiftlyLookMetric.panelNoteTop.dp)
                .heightIn(min = SwiftlyLookMetric.panelNoteHeight.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.panelNoteGap.dp)) {
            if (!wearable) {
                Symbol(Glyph.Padlock, 12.dp, color = Theme.fontVeryQuiet, filled = true)
                Text(translated("Nur für Unterstützer"), style = giftFont(13f), color = Theme.fontVeryQuiet)
            }
        }

        // The strip runs to the sheet's edges; its first look starts on the margin, the chosen one is in view.
        val strip = rememberLazyListState()
        val density = LocalDensity.current
        LaunchedEffect(Unit) {
            val index = list.indexOfFirst { it.id == look.id }.coerceAtLeast(0)
            val width = snapshotFlow { strip.layoutInfo.viewportSize.width }.first { it > 0 }
            with(density) {
                val center = SheetInset.toPx() + index * (68.dp + 6.dp).toPx() + 34.dp.toPx()
                strip.scrollBy(center - width / 2f)
            }
        }
        LazyRow(Modifier.fillMaxWidth().padding(top = SwiftlyLookMetric.panelStripTop.dp), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = strip,
                contentPadding = PaddingValues(start = SheetInset, end = SheetInset, top = SwiftlyLookMetric.stripTop.dp, bottom = SwiftlyLookMetric.stripBottom.dp),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.stripGap.dp)) {
            items(list, key = { it.id }) { item ->
                val allowed = looks.mayWear(JSONObject(looks.switching(item.id))) || (item.isGift && item.id !in owned)
                LookChoice(looks, item, chosen = item.id == look.id, locked = !allowed) {
                    if (item.id == look.id) return@LookChoice
                    // A gift not picked up yet: picking it here picks it up.
                    if (item.isGift && item.id !in owned) looks.claim(item.id, context)
                    else looks.pick(looks.switching(item.id))
                }
            }
        }

        Settings(app, shown, look, wearable)

        Box(Modifier.padding(horizontal = SheetInset).padding(top = SwiftlyLookMetric.panelButtonTop.dp, bottom = SwiftlyLookMetric.panelBottom.dp)) {
            if (wearable) GiftButton(translated("Verwenden"), primary = true, play = true) { looks.use(context); close() }
            else GiftButton(app.support.joinTitle, primary = true, play = true) {
                if (looks.keep()) {
                    looks.supportOpening = true
                    supportSheetShow(app, fromLooks = true)
                } else close()
            }
        }
    }
    // iOS `closeCorner`: padding xs, trailing sm, top md around a 44 pt hit area holding the 36 pt disc: 4 + 8 + 4 = 16 from the right edge.
    // An overlay over the whole panel like on iOS: inside the title's box its 44 dp hit area made that box 12 dp taller than the
    // title, and the look strip stood 8 dp lower than on the iPhone (round 7, cell 19). The padding sits on a box around it:
    // the button part puts a caller's modifier inside its own 36 dp size (round 6).
    Box(Modifier.align(Alignment.TopEnd).padding(top = 16.dp + 4.dp, end = 16.dp)) { LookCloseButton(action = close) }
    }
}

/** **The settings under the strip: always the same rows, 52 high**, greyed while a look is only tried on. */
@Composable
private fun Settings(app: SwiftlyApplication, shown: JSONObject, look: Looks.LookInfo, wearable: Boolean) {
    val looks = app.looks
    val colors = AppLook.colors
    Column(Modifier.padding(horizontal = SheetInset).padding(top = SwiftlyLookMetric.panelGroupTop.dp).fillMaxWidth()
            .swiftlyLookGroup(colors, wearable)) {
        if (looks.seasonActive(look)) {
            SwiftlyLookToggleRow(looks.effectName(look), looks.effectsOn.value, { looks.setEffects(it) }, colors, enabled = wearable)
            SwiftlyLookDivider(colors)
        }
        SwiftlyLookRow(translated("Startseiten-Schein"), colors) {
            val current = shown.optString("glow", look.defaultGlow)
            // `AppParts.segments`: a label too long for an equal share (Dynamisch) makes every segment as wide as its label (`fit`).
            // "Aus", "Dynamisch" (stored as `off`), "Farbe" (stored as `soft`; an old `bright` reads as the colour too).
            Segments(listOf("none" to translated("Aus"), "off" to translated("Dynamisch"), "soft" to translated("Farbe")),
                     if (current == "bright") "soft" else current, fit = true, choose = { glow ->
                if (wearable) looks.change { if (glow == look.defaultGlow) it.remove("glow") else it.put("glow", glow) }
            })
        }
        SwiftlyLookDivider(colors)
        val hasIcon = look.iconName != null
        SwiftlyLookToggleRow(translated("App-Icon zum Look"), hasIcon && shown.optBoolean("icon", true), { on ->
            looks.change { if (on) it.remove("icon") else it.put("icon", false) }
        }, colors, enabled = wearable && hasIcon)
        SwiftlyLookDivider(colors)
        SwiftlyLookRow(translated("Akzentfarbe"), colors) {
            if (app.support.isSupporter) {
                AccentDots(looks.accents, shown.optString("accent", look.accent.id)) { accent ->
                    if (wearable) looks.change { if (accent.id == look.accent.id) it.remove("accent") else it.put("accent", accent.id) }
                }
            } else {
                SwiftlyLookCard.Pill(app.support.joinTitle, colors, { if (wearable) supportSheetShow(app) }, fill = Theme.area)
            }
        }
    }
}

/** **One look in the strip** (`SwiftlyLookCard.Choice`): the tile, a ring when chosen, a lock when it cannot be worn. */
@Composable
private fun LookChoice(looks: Looks, look: Looks.LookInfo, chosen: Boolean, locked: Boolean, pick: () -> Unit) {
    SwiftlyLookCard.Choice(look.name, { LookTileView(looks.tileIcon(look), SwiftlyLookMetric.choiceIcon.dp) }, chosen, locked,
        // iOS `LookChoice`: `lock.fill`, the solid padlock on its disc.
        translated("Nur für Unterstützer"), AppLook.glyph(Glyph.Padlock, Strength.Bold, filled = true), AppLook.colors, pick)
}

// MARK: - Gift and what's new

/** The gift's headline: a snowflake for the snow look, the pumpkin for the others (`LookGiftSheet.swift`). */
private fun giftTitle(look: Looks.LookInfo) = if (look.season?.id == "winter") translated("Ein Look für dich ❄️") else translated("Ein Look für dich 🎃")

/** "Ein Look für dich" (`GiftOffer`): the offer in the look's own light; "Hol ihn dir" takes it and opens the panel. */
fun giftOfferShow(app: SwiftlyApplication, look: Looks.LookInfo) {
    val light = app.looks.paletteFor("""{"look":"${look.id}"}""")
    // Dimmed, so the page under it takes no tap (iOS `dimmed: !flow.looksOpen`): only the looks panel that follows has no scrim.
    app.sheet.value = SheetRequest(giftTitle(look), emptyList(), null, heading = false,
        backdrop = { CardLightBackdrop(light.glowColor, light.glowTint) },
        content = { close -> GiftOffer(app, look, close) }) { }
}

@Composable
private fun GiftOffer(app: SwiftlyApplication, look: Looks.LookInfo, close: () -> Unit) {
    val looks = app.looks
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val calm = motionReduced()
    val jerk = rememberJerk()
    var claiming by remember { mutableStateOf(false) }
    // 0: the offer, 1: the look's icon stands in the middle.
    val arrive = remember { Animatable(0f) }
    val landed = remember { booleanArrayOf(false) }
    val land = {
        if (!landed[0]) {
            landed[0] = true
            close()
            scope.launch { delay(350); looksPanelShow(app) }
        }
    }
    LaunchedEffect(claiming) {
        if (!claiming) return@LaunchedEffect
        launch { arrive.animateTo(1f, SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)) }
        delay(giftClaimMs().toLong())
        if (!landed[0]) { land(); jerk(Jerk.Success) }
    }
    Box(Modifier.fillMaxWidth()) {
        // The offer keeps its place and height under the pick-up (iOS `offerHeight`), out of sight and out of reach.
        Column(Modifier.fillMaxWidth().padding(horizontal = SheetInset).padding(bottom = 16.dp)
                   .then(if (claiming) Modifier.graphicsLayer { alpha = 1f - arrive.value.coerceIn(0f, 1f) }.clearAndSetSemantics { } else Modifier)) {
            LookTileView(looks.tileIcon(look), 76.dp, Modifier.padding(top = 36.dp - HandleSpace).alpha(if (claiming) 0f else 1f))
            Text(giftTitle(look), style = giftFont(24f, FontWeight.SemiBold), color = Theme.font,
                 modifier = Modifier.padding(top = 20.dp).semantics { heading() })
            Text(translated("Danke, dass du Swiftly benutzt. %@ ist ein Geschenk an alle.", look.name),
                 style = giftFont(15f).copy(lineHeight = 21.sp), color = Theme.fontQuiet, modifier = Modifier.padding(top = 8.dp))
            Text(looks.seasonNotice(look) ?: translated("Bleibt für immer in deiner Sammlung."), style = giftFont(13f), color = Theme.fontVeryQuiet,
                 modifier = Modifier.padding(top = 6.dp))
            Column(Modifier.padding(top = 20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                GiftButton(translated("Hol ihn dir"), primary = true) {
                    // A second tap while the icon is on its way must not claim again (LookGiftSheet.swift:216).
                    if (!claiming && !landed[0]) {
                        jerk(Jerk.Lightweight)
                        looks.claim(look.id, context)
                        if (calm) land() else claiming = true
                    }
                }
                GiftButton(translated("Nicht jetzt"), primary = false, action = close)
            }
        }
        // iOS `closeCorner`: padding xs, trailing sm, top md around a 44 pt hit area holding the 36 pt disc: 4 + 8 + 4 = 16 from the right edge.
        if (!claiming) Box(Modifier.align(Alignment.TopEnd).padding(top = 16.dp - HandleSpace + 4.dp, end = 16.dp)) { LookCloseButton(action = close) }
        if (claiming) GiftClaiming(app, look, { arrive.value }, land, Modifier.matchParentSize())
    }
}

/**
 * **0.9 s: the icon springs to the middle, a thin ring runs out, and for the Halloween look a bat crosses the light** (iOS
 * `GiftClaiming`, LookGiftSheet.swift:653). The app under the sheet turns to the look at the same time. A tap goes straight to the end.
 */
@Composable
private fun GiftClaiming(app: SwiftlyApplication, look: Looks.LookInfo, arrive: () -> Float, land: () -> Unit, modifier: Modifier) {
    val ring = remember { Animatable(0f) }
    LaunchedEffect(Unit) { ring.animateTo(1f, SwiftlyMotion.easeOut(SwiftlyLookMetric.giftRingSpan)) }
    // Seconds since the bat set off; null before its first frame and once its flight is over.
    var flight by remember { mutableStateOf<Float?>(null) }
    // The bat is Halloween's: a snow look (Winter) shows only the ring.
    val bat = look.season?.id != "winter"
    LaunchedEffect(bat) {
        if (!bat) return@LaunchedEffect
        val began = withFrameMillis { it }
        do { flight = (withFrameMillis { it } - began) / 1000f } while ((flight ?: 0f) < BAT_FLIGHT)
        flight = null
    }
    val label = translated("%@ gehört dir.", look.name)
    BoxWithConstraints(modifier.pointerInput(Unit) { detectTapGestures { land() } }
            .clearAndSetSemantics { contentDescription = label; role = Role.Button; onClick { land(); true } }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(SwiftlyLookMetric.giftRing.dp)
                .graphicsLayer { val s = 0.8f + 1.1f * ring.value; scaleX = s; scaleY = s; alpha = 0.8f * (1f - ring.value).coerceIn(0f, 1f) }
                .border(SwiftlyLookMetric.giftRingLine.dp, Theme.accent, CircleShape))
        // From the offer's place and size to the middle (`matchedGeometryEffect`).
        val icon = SwiftlyLookMetric.giftClaimIcon.dp
        val from = SwiftlyLookMetric.giftIcon.dp
        val room = DpSize(maxWidth, maxHeight)
        LookTileView(app.looks.tileIcon(look), icon, Modifier.graphicsLayer {
            val away = 1f - arrive()
            val s = 1f - (1f - from / icon) * away
            scaleX = s; scaleY = s
            translationX = (SheetInset + from / 2 - room.width / 2).toPx() * away
            translationY = (SwiftlyLookMetric.giftIconTop.dp - HandleSpace + from / 2 - room.height / 2).toPx() * away
        })
        if (bat) Canvas(Modifier.fillMaxSize()) {
            val time = flight ?: return@Canvas
            val progress = time / BAT_FLIGHT
            if (progress > 1f) return@Canvas
            batDraw(Offset(-20.dp.toPx() + (size.width + 40.dp.toPx()) * progress, (50f + sin(progress * PI.toFloat() * 2f) * 8f).dp.toPx()),
                    22f, cos(time / 0.32f * PI.toFloat() * 2f))
        }
    }
}

/** How long the bat of the pick-up takes across the card, in seconds. */
private const val BAT_FLIGHT = 0.85f

/** The bat (iOS `BatShape`, SeasonDecor.swift:213): a body and two wings whose tips move with [beat] (-1 to 1); [span] in dp. */
private fun DrawScope.batDraw(at: Offset, span: Float, beat: Float) {
    val half = span / 2
    val lift = beat * span * 0.28f
    val path = Path()
    // Left wing, then right wing, as one outline with a scalloped trailing edge.
    for (side in listOf(-1f, 1f)) {
        path.moveTo(1.5f * side, 0f)
        path.quadraticTo(half * 0.5f * side, -lift - span * 0.12f, half * side, -lift)
        path.quadraticTo(half * 0.8f * side, span * 0.05f - lift * 0.6f, half * 0.55f * side, span * 0.08f - lift * 0.4f)
        path.quadraticTo(half * 0.25f * side, span * 0.02f, 1.5f * side, span * 0.12f)
        path.close()
    }
    path.addOval(Rect(-2.2f, -2.5f, 2.2f, -2.5f + span * 0.32f))
    translate(at.x, at.y) {
        scale(density, density, Offset.Zero) {
            // Light, not black: the page is nearly black, and a dark bat vanished on it.
            // lint-components: allow illustration colour of the season decoration, not a UI colour
            drawPath(path, Color(0.84f, 0.84f, 0.84f, 0.92f))
        }
    }
}

/** "Neu in Version x": the shipped entry, three to five lines, one button; carries the gift when it has one. */
fun whatsNewShow(app: SwiftlyApplication, entry: JSONObject) {
    val p = app.looks.palette.value
    app.sheet.value = SheetRequest(translated("Neu in Version %@", entry.optString("version")), emptyList(), null, heading = false,
        backdrop = { CardLightBackdrop(p.glowColor, p.glowTint) },
        content = { close -> WhatsNewBody(app, entry, close) }) { }
}

internal fun JSONObject.localized(key: String): String {
    val o = optJSONObject(key) ?: return ""
    val language = de.paulherter.swiftly.shared.Texts.language
    return o.optString(language, o.optString("en"))
}

@Composable
private fun WhatsNewBody(app: SwiftlyApplication, entry: JSONObject, close: () -> Unit) {
    val looks = app.looks
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val giftId = entry.optJSONObject("module")?.takeIf { it.optString("type") == "gift" }?.optString("lookId").orEmpty()
    val gift = if (giftId.isNotEmpty() && looks.giftAvailable(giftId) && giftId !in looks.owned.value) looks.info(giftId) else null
    val items = entry.optJSONArray("items")
    val label = entry.optJSONObject("primary")?.optString("label").orEmpty()
    Box(Modifier.fillMaxWidth()) {
    Column(Modifier.heightIn(max = 680.dp).verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())
               .padding(horizontal = SheetInset).padding(top = (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm).dp - HandleSpace)) {
        Text(translated("Neu in Version %@", entry.optString("version")), style = giftFont(13f, FontWeight.SemiBold), color = Theme.fontVeryQuiet)
        Text(entry.localized("title"), style = giftFont(28f, FontWeight.Bold), color = Theme.font,
             modifier = Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp).semantics { heading() })
        Column(Modifier.padding(top = SwiftlyTokens.Spacing.xl.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.page.dp)) {
            for (i in 0 until (items?.length() ?: 0)) {
                val item = items!!.getJSONObject(i)
                Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) {
                        Symbol(whatsNewGlyph(item.optString("symbol")), 19.dp, color = Theme.font)
                    }
                    Column {
                        Text(item.localized("title"), style = Theme.listTitle, color = Theme.font)
                        val detail = item.localized("detail")
                        if (detail.isNotEmpty()) Text(detail, style = Theme.small, color = Theme.fontVeryQuiet)
                    }
                }
            }
        }
        if (gift != null) {
            Row(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.xl.dp).clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.raised)
                    .padding(SwiftlyTokens.Spacing.md.dp),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically) {
                LookTileView(looks.tileIcon(gift), 44.dp)
                Column {
                    Text(gift.name, style = Theme.listTitle, color = Theme.font)
                    Text(looks.seasonNotice(gift) ?: translated("Geschenk, bleibt für immer in deiner Sammlung"), style = Theme.small, color = Theme.fontVeryQuiet)
                }
            }
        }
        Column(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.lg.dp, bottom = SwiftlyTokens.Spacing.lg.dp),
               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            val grab = gift != null && label == "grab"
            val text = when {
                grab -> translated("Hol ihn dir")
                label == "try" -> translated("Ausprobieren")
                label == "tryLook" -> translated("Look ausprobieren")
                else -> translated("Verstanden")
            }
            GiftButton(text, primary = true) {
                close()
                when {
                    grab -> { looks.claim(gift!!.id, context); scope.launch { delay(350); looksPanelShow(app) } }
                    label == "try" || label == "tryLook" -> scope.launch { delay(350); looksPanelShow(app) }
                }
            }
            if (gift != null) GiftButton(translated("Nicht jetzt"), primary = false, action = close)
        }
    }
    Box(Modifier.align(Alignment.TopEnd).padding(top = 16.dp - HandleSpace + 4.dp, end = 16.dp)) { LookCloseButton(action = close) }
    }
}

/** The shipped entries name SF Symbols; the closest glyphs here. */
internal fun whatsNewGlyph(symbol: String): Glyph = when {
    symbol.startsWith("app") -> Glyph.AppIcon
    symbol.startsWith("heart") -> Glyph.Heart
    symbol.startsWith("paintpalette") -> Glyph.Palette
    symbol.startsWith("sparkle") -> Glyph.Funkeln
    symbol.startsWith("plus") -> Glyph.PlusCircle
    symbol.startsWith("play.tv") -> Glyph.PlayTv
    symbol.startsWith("play") -> Glyph.PlayRectangle
    symbol.startsWith("goforward") -> Glyph.FastForward
    symbol.startsWith("line.3") -> Glyph.Filter
    symbol.startsWith("trash") -> Glyph.Papierkorb
    else -> Glyph.Checkmark
}

/**
 * **Asks for the gift or the news, once per session, calmly.** A few seconds after the home page
 * is ready, only while Start is in view with nothing opened above it, never during playback, never
 * on top of another sheet, never when another big ask came first. What's new goes first (it carries the gift); else the gift once per season.
 */
@Composable
fun LooksWatcher(app: SwiftlyApplication, startBare: Boolean) {
    if (app.isTv) return
    val context = LocalContext.current
    // The effect restarts (and its quiet seconds with it) whenever the person leaves or returns to a bare Start.
    val idle = app.play.value == null && !app.looks.pickerOpen.value && startBare
    LaunchedEffect(idle) {
        if (!idle) return@LaunchedEffect
        delay(3_000)
        val looks = app.looks
        if (app.play.value != null || app.sheet.value != null || looks.pickerOpen.value || looks.askedThisSession) return@LaunchedEffect
        val version = BuildConfig.VERSION_NAME
        val entry = looks.whatsNewEntry(context, version)
        when (looks.whatsNewDecision(version, entry != null)) {
            "show" -> {
                looks.whatsNewSeen(version)
                if (entry != null) {
                    val gift = entry.optJSONObject("module")?.optString("lookId").orEmpty()
                    if (gift.isNotEmpty() && looks.giftAvailable(gift)) looks.markOffered(gift)
                    looks.askedThisSession = true
                    whatsNewShow(app, entry)
                    return@LaunchedEffect
                }
            }
            "markSeen" -> looks.whatsNewSeen(version)
        }
        val gift = looks.giftDue(playing = false, secondsOnHome = 3.0) ?: return@LaunchedEffect
        looks.markOffered(gift.id)
        looks.askedThisSession = true
        giftOfferShow(app, gift)
    }
}

// MARK: - Home glow

/**
 * **The glow at the top of a main page** (iOS `LookGlowLayer`): "Aus" draws nothing, "Dynamisch" (the default) the colour of the
 * page's first picture [image] (`ImageTone.glowTone`: the strongest hue at `glowContentSaturation`, brightness 1, strength
 * `Glow.content`), "Farbe" the look's own colour in the chosen strength. It moves up with the page (up to 300) and changes
 * with `Motion.change`, also when it goes out.
 */
@Composable
fun LookHomeGlow(app: SwiftlyApplication, modifier: Modifier = Modifier, image: String? = null, scrolled: () -> Float = { 0f }) {
    val p = app.looks.palette.value
    if (p.glow == "none") return
    if (p.glowOpacity > 0f) { LookGlowLayer(p.glowColor, p.glowTint, p.glowOpacity, modifier, scrolled = scrolled); return }
    val context = LocalContext.current
    // The hues of the picture before stay until the next picture's are known, then one colour goes over into the other.
    var tones by remember { mutableStateOf(image?.let { ImageTone.remembered(it) }.orEmpty()) }
    LaunchedEffect(image) { tones = if (image == null) emptyList() else ImageTone.tones(context, image) }
    val hue = tones.firstOrNull()
    // Hue in degrees at the token's saturation, full brightness; nothing (strength 0) until the picture's tones are known.
    val tone = if (hue == null) Theme.reason
        else Color.hsv(hue.toFloat().mod(360f), de.paulherter.swiftly.design.SwiftlyTokens.Backdrop.glowContentSaturation, 1f)
    LookGlowLayer(tone, null, if (hue == null) 0f else de.paulherter.swiftly.design.SwiftlyTokens.Glow.content, modifier, fromPicture = true, scrolled = scrolled)
}

/**
 * The try-on bar (iOS `LookPreviewBar`): a capsule over the tab bar with the look's icon, its name and "Vorschau",
 * ‹ › to step through the looks (also by swiping sideways) and the primary button. Fill `#1E1E1E` at 96 %, hairline
 * of the font colour at 12 %, no shadow.
 */
@Composable
fun LookPreviewBar(app: SwiftlyApplication, modifier: Modifier = Modifier) {
    val looks = app.looks
    val context = LocalContext.current
    val look = looks.info(JSONObject(looks.shown.value).optString("look", "original"))
    // A preview ends on its own: this long after the last look that was tried on, the look goes back (LookPreviewBar.swift:70).
    LaunchedEffect(looks.shown.value) { delay(PREVIEW_SPAN_MS); looks.panelClosed(context) }
    fun move(step: Int) {
        val list = looks.availableLooks(includeUnclaimed = false)
        val index = list.indexOfFirst { it.id == look.id }
        if (list.size < 2 || index < 0) return
        looks.pick(looks.switching(list[(index + step + list.size) % list.size].id))
        // Landed on a look that may be worn: the preview is over and the panel comes back.
        if (!looks.previewing.value) looksPanelShow(app)
    }
    val shape = RoundedCornerShape(50)
    val drag = remember { floatArrayOf(0f) }
    Row(modifier.padding(horizontal = SwiftlyTokens.Spacing.page.dp).widthIn(max = 560.dp).fillMaxWidth().height(60.dp).clip(shape)
            .background(Theme.area.copy(alpha = 0.96f)).border(1.dp, Theme.font.copy(alpha = 0.12f), shape)
            .pointerInput(Unit) {
                detectHorizontalDragGestures(onDragStart = { drag[0] = 0f }, onDragEnd = { if (kotlin.math.abs(drag[0]) > 24.dp.toPx()) move(if (drag[0] < 0) 1 else -1) }) { _, d -> drag[0] += d }
            }.padding(start = 4.dp, end = 8.dp), // LookPreviewBar.swift:45-46 (`Spacing.xs`, `Spacing.sm`)
        verticalAlignment = Alignment.CenterVertically) {
        // The way out: the family's compact X; it ends the preview and goes back (LookPreviewBar.swift:20-23, `GiftFlow.close`).
        LookCloseButton { looks.panelClosed(context) }
        BarChevron(Glyph.AngleLeft, translated("Voriger Look")) { move(-1) }
        LookTileView(looks.tileIcon(look), 40.dp)
        Column(Modifier.weight(1f).padding(start = 8.dp)) {
            Text(look.name.let { translated(it) }, style = giftFont(15f, FontWeight.SemiBold), color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(translated("Vorschau"), style = giftFont(12f), color = Theme.fontVeryQuiet, maxLines = 1)
        }
        BarChevron(Glyph.AngleRight, translated("Nächster Look")) { move(1) }
        // "Freischalten" is the play button of the family, compact and as wide as its word (LookPreviewBar.swift:40-43,
        // `.play(stretches: false, size: .compact)`).
        de.paulherter.swiftly.design.parts.SwiftlyButton(translated("Freischalten"),
            de.paulherter.swiftly.design.parts.SwiftlyButtonStyle(de.paulherter.swiftly.design.parts.SwiftlyButtonMode.Play,
                size = de.paulherter.swiftly.design.parts.SwiftlyButtonSize.Compact, stretches = false, look = de.paulherter.swiftly.AppLogin.buttons),
            { if (looks.keep()) { looks.supportOpening = true; supportSheetShow(app, fromLooks = true) } },
            Modifier.padding(start = 4.dp))
    }
}

/** How long a preview stays up without a new look being tried (iOS `LookPreviewBar.previewSpan`). */
private const val PREVIEW_SPAN_MS = 12_000L

@Composable
private fun BarChevron(glyph: Glyph, label: String, action: () -> Unit) {
    Box(Modifier.size(30.dp, 44.dp).tapOn(action).semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Symbol(glyph, 13.dp, color = Theme.fontQuiet, strength = Strength.Bold)
    }
}

// MARK: - Profile intro

/** Device key: the intro was shown once (iOS `SupportLinks.profileIntroKey`, SupportFlow.swift:42). */
private const val PROFILE_INTRO_KEY = "support.preview.profileIntroShown"
/** Once per launch besides the key, in case the key cannot be stored (iOS `SupportProfileIntro.shownThisLaunch`). */
private var profileIntroShownThisLaunch = false

/**
 * **"Swiftly ist kostenlos. So bleibt es dabei."** over the profile (iOS `SupportProfileIntro`, SupportProfileParts.swift:100):
 * once, for someone who does not support yet and not in the very first session, 450 ms after the profile opened, only when no
 * other sheet or big ask came first. Placed on the profile page; leaving it within the wait cancels it, the next visit asks again.
 */
@Composable
fun SupportProfileIntro(app: SwiftlyApplication) {
    if (app.isTv) return
    LaunchedEffect(Unit) {
        val stored = app.store.rememberValue(PROFILE_INTRO_KEY) == "1"
        // The core decides: from the 10th start only (iOS `SupportModel.introAfterLaunches`), once, not to a supporter.
        if (profileIntroShownThisLaunch || !app.support.profileIntroDue(stored)) return@LaunchedEffect
        delay(450)
        if (app.support.isSupporter || app.sheet.value != null || app.looks.askedThisSession) return@LaunchedEffect
        app.store.remember(PROFILE_INTRO_KEY, "1")
        profileIntroShownThisLaunch = true
        // One big ask per session: the gift and what's new wait (iOS `gift.noteBigAsk()`).
        app.looks.askedThisSession = true
        app.sheet.value = SheetRequest(translated("Swiftly ist kostenlos.\nSo bleibt es dabei."), emptyList(), null, heading = false,
            content = { close -> ProfileIntroPanel(look = { close(); supportSheetShow(app) }, later = close) }) { }
    }
}

/** The intro's content (iOS `ProfileIntroPanel`, SupportProfileParts.swift:165): the heart disc, the promise, three facts, two buttons. */
@Composable
private fun ProfileIntroPanel(look: () -> Unit, later: () -> Unit) {
    val colors = AppLook.colors
    Box(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(horizontal = SheetInset)
                   .padding(top = (SwiftlyPlanMetric.introTop.dp - HandleSpace).coerceAtLeast(0.dp), bottom = SwiftlyPlanMetric.introBottom.dp),
               verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.introGap.dp)) {
            SwiftlyLookGlow(AppLook.glyph(Glyph.HeartFilled), SwiftlyPlanMetric.introDisc, SwiftlyPlanMetric.introHeart, colors)
            Text(translated("Swiftly ist kostenlos.\nSo bleibt es dabei."), color = Theme.font,
                 style = giftFont(22f, FontWeight.SemiBold).copy(letterSpacing = (-0.3).sp), modifier = Modifier.semantics { heading() })
            Text(translated("Keine Werbung, kein Tracking, kein Konto bei uns. Swiftly entsteht offen, und wer es mag, legt etwas dazu, damit es weiterwachsen kann."),
                 color = Theme.fontQuiet, style = giftFont(15f).copy(lineHeight = (15 * 1.2 + 3).sp))
            Column(Modifier.padding(top = SwiftlyPlanMetric.introFactsTop.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.introFactsGap.dp)) {
                SwiftlyPlanCard.Fact(AppLook.glyph(Glyph.Checkmark), translated("Jede Funktion bleibt kostenlos, für alle."), false, colors)
                SwiftlyPlanCard.Fact(AppLook.glyph(Glyph.Funkeln), translated("Wer unterstützt, bekommt ein paar persönliche Extras als Dankeschön."), true, colors)
                SwiftlyPlanCard.Fact(AppLook.glyph(Glyph.HeartFilled), translated("Wann du magst: übers Herz auf der Startseite oder in den Einstellungen."), false, colors)
            }
            Column(Modifier.padding(top = SwiftlyPlanMetric.introButtonsGap.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.introButtonsGap.dp)) {
                GiftButton(translated("Schau's dir an"), primary = true, action = look)
                GiftButton(translated("Nicht jetzt"), primary = false, action = later)
            }
        }
        // iOS `closeCorner(top: xs)`: xs around the 44 hit area plus xs on top, the 36 disc 4 inside it; Android's handle takes HandleSpace.
        Box(Modifier.align(Alignment.TopEnd).offset(y = SwiftlyTokens.Spacing.xs.dp * 2 + 4.dp - HandleSpace).padding(end = 16.dp)) { LookCloseButton(action = later) }
    }
}
