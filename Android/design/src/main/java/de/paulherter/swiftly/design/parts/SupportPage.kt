// Twin of Parts/SupportPage.swift: "Help Swiftly grow", the offer and the thank-you page, drawn once for Player and Music. Model-free:
// looks, words, prices and the state of the purchase go in, taps come out. A phone shows it as a sheet, a wide tablet as a window with
// the icons on the left and the choice on the right ([SwiftlySupportPageMetric.window]).
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.selectableGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalDensity
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.smoothRoundedShape

/** Every word of the offer, in the app's language. */
class SwiftlySupportWords(
    val title: String, val text: String, val tips: String, val chooser: String, val kinds: String, val tryLook: String, val terms: String,
    val restore: String, val legal: String, val legalLong: String, val privacy: String,
    val problem: String, val problemText: String, val retry: String, val retryLong: String,
)

/** One way to support: a plan with its period, or a tip (no title). [price] null: the store has not answered yet. [done]: bought before, stands but cannot be chosen. */
class SwiftlySupportOption(val id: String, val title: String, val detail: String = "", val price: String?, val done: Boolean = false)

/** What the offer hands back. */
class SwiftlySupportActions(
    val tryLook: (String) -> Unit, val leafed: () -> Unit, val pick: (String) -> Unit, val retry: () -> Unit,
    val restore: () -> Unit, val terms: () -> Unit, val privacy: () -> Unit,
)

object SwiftlySupportPageMetric {
    /** The window over the app on a wide tablet. */
    val window = Size(860f, 530f)
    /** The light at the top of the page. */
    fun glowHeight(window: Boolean) = if (window) 420f else 330f
    /** From this room on the page is the window. */
    fun isWindow(width: Float, height: Float) = width >= window.width + 40 && height >= window.height + 40
    /** A tablet too narrow for the window (upright): the phone's page in the middle as a sheet of its own size, tall enough to stand whole. */
    val sheet = Size(560f, 788f)
    fun isSheet(width: Float, height: Float) = !isWindow(width, height) && width >= sheet.width + 80 && height >= sheet.height + 80
    /** The sheet's height once [missing] more is asked for: never lower than before, never closer than 40 to the screen's edges. Then the page scrolls. */
    fun sheetHeight(now: Float, missing: Float, room: Float) = (now.coerceAtLeast(sheet.height) + missing.coerceAtLeast(0f)).coerceAtMost(room - 80).coerceAtLeast(sheet.height)
    /** The page's own size in this room; `null` on a phone, where it is a full sheet from below. */
    fun framed(width: Float, height: Float): Size? = if (isWindow(width, height)) window else if (isSheet(width, height)) sheet else null
    /** Below this height the wheel gives way so the plans stand on the first screen. */
    internal const val lowScreen = 720f
    internal val title = TypeToken(26f, TypeWeight.Bold, -0.52f, 32f)
    internal val name = TypeToken(17f, TypeWeight.Semibold, 0f, 21f)
    internal val plan = TypeToken(14f, TypeWeight.Medium, 0f, 17f)
    /** On the narrowest phones the three names share one smaller size, so none is scaled alone. */
    internal val planNarrow = TypeToken(12f, TypeWeight.Medium, 0f, 17f)
    internal const val narrowPlans = 340f
    internal val price = TypeToken(22f, TypeWeight.Bold, -0.44f, 28f)
    internal val legal = TypeToken(12f, TypeWeight.Regular, 0f, 15f)
    internal const val tileFill = 0.06f
}

private val primary @Composable get() = SwiftlyTokens.Colors.textPrimary.color
private val secondary @Composable get() = SwiftlyTokens.Colors.textSecondary.color
private val tertiary @Composable get() = SwiftlyTokens.Colors.textTertiary.color
private fun white(alpha: Float) = SwiftlyTokens.Colors.baseWhite.color.copy(alpha = alpha)

/**
 * **The offer.** Nothing is preselected, nothing is locked, the terms stand on the page.
 * @param locked a purchase runs, nothing else may be tapped.
 * @param failed the store did not answer.
 * @param extra what the app adds under the tips.
 * @param buy the app's main button with its own words.
 */
@Composable
fun SwiftlySupportOffer(
    window: Boolean, looks: List<SwiftlySupportLook>, wheel: SwiftlyLookWheelState, words: SwiftlySupportWords,
    plans: List<SwiftlySupportOption>, tips: List<SwiftlySupportOption>, chosen: String?, locked: Boolean, failed: Boolean,
    check: SwiftlyGlyphSlot, cloud: SwiftlyGlyphSlot, colors: SwiftlyLookColors, act: SwiftlySupportActions,
    modifier: Modifier = Modifier, extra: @Composable ColumnScope.() -> Unit = {}, buy: @Composable () -> Unit,
) = SwiftlyTextScales(true) {
    val look = looks[wheel.chosen]
    val tones = colors.copy(accent = look.accent, onAccent = look.onAccent)
    val body: @Composable (Boolean, Modifier) -> Unit = { centred, m ->
        Choice(centred, words, plans, tips, chosen, locked, failed, check, cloud, tones, act, m, extra)
    }
    if (window) {
        Row(modifier.fillMaxSize()) {
            // The wheel ends at the window's edge and at its middle line.
            Box(Modifier.weight(1f).fillMaxHeight().clipToBounds(), contentAlignment = Alignment.Center) {
                Hero(looks, wheel, words, 148f, locked, act)
                Box(Modifier.align(Alignment.CenterEnd).width(1.dp).fillMaxHeight().background(white(0.07f)))
            }
            Column(Modifier.weight(1f).fillMaxHeight().padding(start = 32.dp, end = 32.dp, bottom = 18.dp)) {
                Box(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState(), flingBehavior = rememberSwiftlyFling())) { body(false, Modifier.padding(top = 56.dp)) }
                Footer(words, locked, act, buy)
            }
        }
    } else {
        BoxWithConstraints(modifier.fillMaxSize()) {
            val low = maxHeight.value < SwiftlySupportPageMetric.lowScreen
            val scroll = rememberScrollState()
            // What the app adds under the tips has to fit as well: the sheet around the page grows by what does not.
            LocalSwiftlySheetGrow.current?.let { grow ->
                val density = LocalDensity.current.density
                // The scroll knows its end only after the first layout; until then it is `Int.MAX_VALUE`.
                LaunchedEffect(scroll, density) { snapshotFlow { scroll.maxValue }.collect { if (it in 1 until Int.MAX_VALUE) grow(it / density) } }
            }
            Column(Modifier.fillMaxSize()) {
                Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(scroll, flingBehavior = rememberSwiftlyFling()).padding(bottom = 8.dp)) {
                    // The sheet's handle already took its room above.
                    Hero(looks, wheel, words, if (low) 104f else 150f, locked, act,
                         Modifier.padding(top = (36f - SwiftlyPartsTheme.sheetHandle.height - SwiftlyPartsTheme.sheetHandleTop).dp))
                    body(true, Modifier.padding(top = if (low) 18.dp else 30.dp).padding(horizontal = 20.dp))
                }
                Box(Modifier.padding(horizontal = 20.dp).padding(bottom = 4.dp)) { Footer(words, locked, act, buy) }
            }
        }
    }
}

@Composable
private fun Hero(
    looks: List<SwiftlySupportLook>, wheel: SwiftlyLookWheelState, words: SwiftlySupportWords, size: Float, locked: Boolean, act: SwiftlySupportActions,
    modifier: Modifier = Modifier,
) {
    val look = looks[wheel.chosen]
    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        SwiftlyLookWheel(looks, wheel, words.chooser, size = size, enabled = !locked, onChanged = act.leafed)
        LookText(look.name, SwiftlySupportPageMetric.name, primary, Modifier.padding(top = 10.dp, bottom = 4.dp).clearAndSetSemantics { }, align = TextAlign.Center)
        // 44 to hit, 32 to see.
        Box(
            Modifier.heightIn(min = 44.dp).swiftlyPressable(remember { MutableInteractionSource() }, SwiftlySupportHintMetric.pressed, enabled = !locked) { act.tryLook(look.id) },
            contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.heightIn(min = 32.dp).background(white(0.1f), CircleShape).padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
                LookText(words.tryLook, SwiftlyLookType.labelStrong, primary)
            }
        }
    }
}

@Composable
private fun Choice(
    centred: Boolean, words: SwiftlySupportWords, plans: List<SwiftlySupportOption>, tips: List<SwiftlySupportOption>, chosen: String?,
    locked: Boolean, failed: Boolean, check: SwiftlyGlyphSlot, cloud: SwiftlyGlyphSlot, colors: SwiftlyLookColors, act: SwiftlySupportActions,
    modifier: Modifier, extra: @Composable ColumnScope.() -> Unit,
) {
    val side = if (centred) TextAlign.Center else TextAlign.Start
    val open = !locked && !failed
    val large = supportTextIsLarge()
    Column(modifier.fillMaxWidth()) {
        LookText(words.title, SwiftlySupportPageMetric.title, primary, Modifier.fillMaxWidth().semantics { heading() }, align = side)
        LookText(words.text, SwiftlyLookType.body, secondary, Modifier.fillMaxWidth().padding(top = 6.dp), align = side)
        if (failed) SwiftlyPlanCard.Problem(words.problem, words.problemText, cloud, words.retry, words.retryLong, colors, act.retry, Modifier.padding(top = 18.dp))
        Column(Modifier.fillMaxWidth().alpha(if (failed) 0.5f else 1f).semantics { contentDescription = words.kinds; selectableGroup() }) {
            if (large) Column(Modifier.padding(top = 22.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                plans.forEach { Tile(it, chosen == it.id, colors, check, open, Modifier.fillMaxWidth()) { act.pick(it.id) } }
            } else BoxWithConstraints(Modifier.padding(top = 22.dp).fillMaxWidth()) {
                val name = planName(plans, (maxWidth - 8.dp * (plans.size - 1)) / plans.size, maxWidth.value < SwiftlySupportPageMetric.narrowPlans)
                Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    plans.forEach { Tile(it, chosen == it.id, colors, check, open, Modifier.weight(1f).fillMaxHeight(), name) { act.pick(it.id) } }
                }
            }
            if (tips.isNotEmpty()) TipRow(words, tips, chosen, colors, open, large, act, Modifier.padding(top = 12.dp))
        }
        extra()
        if (large) SmallPrint(words, locked, act, Modifier.padding(top = 10.dp))
    }
}

/** One size for all the names beside each other: the longest decides, so none is scaled alone. [tile] is a tile's width. */
@Composable
private fun planName(plans: List<SwiftlySupportOption>, tile: Dp, narrow: Boolean): TypeToken {
    val token = if (narrow) SwiftlySupportPageMetric.planNarrow else SwiftlySupportPageMetric.plan
    val measurer = rememberTextMeasurer()
    val style = partText(token)
    val widest = with(LocalDensity.current) { (plans.maxOfOrNull { measurer.measure(it.title, style, maxLines = 1, softWrap = false).size.width } ?: 0).toDp() }
    // The tile's side paddings and the ring's place.
    val room = tile - 26.dp - 22.dp
    if (widest <= room) return token
    val k = (room / widest * 0.98f).coerceAtLeast(0.7f)
    return TypeToken(token.size * k, token.weight, token.tracking * k, token.lineHeight)
}

/** A plan: its name, the price, the period, a ring that fills when it is chosen. */
@Composable
private fun Tile(option: SwiftlySupportOption, chosen: Boolean, colors: SwiftlyLookColors, check: SwiftlyGlyphSlot, enabled: Boolean, modifier: Modifier, name: TypeToken = SwiftlySupportPageMetric.plan, pick: () -> Unit) {
    val shape = smoothRoundedShape(20.dp)
    val on by animateFloatAsState(if (chosen) 1f else 0f, motion(SwiftlyMotion.Role.Select), label = "plan")
    Box(
        modifier.heightIn(min = 112.dp)
            .clearAndSetSemantics {
                contentDescription = listOf(option.title, option.price.orEmpty(), option.detail).filter { it.isNotEmpty() }.joinToString(", ")
                selected = chosen; role = Role.RadioButton
                if (enabled) onClick { pick(); true }
            }
            .swiftlyPressable(remember { MutableInteractionSource() }, SwiftlySupportHintMetric.pressed, enabled = enabled, onClick = pick)
            .background(white(SwiftlySupportPageMetric.tileFill), shape)
            .border(2.dp, colors.accent.copy(alpha = colors.accent.alpha * on), shape),
    ) {
        Column(Modifier.fillMaxHeight().fillMaxWidth().padding(horizontal = 13.dp, vertical = 15.dp)) {
            LookText(option.title, name, secondary, Modifier.padding(end = 22.dp), maxLines = 1, shrink = true)
            Spacer(Modifier.weight(1f))
            Crossfade(option.price, Modifier.padding(top = 9.dp), motion(SwiftlyMotion.Role.Select), label = "price") { price ->
                if (price != null) LookText(price, SwiftlySupportPageMetric.price, primary, maxLines = 1, shrink = true, tabular = true)
                else SwiftlySkeletonBar(64f, 22f, modifier = Modifier.padding(vertical = 3.dp))
            }
            LookText(option.detail, SwiftlyLookType.caption, tertiary, Modifier.padding(top = 2.dp), maxLines = 1, shrink = true)
        }
        Box(Modifier.align(Alignment.TopEnd).padding(12.dp).size(20.dp), contentAlignment = Alignment.Center) {
            Box(Modifier.fillMaxSize().alpha(1f - on).border(1.5.dp, white(0.26f), CircleShape))
            Box(Modifier.fillMaxSize().alpha(on).background(colors.accent, CircleShape), contentAlignment = Alignment.Center) { DrawGlyph(check, 11.dp, colors.onAccent) }
        }
    }
}

/** The label with the tips beside it, the tips under it where they do not fit. */
@Composable
private fun TipRow(
    words: SwiftlySupportWords, tips: List<SwiftlySupportOption>, chosen: String?, colors: SwiftlyLookColors, enabled: Boolean, large: Boolean,
    act: SwiftlySupportActions, modifier: Modifier,
) {
    val measurer = rememberTextMeasurer()
    val labelStyle = partText(SwiftlySupportPageMetric.plan)
    // As the chip draws it: tabular digits are wider than the plain ones, and a price that wraps loses its currency.
    val chipStyle = partText(SwiftlySupportHintMetric.button).copy(fontFeatureSettings = "tnum")
    val label: @Composable (Modifier) -> Unit = { m -> LookText(words.tips, SwiftlySupportPageMetric.plan, secondary, m.padding(start = 4.dp).clearAndSetSemantics { }) }
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val (labelWide, chipWide) = with(LocalDensity.current) {
            measurer.measure(words.tips, labelStyle, maxLines = 1, softWrap = false).size.width.toDp() + 4.dp to
                tips.maxOf { t -> t.price?.let { measurer.measure(it, chipStyle, maxLines = 1, softWrap = false).size.width.toDp() } ?: 40.dp } + 25.dp
        }
        val chips = chipWide * tips.size + 8.dp * (tips.size - 1)
        when {
            !large && labelWide + 8.dp + chips <= maxWidth -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                label(Modifier.weight(1f))
                tips.forEach { Chip(it, words.tips, chosen == it.id, colors, enabled, Modifier.width(chipWide)) { act.pick(it.id) } }
            }
            chips <= maxWidth -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                label(Modifier)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { tips.forEach { Chip(it, words.tips, chosen == it.id, colors, enabled, Modifier.weight(1f)) { act.pick(it.id) } } }
            }
            else -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                label(Modifier)
                tips.forEach { Chip(it, words.tips, chosen == it.id, colors, enabled, Modifier.fillMaxWidth()) { act.pick(it.id) } }
            }
        }
    }
}

/** A tip: only its price. */
@Composable
private fun Chip(tip: SwiftlySupportOption, label: String, chosen: Boolean, colors: SwiftlyLookColors, enabled: Boolean, modifier: Modifier, pick: () -> Unit) {
    val shape = smoothRoundedShape(14.dp)
    val on by animateFloatAsState(if (chosen) 1f else 0f, motion(SwiftlyMotion.Role.Select), label = "tip")
    val may = enabled && !tip.done
    Box(
        modifier.heightIn(min = 44.dp)
            .clearAndSetSemantics {
                contentDescription = "$label, ${tip.price.orEmpty()}"
                selected = chosen; role = Role.RadioButton
                if (may) onClick { pick(); true }
            }
            .swiftlyPressable(remember { MutableInteractionSource() }, SwiftlySupportHintMetric.pressed, enabled = may, onClick = pick)
            .background(white(SwiftlySupportPageMetric.tileFill), shape)
            .border(2.dp, colors.accent.copy(alpha = colors.accent.alpha * on), shape).padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (tip.price != null) LookText(tip.price, SwiftlySupportHintMetric.button, if (tip.done) secondary else primary, maxLines = 1, tabular = true)
        else SwiftlySkeletonBar(40f, 10f)
    }
}

@Composable
private fun Footer(words: SwiftlySupportWords, locked: Boolean, act: SwiftlySupportActions, buy: @Composable () -> Unit) {
    val large = supportTextIsLarge()
    Column(Modifier.fillMaxWidth().padding(bottom = if (large) 10.dp else 0.dp)) {
        Box(Modifier.padding(top = 14.dp)) { buy() }
        if (!large) SmallPrint(words, locked, act)
    }
}

/** Terms and links, under the button. With large text they scroll with the page, so the prices keep their room. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SmallPrint(words: SwiftlySupportWords, locked: Boolean, act: SwiftlySupportActions, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        LookText(words.terms, SwiftlySupportPageMetric.legal, tertiary, Modifier.padding(top = 12.dp), align = TextAlign.Center)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally), itemVerticalAlignment = Alignment.CenterVertically) {
            Link(words.restore, words.restore, locked, act.restore)
            Dot()
            Link(words.legal, words.legalLong, locked, act.terms)
            Dot()
            Link(words.privacy, words.privacy, locked, act.privacy)
        }
    }
}

@Composable
private fun Dot() = LookText("·", SwiftlySupportPageMetric.legal, tertiary, Modifier.clearAndSetSemantics { })

@Composable
private fun Link(title: String, label: String, locked: Boolean, action: () -> Unit) {
    Box(
        Modifier.heightIn(min = 36.dp).swiftlyPressable(remember { MutableInteractionSource() }, SwiftlySupportHintMetric.pressed, enabled = !locked, onClick = action),
        contentAlignment = Alignment.Center,
    ) { LookText(title, SwiftlySupportPageMetric.legal, secondary, Modifier.clearAndSetSemantics { contentDescription = label }) }
}

/**
 * **Thank you**: a cinema ticket with the supporter's name ([SwiftlyTicketStage]), then the words and the buttons. In a window the ticket
 * stands on the left like the icons of the offer, on a phone above the words.
 */
@Composable
fun SwiftlySupportThanks(window: Boolean, looks: List<SwiftlySupportLook>, state: SwiftlyTicketState, ticket: SwiftlyTicket, title: String, text: String,
                         modifier: Modifier = Modifier, buttons: @Composable () -> Unit) = SwiftlyTextScales(true) {
    if (window) Row(modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
        SwiftlyTicketStage(ticket, looks, state, 1f, Modifier.weight(1f))
        Column(Modifier.weight(1f).padding(end = 32.dp), verticalArrangement = Arrangement.spacedBy(32.dp)) {
            TicketWords(title, text, TextAlign.Start, 1f)
            TicketButtons(buttons)
        }
    } else Column(modifier.fillMaxSize().padding(start = 20.dp, end = 20.dp, bottom = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        SwiftlyTicketStage(ticket, looks, state, 1f, Modifier.weight(1f))
        TicketWords(title, text, TextAlign.Center, 1f, Modifier.padding(top = 24.dp))
        TicketButtons(buttons, Modifier.padding(top = 34.dp))
    }
}

/** Title and line of the thank-you page, [far] times a phone's size. */
@Composable
internal fun TicketWords(title: String, text: String, align: TextAlign, far: Float, modifier: Modifier = Modifier, least: Float = 0f) = Column(
    modifier.fillMaxWidth().swiftlyTicketArrival(SwiftlyTicketTime.words, far, least), verticalArrangement = Arrangement.spacedBy((6 * far).dp),
    horizontalAlignment = if (align == TextAlign.Center) Alignment.CenterHorizontally else Alignment.Start,
) {
    CompositionLocalProvider(LocalTextStyle provides partText(SwiftlyTicketMetric.title.scaled(far)).copy(textAlign = align), LocalContentColor provides primary) {
        PartLabel(title, Modifier.semantics { heading() }, minScale = 0.5f, maxLines = 2)
    }
    LookText(text, SwiftlyTicketMetric.text.scaled(far), secondary, align = align)
}

@Composable
private fun TicketButtons(buttons: @Composable () -> Unit, modifier: Modifier = Modifier) =
    Column(modifier.fillMaxWidth().swiftlyTicketArrival(SwiftlyTicketTime.buttons, 1f), verticalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }

/** **The page around offer and thank-you**: one makes room for the other. The ground and the light are the sheet's ([SwiftlySupportLight]). */
@Composable
fun SwiftlySupportStage(done: Boolean, modifier: Modifier = Modifier, offer: @Composable () -> Unit, thanks: @Composable () -> Unit) {
    val reduce = LocalReduceMotion.current
    Crossfade(done, modifier.fillMaxSize(), if (reduce) SwiftlyMotion.reducedFade() else SwiftlyMotion.Support.turn(), label = "support") { if (it) thanks() else offer() }
}

/**
 * The light behind the whole page: of the look in the middle, beside the choice in the icons' half; the thank-you page has the light of
 * its [ticket].
 */
@Composable
fun SwiftlySupportLight(window: Boolean, done: Boolean, looks: List<SwiftlySupportLook>, wheel: SwiftlyLookWheelState, ticket: () -> SwiftlyTicketState) {
    val reduce = LocalReduceMotion.current
    Crossfade(done, Modifier.fillMaxSize(), if (reduce) SwiftlyMotion.reducedFade() else SwiftlyMotion.Support.turn(), label = "supportLight") {
        if (it) SwiftlyTicketLight(looks, ticket())
        else SwiftlySupportGlow(looks, wheel, Modifier.fillMaxWidth().height(SwiftlySupportPageMetric.glowHeight(window).dp), span = if (window) 0.5f else 1f)
    }
}
