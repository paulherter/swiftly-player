package de.paulherter.swiftly.design.parts

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlin.math.abs

/** Sizes of the support page on a television, in points of 1920 x 1080 (twin of `SwiftlySupportTVMetric`). */
object SwiftlySupportTvMetric {
    internal const val iconsX = 400f
    internal const val iconsY = 476f
    internal const val left = 840f
    internal const val top = 224f
    internal const val width = 1000f
    internal const val cardWidth = 312f
    internal const val cardHeight = 240f
    internal const val cardCorner = 40f
    internal const val gap = 32f
    internal const val pill = 72f
    internal const val restore = 60f
    internal const val tip = 208f
    /** The thank-you's words and icons against the phone's page: larger for ten feet. */
    internal const val far = 1.8f
    internal val title = TypeToken(60f, TypeWeight.Bold, -1.2f, 72f)
    internal val text = TypeToken(30f, TypeWeight.Regular, 0f, 40f)
    internal val name = TypeToken(32f, TypeWeight.Semibold, 0f, 40f)
    internal val button = TypeToken(28f, TypeWeight.Semibold, 0f, 34f)
    internal val tips = TypeToken(28f, TypeWeight.Regular, 0f, 36f)
    internal val plan = TypeToken(29f, TypeWeight.Medium, 0f, 38f)
    internal val price = TypeToken(54f, TypeWeight.Bold, -1.08f, 66f)
    internal val detail = TypeToken(26f, TypeWeight.Regular, 0f, 34f)

    /** Three plans stand at their own width; fewer share the column. */
    internal fun planWidth(count: Int) = if (count > 2) cardWidth else (width - gap) / 2

    /** How the fan's icon [step] places from the middle stands: size, way to the side, light. */
    internal fun fan(step: Int): Triple<Float, Float, Float> = when (abs(step)) {
        0 -> Triple(280f, 0f, 1f)
        1 -> Triple(216f, 130f, 0.96f)
        else -> Triple(166f, 222f, 0.86f)
    }.let { (size, way, light) -> Triple(size, if (step < 0) -way else way, light) }
}

/** What the remote stands on. The app hands in its own focus surface, so focus and its way back work as everywhere. */
typealias SwiftlyTvPress = @Composable (modifier: Modifier, perform: () -> Unit, content: @Composable (focused: Boolean) -> Unit) -> Unit

private fun white(alpha: Float) = SwiftlyTokens.Colors.baseWhite.color.copy(alpha = alpha)

/** Everything inside is measured in points of 1920 x 1080, like the drawing; two of them are one dp. */
@Composable
private fun TvPoints(content: @Composable () -> Unit) {
    val screen = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(screen.density / SwiftlyTokens.TV.factor, screen.fontScale), content = content)
}

/** **The page around offer and thank-you on a television**: the dark ground, the light of the look or of the ticket, one page making room for the other. */
@Composable
fun SwiftlySupportTvStage(done: Boolean, looks: List<SwiftlySupportLook>, chosen: Int, ticket: SwiftlyTicketState, modifier: Modifier = Modifier,
                          offer: @Composable () -> Unit, thanks: @Composable () -> Unit) {
    val reduce = LocalReduceMotion.current
    val accent = looks[chosen].accent
    Crossfade(done, modifier.fillMaxSize(), if (reduce) SwiftlyMotion.reducedFade() else SwiftlyMotion.Support.turn(), label = "support") { thanked ->
        Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.surfaceBase.color).drawBehind {
            if (!thanked) drawRect(Brush.radialGradient(listOf(accent.copy(alpha = 0.32f), accent.copy(alpha = 0f)), Offset(size.width * 0.21f, size.height * 0.26f), size.width * 1000f / 1920f))
        }) {
            if (thanked) { SwiftlyTicketLight(looks, ticket); thanks() } else offer()
        }
    }
}

/**
 * **"Help Swiftly grow" on a television** (twin of `SwiftlySupportTVOffer`): the icons on the left, the choice on the right. White is
 * where the remote stands. A press buys: the store's own dialog is the confirmation, so there is no second button.
 * @param icons the fan's five pictures.
 * @param look the look in the middle; the page takes its name.
 * @param failed the store did not answer.
 * @param first where the remote starts.
 * @param extra beside "Restore", for a build that has another way in.
 */
@Composable
fun SwiftlySupportTvOffer(
    icons: List<SwiftlyIconPicture>, look: SwiftlySupportLook, words: SwiftlySupportWords, plans: List<SwiftlySupportOption>, tips: List<SwiftlySupportOption>,
    failed: Boolean, act: SwiftlySupportActions, first: FocusRequester, press: SwiftlyTvPress, extra: @Composable () -> Unit = {},
) = TvPoints {
    val tryLook = remember { FocusRequester() }
    val restore = remember { FocusRequester() }
    val firstTip = remember { FocusRequester() }
    // The ways the remote takes are named: the nearest target by distance would pass over the tips, or never reach the left button.
    val below = if (!failed && tips.isNotEmpty() && plans.isNotEmpty()) firstTip else restore
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.offset((SwiftlySupportTvMetric.iconsX - 320f).dp, (SwiftlySupportTvMetric.iconsY - 140f).dp).width(640.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            SwiftlyTvFan(icons)
            LookText(look.name, SwiftlySupportTvMetric.name, SwiftlyTokens.Colors.textPrimary.color, Modifier.padding(top = 40.dp), maxLines = 1)
            TvSupportPill(words.tryLook, SwiftlySupportTvMetric.pill, 24f, press, Modifier.padding(top = 24.dp).focusRequester(tryLook).focusProperties { right = first }) { act.tryLook(look.id) }
        }
        Column(Modifier.offset(SwiftlySupportTvMetric.left.dp, SwiftlySupportTvMetric.top.dp).width(SwiftlySupportTvMetric.width.dp)) {
            LookText(words.title, SwiftlySupportTvMetric.title, SwiftlyTokens.Colors.textPrimary.color, Modifier.semantics { heading() }, maxLines = 1, shrink = true)
            LookText(words.text, SwiftlySupportTvMetric.text, white(0.72f), Modifier.padding(top = 10.dp))
            if (failed) {
                Column(Modifier.padding(top = 46.dp).height(374.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    LookText(words.problem, SwiftlySupportTvMetric.name, SwiftlyTokens.Colors.textPrimary.color)
                    LookText(words.problemText, SwiftlySupportTvMetric.detail, white(0.72f))
                    TvSupportPill(words.retryLong, SwiftlySupportTvMetric.pill, 32f, press,
                                  Modifier.padding(top = 14.dp).focusRequester(first).focusProperties { left = tryLook; down = restore }, perform = act.retry)
                }
            } else {
                Row(Modifier.padding(top = 46.dp).focusGroup().semantics { contentDescription = words.kinds }, horizontalArrangement = Arrangement.spacedBy(SwiftlySupportTvMetric.gap.dp)) {
                    plans.forEachIndexed { i, plan ->
                        TvSupportCard(plan, SwiftlySupportTvMetric.planWidth(plans.size), press, Modifier
                            .then(if (i == 0) Modifier.focusRequester(first) else Modifier)
                            .focusProperties { if (i == 0) left = tryLook; down = below }) { act.pick(plan.id) }
                    }
                }
                if (tips.isNotEmpty()) {
                    Row(Modifier.padding(top = 62.dp).fillMaxWidth().focusGroup(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                        LookText(words.tips, SwiftlySupportTvMetric.tips, white(0.72f), Modifier.weight(1f).clearAndSetSemantics { }, maxLines = 1, shrink = true)
                        tips.forEachIndexed { i, tip ->
                            val own = Modifier.focusRequester(if (i > 0) remember { FocusRequester() } else if (plans.isEmpty()) first else firstTip)
                            TvSupportPill(tip.price ?: "···", SwiftlySupportTvMetric.pill, 0f, press, own.focusProperties { if (i == 0) left = tryLook; down = restore },
                                          width = SwiftlySupportTvMetric.tip, enabled = tip.price != null && !tip.done, label = "${words.tips}, ${tip.price.orEmpty()}") { act.pick(tip.id) }
                        }
                    }
                }
            }
            LookText(words.terms, SwiftlySupportTvMetric.detail, white(0.72f), Modifier.padding(top = 70.dp))
            // The word stands on the column's edge; its white capsule reaches out when focused.
            Row(Modifier.padding(top = 6.dp).offset((-24).dp), verticalAlignment = Alignment.CenterVertically) {
                TvSupportPill(words.restore, SwiftlySupportTvMetric.restore, 24f, press, Modifier.focusRequester(restore).focusProperties {
                    left = tryLook
                    up = if (!failed && tips.isNotEmpty() && plans.isNotEmpty()) firstTip else first
                }, glass = false, perform = act.restore)
                extra()
            }
        }
    }
}

@Composable
private fun SwiftlyTvFan(icons: List<SwiftlyIconPicture>) {
    Box(Modifier.width(640.dp).height(280.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
        icons.forEachIndexed { i, icon ->
            val step = i - icons.size / 2
            val (size, way, light) = SwiftlySupportTvMetric.fan(step)
            SwiftlyIconTile(icon, size, Modifier.zIndex(-abs(step).toFloat()).offset(way.dp).graphicsLayer { rotationZ = step * 7f }.requiredSize(size.dp)) { light }
        }
    }
}

/** White under the remote, dark words on it; no growth, no shadow. */
@Composable
private fun TvSupportFace(focused: Boolean, corner: Float, fill: Float, modifier: Modifier, content: @Composable (ink: Color) -> Unit) {
    val on by animateFloatAsState(if (focused) 1f else 0f, motion(SwiftlyMotion.Role.Focus), label = "supportFocus")
    val ink = lerp(SwiftlyTokens.Colors.textPrimary.color, SwiftlyTokens.Colors.surfaceBase.color, on)
    val shape = smoothRoundedShape(corner.dp)
    Box(modifier.clip(shape).drawBehind { drawRect(white(fill + (0.9f - fill) * on)) }, contentAlignment = Alignment.Center) { content(ink) }
}

@Composable
private fun TvSupportPill(
    text: String, height: Float, inner: Float, press: SwiftlyTvPress, modifier: Modifier = Modifier, width: Float? = null, corner: Float = height / 2,
    glass: Boolean = true, enabled: Boolean = true, label: String? = null, perform: () -> Unit,
) = press(modifier.semantics(mergeDescendants = true) {
    role = Role.Button
    label?.let { contentDescription = it }
    if (!enabled) disabled()
}, { if (enabled) perform() }) { focused ->
    TvSupportFace(focused, corner, if (glass) 0.12f else 0f, Modifier.height(height.dp).then(if (width != null) Modifier.width(width.dp) else Modifier)) { ink ->
        LookText(text, SwiftlySupportTvMetric.button, ink, Modifier.padding(horizontal = inner.dp).then(if (label != null) Modifier.clearAndSetSemantics { } else Modifier),
                 align = TextAlign.Center, maxLines = 1, tabular = width != null)
    }
}

@Composable
private fun TvSupportCard(plan: SwiftlySupportOption, width: Float, press: SwiftlyTvPress, modifier: Modifier, perform: () -> Unit) =
    press(modifier.semantics(mergeDescendants = true) {
        role = Role.Button
        if (plan.price == null) disabled()
    }, { if (plan.price != null) perform() }) { focused ->
        TvSupportFace(focused, SwiftlySupportTvMetric.cardCorner, 0.09f, Modifier.width(width.dp).height(SwiftlySupportTvMetric.cardHeight.dp)) { ink ->
            Column(Modifier.fillMaxWidth().padding(horizontal = 34.dp)) {
                LookText(plan.title, SwiftlySupportTvMetric.plan, ink.copy(alpha = 0.78f), maxLines = 1, shrink = true)
                LookText(plan.price ?: "···", SwiftlySupportTvMetric.price, ink, Modifier.padding(top = 20.dp), maxLines = 1, shrink = true, tabular = true)
                LookText(plan.detail, SwiftlySupportTvMetric.detail, ink.copy(alpha = 0.72f), Modifier.padding(top = 8.dp), maxLines = 1, shrink = true)
            }
        }
    }

/** A second way in beside "Restore" ([SwiftlySupportTvOffer]'s `extra`), drawn like it, and a quiet [note] after it. */
@Composable
fun SwiftlySupportTvLink(title: String, press: SwiftlyTvPress, note: String? = null, perform: () -> Unit) {
    TvSupportPill(title, SwiftlySupportTvMetric.restore, 24f, press, glass = false, perform = perform)
    if (note != null) LookText(note, SwiftlySupportTvMetric.detail, white(0.72f), Modifier.padding(start = 16.dp))
}

/** A button of the thank-you page on a television: the shape of "Play", on the page's light glass. */
@Composable
fun SwiftlySupportTvButton(title: String, press: SwiftlyTvPress, modifier: Modifier = Modifier, perform: () -> Unit) =
    TvSupportPill(title, SwiftlyTvLook.playHeight, 36f, press, modifier, corner = SwiftlyTvLook.play, perform = perform)

/**
 * **Thank you on a television**: the ticket on the left, the words and both buttons beside each other on the right.
 * @param press the remote's surface around the ticket: a press turns it. It shows the focus itself, with a white rim.
 */
@Composable
fun SwiftlySupportTvThanks(looks: List<SwiftlySupportLook>, state: SwiftlyTicketState, ticket: SwiftlyTicket, title: String, text: String, press: SwiftlyTvPress,
                           buttons: @Composable RowScope.() -> Unit) = TvPoints {
    val far = SwiftlySupportTvMetric.far
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
        press(Modifier.weight(1f).fillMaxHeight().focusProperties { canFocus = state.ready }.semantics { role = Role.Button }, { state.turn(1.0) }) { focused ->
            SwiftlyTicketStage(ticket, looks, state, far, marked = focused, touch = false)
        }
        Column(Modifier.weight(1f).padding(end = (32 * far).dp), verticalArrangement = Arrangement.spacedBy((32 * far).dp)) {
            TicketWords(title, text, TextAlign.Start, far, least = 0.02f)
            Row(Modifier.swiftlyTicketArrival(SwiftlyTicketTime.buttons, far, least = 0.02f).focusGroup(), horizontalArrangement = Arrangement.spacedBy(24.dp), content = buttons)
        }
    }
}
