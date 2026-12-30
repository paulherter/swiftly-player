// Twin of Parts/PlanCard.swift: one card family for the support offer: the plan tile (label, price, terms, a choice indicator),
// the tip chip, the "App Store does not answer" card, the supporter status card, the quiet ask card at the end of the home page and
// one fact line of the intro. Surface, radius, ring, type and the choice animation are written once. Model-free.
//
// iOS -> Android: `Text` / `Image` / `AnyView` become strings and composable slots; the Swift card has one `init` per mode, here
// [SwiftlyPlanCard] holds one composable per [SwiftlyPlanCardMode] (`Plan`, `Tip`, `Problem`, `Status`, `Ask`, `Fact`). Like the look
// cards, the tap has no press look of its own (the tile button style only reaches `SwiftlyTile`). `.transition(.opacity)` of the
// price and the indicator become fades on the select motion (no fade under Reduce Motion, as `motion` resolves it). The TV set the
// header mentions ("the device only scales the TV set") is not used by any body, so it is not carried over.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.InfiniteRepeatableSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyLook
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import kotlin.math.abs

/** What the card is. */
enum class SwiftlyPlanCardMode {
    /** A plan: name (and a badge), the price, the terms. A radio choice. */
    Plan,
    /** A tip as a capsule with its price. A radio choice. */
    Tip,
    /** The store did not answer: what happened, one way to try again. */
    Problem,
    /** What kind of supporter you are: a glyph on a glow, a line, a sentence. */
    Status,
    /** The quiet ask: a text block and the buttons under it, on the card surface. */
    Ask,
    /** One line of the intro: a small glyph on a raised square, a sentence. */
    Fact,
}

/** Sizes of the family that pages lay out around (gaps of the offer, the thank-you page, the ask). */
object SwiftlyPlanMetric {
    // Plan tile.
    const val tilePadding = 14f
    const val tileMinHeight = 64f
    val tileRadius: Float get() = SwiftlyCorner.control
    const val ringWidth = 2f
    const val indicator = 20f
    const val indicatorLine = 1.5f
    const val indicatorGlyph = 10f
    val indicatorInset = SwiftlyTokens.Spacing.md
    val priceTop = SwiftlyTokens.Spacing.sm
    const val detailTop = 1f
    val skeletonPrice = androidx.compose.ui.geometry.Size(64f, 22f)
    val skeletonDetail = androidx.compose.ui.geometry.Size(48f, 10f)
    const val skeletonPriceTop = 10f
    const val titleGap = 6f
    // Tip chip.
    const val tipHeight = 40f
    val skeletonTip = androidx.compose.ui.geometry.Size(34f, 10f)
    // Problem card.
    val problemGap = SwiftlyTokens.Spacing.md
    const val problemGlyph = 20f
    const val problemGlyphField = 22f
    const val problemCaptionGap = 2f
    val problemPadV = SwiftlyTokens.Spacing.sm
    const val problemPadLeading = 14f
    val problemPadTrailing = SwiftlyTokens.Spacing.sm
    const val retryPadH = 14f
    const val retryHeight = 36f
    // Status card.
    const val statusPad = 14f
    const val statusDisc = 44f
    const val statusGlyph = 18f
    const val statusLineGap = 3f
    // Ask card.
    const val askPad = 18f
    val askGap = SwiftlyTokens.Spacing.md
    val askLineGap = SwiftlyTokens.Spacing.xs
    val askButtonsTop = SwiftlyTokens.Spacing.lg
    const val askButtonsGap = 10f

    // Offer page layout (the sheet around the cards).
    const val offerHeroTop = 44f
    const val offerTitleGap = 6f
    const val offerTitleTop = 22f
    const val offerProblemTop = 18f
    val offerPlansTop = SwiftlyTokens.Spacing.page
    const val offerTipsTop = 10f
    val offerBottom = SwiftlyTokens.Spacing.md
    const val plansGap = 10f
    val tipsGap = SwiftlyTokens.Spacing.sm
    const val tipsLeadLabel = 2f
    const val footerTop = 14f
    const val footerBottom = 10f
    val footerGap = SwiftlyTokens.Spacing.sm
    const val legalTop = 2f
    val legalGap = SwiftlyTokens.Spacing.xs
    const val legalHeight = 32f
    const val waitGap = 6f
    const val dot = 5f
    // Thank-you page layout.
    const val thanksSide = 26f
    const val thanksTop = 100f
    const val thanksIcon = 104f
    const val thanksIconCorner = 23.4f
    const val thanksHug = 4f
    const val thanksTitleTop = 26f
    val thanksTitleBottom = SwiftlyTokens.Spacing.sm
    const val thanksNoteTop = 18f
    val thanksNoteSide = SwiftlyTokens.Spacing.xs
    val thanksButtonsGap = SwiftlyTokens.Spacing.sm
    val thanksHugDuration: Double = SwiftlyLook.Motion.thanksHug.duration.toDouble()
    // Intro sheet layout.
    const val introGap = 14f
    const val introHeart = 28f
    const val introDisc = 60f
    val introFactsGap = SwiftlyTokens.Spacing.md
    val introFactsTop = SwiftlyTokens.Spacing.xs
    const val introButtonsGap = 10f
    const val introTop = 30f
    val introBottom = SwiftlyTokens.Spacing.md
    const val factField = 32f
    const val factGlyph = 14f
    const val factTextTop = 5f

    /** The animation for choosing a plan or a tip: the selection spring without overshoot; a short fade where motion is reduced. */
    fun <T> choiceAnimation(reduced: Boolean, fallback: FiniteAnimationSpec<T>): FiniteAnimationSpec<T> =
        if (reduced) fallback else SwiftlyMotion.spec(SwiftlyMotion.Role.Select)

    /** The loops of the thank-you page stand still when motion is reduced or a gate run compares two still frames. */
    fun hugAnimation(): InfiniteRepeatableSpec<Float> =
        infiniteRepeatable(tween((thanksHugDuration * 1000).toInt(), easing = SwiftlyPending.curveEaseInOut.let { CubicBezierEasing(it[0], it[1], it[2], it[3]) }), RepeatMode.Reverse)

    /** Whether a choice may be made: prices are shown and no purchase is running. */
    fun canChoose(pricesShown: Boolean, purchasing: Boolean) = pricesShown && !purchasing

    /** Whether the buy button is ready: something is chosen, prices are shown, no purchase is running. */
    fun canBuy(hasChoice: Boolean, pricesShown: Boolean, purchasing: Boolean) = hasChoice && pricesShown && !purchasing

    /**
     * The brightness of one of the three waiting dots at a time (seconds). Each dot lags the one before by 0.2 s in a 1.2 s cycle;
     * the peak is 1, the low 0.2. Still dots stand at 0.6.
     */
    fun dotOpacity(index: Int, time: Double, reduced: Boolean): Double {
        if (reduced) return 0.6
        val cycle = 1.2
        val phase = (time / cycle - index * 0.2 / cycle) % 1.0
        val wrapped = if (phase < 0) phase + 1 else phase
        return 0.2 + 0.8 * (1 - abs(wrapped * 2 - 1))
    }
}

// Values only this file uses (PlanCard.swift, the raw numbers of the bodies).
private const val statusGlowRadius = 220f // :344

private fun pill(): RoundedCornerShape = RoundedCornerShape(percent = 50)

/** One card of the support offer: one composable per [SwiftlyPlanCardMode]. */
object SwiftlyPlanCard {
    /** A plan tile. [price] `null` means the prices are not in yet: bars of the price's size stand in. */
    @Composable
    fun Plan(
        title: String, detail: String, price: String?, chosen: Boolean, check: SwiftlyGlyphSlot, colors: SwiftlyLookColors,
        onClick: () -> Unit, modifier: Modifier = Modifier, badge: String? = null,
    ) {
        SwiftlyTextScales(true) {
            val shape = smoothRoundedShape(SwiftlyPlanMetric.tileRadius.dp)
            Box(
                modifier.fillMaxWidth().fillMaxHeight().background(colors.surface, shape)
                    .then(if (chosen) Modifier.border(SwiftlyPlanMetric.ringWidth.dp, colors.accent, shape) else Modifier)
                    .semantics(mergeDescendants = true) { selected = chosen }
                    .tap(onClick),
            ) {
                Column(
                    Modifier.fillMaxWidth().padding(SwiftlyPlanMetric.tilePadding.dp).heightIn(min = SwiftlyPlanMetric.tileMinHeight.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.titleGap.dp)) {
                        LookText(title, SwiftlyLookType.label, colors.quiet, maxLines = 1)
                        if (badge != null) LookText(badge, SwiftlyLookType.label, colors.accent, maxLines = 1)
                    }
                    Crossfade(price, animationSpec = motion(SwiftlyMotion.Role.Select), label = "planPrice") { shown ->
                        if (shown != null) {
                            Column {
                                LookText(shown, SwiftlyLookType.price, colors.text, Modifier.padding(top = SwiftlyPlanMetric.priceTop.dp), tabular = true)
                                LookText(detail, SwiftlyLookType.small, colors.veryQuiet, Modifier.padding(top = SwiftlyPlanMetric.detailTop.dp))
                            }
                        } else {
                            Column {
                                SwiftlySkeletonBar(
                                    SwiftlyPlanMetric.skeletonPrice.width, SwiftlyPlanMetric.skeletonPrice.height,
                                    modifier = Modifier.padding(top = SwiftlyPlanMetric.skeletonPriceTop.dp),
                                )
                                SwiftlySkeletonBar(
                                    SwiftlyPlanMetric.skeletonDetail.width, SwiftlyPlanMetric.skeletonDetail.height,
                                    modifier = Modifier.padding(top = SwiftlyPlanMetric.priceTop.dp),
                                )
                            }
                        }
                    }
                }
                Box(Modifier.align(Alignment.TopEnd).padding(SwiftlyPlanMetric.indicatorInset.dp)) { Indicator(chosen, check, colors) }
            }
        }
    }

    /** An empty ring, or the accent check. The two cross-fade. */
    @Composable
    private fun Indicator(chosen: Boolean, check: SwiftlyGlyphSlot, colors: SwiftlyLookColors) {
        val ring by animateFloatAsState(if (chosen) 0f else 1f, motion(SwiftlyMotion.Role.Select), label = "indicatorRing")
        val mark by animateFloatAsState(if (chosen) 1f else 0f, motion(SwiftlyMotion.Role.Select), label = "indicatorCheck")
        Box(Modifier.size(SwiftlyPlanMetric.indicator.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
            Box(
                Modifier.size(SwiftlyPlanMetric.indicator.dp).alpha(ring)
                    .border(SwiftlyPlanMetric.indicatorLine.dp, colors.text.copy(alpha = colors.text.alpha * SwiftlyTokens.State.planIndicatorEdge), CircleShape),
            )
            // Fades in where the ring fades out; no growth from 40 % (nothing appears from nearly nothing).
            Box(
                Modifier.size(SwiftlyPlanMetric.indicator.dp).alpha(mark).background(colors.accent, CircleShape),
                contentAlignment = Alignment.Center,
            ) { DrawGlyph(check, SwiftlyPlanMetric.indicatorGlyph.dp, colors.onAccent) }
        }
    }

    /** A tip chip. [label] is what TalkBack reads before the price. */
    @Composable
    fun Tip(price: String?, label: String, chosen: Boolean, colors: SwiftlyLookColors, onClick: () -> Unit, modifier: Modifier = Modifier) {
        SwiftlyTextScales(true) {
            Box(
                modifier.fillMaxWidth().heightIn(min = SwiftlyPlanMetric.tipHeight.dp).background(colors.surface, pill())
                    .then(if (chosen) Modifier.border(SwiftlyPlanMetric.ringWidth.dp, colors.accent, pill()) else Modifier)
                    .semantics { contentDescription = "$label, ${price ?: ""}"; selected = chosen }
                    .tap(onClick),
                contentAlignment = Alignment.Center,
            ) {
                if (price != null) {
                    LookText(
                        price, SwiftlyLookType.labelStrong, if (chosen) colors.text else colors.text.copy(alpha = colors.text.alpha * SwiftlyTokens.State.planLabelDim),
                        maxLines = 1, shrink = true, tabular = true,
                    )
                } else {
                    SwiftlySkeletonBar(SwiftlyPlanMetric.skeletonTip.width, SwiftlyPlanMetric.skeletonTip.height)
                }
            }
        }
    }

    /** The store did not answer. */
    @Composable
    fun Problem(
        title: String, detail: String, glyph: SwiftlyGlyphSlot, retryTitle: String, retryLabel: String, colors: SwiftlyLookColors,
        retry: () -> Unit, modifier: Modifier = Modifier,
    ) {
        SwiftlyTextScales(true) {
            Row(
                modifier.fillMaxWidth().background(colors.surface, smoothRoundedShape(SwiftlyPlanMetric.tileRadius.dp))
                    .padding(
                        start = SwiftlyPlanMetric.problemPadLeading.dp, end = SwiftlyPlanMetric.problemPadTrailing.dp,
                        top = SwiftlyPlanMetric.problemPadV.dp, bottom = SwiftlyPlanMetric.problemPadV.dp,
                    ),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.problemGap.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    Modifier.size(SwiftlyPlanMetric.problemGlyphField.dp).clearAndSetSemantics { },
                    contentAlignment = Alignment.Center,
                ) { DrawGlyph(glyph, SwiftlyPlanMetric.problemGlyph.dp, colors.quiet) }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.problemCaptionGap.dp)) {
                    LookText(title, SwiftlyLookType.bodyStrong, colors.text)
                    LookText(detail, SwiftlyLookType.caption, colors.veryQuiet)
                }
                Box(
                    Modifier.heightIn(min = SwiftlyTokens.Size.controlHeight.dp).semantics { contentDescription = retryLabel }.tap(retry),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier.heightIn(min = SwiftlyPlanMetric.retryHeight.dp).background(colors.raised, pill())
                            .padding(horizontal = SwiftlyPlanMetric.retryPadH.dp),
                        contentAlignment = Alignment.Center,
                    ) { LookText(retryTitle, SwiftlyLookType.labelStrong, colors.text) }
                }
            }
        }
    }

    /** The supporter status. */
    @Composable
    fun Status(title: String, detail: String, glyph: SwiftlyGlyphSlot, colors: SwiftlyLookColors, modifier: Modifier = Modifier) {
        SwiftlyTextScales(true) {
            val shape = smoothRoundedShape(SwiftlyCorner.area.dp)
            Row(
                modifier.fillMaxWidth().clip(shape).background(colors.surface)
                    .drawBehind {
                        drawRect(
                            Brush.radialGradient(
                                listOf(colors.accent.copy(alpha = colors.accent.alpha * SwiftlyTokens.State.planGlow), colors.accent.copy(alpha = 0f)),
                                center = Offset.Zero, radius = statusGlowRadius.dp.toPx(),
                            ),
                        )
                    }
                    .semantics(mergeDescendants = true) { }
                    .padding(SwiftlyPlanMetric.statusPad.dp),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.statusPad.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                SwiftlyLookGlow(glyph, SwiftlyPlanMetric.statusDisc, SwiftlyPlanMetric.statusGlyph, colors)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.statusLineGap.dp)) {
                    LookText(title, SwiftlyLookType.heading, colors.text)
                    LookText(detail, SwiftlyLookType.caption, colors.quiet)
                }
            }
        }
    }

    /** The quiet ask: texts on top, the buttons under them. */
    @Composable
    fun Ask(colors: SwiftlyLookColors, texts: @Composable ColumnScope.() -> Unit, buttons: @Composable RowScope.() -> Unit, modifier: Modifier = Modifier) {
        SwiftlyTextScales(true) {
            Column(
                modifier.fillMaxWidth().background(colors.surface, smoothRoundedShape(SwiftlyCorner.card.dp)).padding(SwiftlyPlanMetric.askPad.dp),
            ) {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.askLineGap.dp), content = texts)
                Row(
                    Modifier.padding(top = SwiftlyPlanMetric.askButtonsTop.dp),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.askButtonsGap.dp), content = buttons,
                )
            }
        }
    }

    /** One fact of the intro. [accented] turns the glyph to the look's accent. */
    @Composable
    fun Fact(glyph: SwiftlyGlyphSlot, text: String, accented: Boolean, colors: SwiftlyLookColors, modifier: Modifier = Modifier) {
        SwiftlyTextScales(true) {
            Row(modifier, horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.introFactsGap.dp), verticalAlignment = Alignment.Top) {
                Box(
                    Modifier.size(SwiftlyPlanMetric.factField.dp).clearAndSetSemantics { }
                        .background(colors.raised, smoothRoundedShape(SwiftlyTokens.Radius.small.dp)),
                    contentAlignment = Alignment.Center,
                ) { DrawGlyph(glyph, SwiftlyPlanMetric.factGlyph.dp, if (accented) colors.accent else colors.text) }
                LookText(text, SwiftlyLookType.body, colors.text, Modifier.weight(1f, fill = false).padding(top = SwiftlyPlanMetric.factTextTop.dp))
            }
        }
    }
}

/** The three dots after "Waiting for the App Store": they light up one after the other, in the current content colour. */
@Composable
fun SwiftlyWaitingDots(reduced: Boolean, modifier: Modifier = Modifier) {
    var now by androidx.compose.runtime.remember { mutableLongStateOf(0L) }
    LaunchedEffect(reduced) {
        if (reduced) return@LaunchedEffect
        while (true) androidx.compose.runtime.withFrameMillis { now = it }
    }
    val tint = LocalContentColor.current
    Row(modifier.clearAndSetSemantics { }, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
        for (index in 0 until 3) {
            Box(
                Modifier.size(SwiftlyPlanMetric.dot.dp)
                    .alpha(SwiftlyPlanMetric.dotOpacity(index, now / 1000.0, reduced).toFloat()).background(tint, CircleShape),
            )
        }
    }
}
