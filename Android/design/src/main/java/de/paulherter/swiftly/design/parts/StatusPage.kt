// Twin of Parts/StatusPage.swift: one status family. "Nothing here", "it failed", "no connection" and "one moment" are written once:
// symbol, one short line, at most one sentence, always a way out. A place picks a mode, a placement and (rarely) a size.
// Differs from iOS: the size is `SwiftlyDevice` (Pad = the SwiftUI "tablet" size, Desktop = "desktop"); "ViewThatFits, else
// ScrollView" is a column that is as tall as the room and scrolls only when words and buttons outgrow it; the symbol is a slot.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.Zero
import de.paulherter.swiftly.design.smoothRoundedShape
import android.content.res.Configuration
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.motion

/** What the page says. */
enum class SwiftlyStatusMode {
    /** Nothing to show (empty list, filter without hits, nothing requested yet). */
    Empty,
    /** Something failed (server did not answer, token refused, a player error). */
    Error,
    /** There is no connection; the symbol rests quieter than on an error. */
    Offline,
    /** One moment: a ring instead of the symbol. */
    Loading,
}

/** Where it stands. */
enum class SwiftlyStatusPlacement {
    /** The whole page: centred in the room it gets (phone landscape lays the symbol beside the words). */
    Page,
    /** A section within a page whose header already stands there: no disc, no second page start. */
    Inline,
    /** A card with a cause: a plate, what it is about, the sentence below. */
    Card,
}

/** One way out: a button under the words. */
class SwiftlyStatusAction(val title: String, val glyph: SwiftlyGlyphSlot? = null, val perform: () -> Unit)

/** The colours that follow the app's look. The defaults are the design tokens; the app passes its own. */
data class SwiftlyStatusLook(
    val title: Color = SwiftlyTokens.Colors.textPrimary.color,
    val text: Color = SwiftlyTokens.Colors.textSecondary.color,
    /** The quieter tone of a short hint within a page (nothing here). */
    val textQuiet: Color = SwiftlyTokens.Colors.textTertiary.color,
    val symbol: Color = SwiftlyTokens.Colors.textPrimary.color,
    val symbolQuiet: Color = SwiftlyTokens.Colors.textSecondary.color,
    val disc: Color = SwiftlyTokens.Colors.surfaceControl.color,
    /** The square plate of a problem card. */
    val plate: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val card: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val button: SwiftlyButtonLook = SwiftlyButtonLook.tokens,
    val typeface: SwiftlyTypeface? = null,
) {
    companion object { val tokens = SwiftlyStatusLook() }
}

// MARK: Rules (pure, so a test can read them)

/** The numbers of one size, all from the tokens (the TV set is the phone set times `tvScale`). */
data class SwiftlyStatusMetrics(
    val disc: Float, val symbol: Float, val title: TypeToken, val text: TypeToken, val textWidth: Float, val discGap: Float,
    val titleGap: Float, val actionGap: Float, val quietGap: Float, val side: Float, val spinner: Float, val button: SwiftlyButtonSize,
) {
    companion object {
        fun of(size: SwiftlyDevice): SwiftlyStatusMetrics {
            val phone = SwiftlyStatusMetrics(
                disc = SwiftlyTokens.Size.stateDisc, symbol = SwiftlyPartsTheme.statusSymbol,
                title = SwiftlyTokens.TypeScale.headingState, text = SwiftlyTokens.TypeScale.bodyDefault,
                textWidth = SwiftlyPartsTheme.statusTextWidth, discGap = SwiftlyTokens.Spacing.blockGap,
                titleGap = SwiftlyTokens.Spacing.sm, actionGap = SwiftlyTokens.Spacing.xl, quietGap = SwiftlyTokens.Spacing.lg,
                side = SwiftlyTokens.Spacing.pageWide, spinner = SwiftlyPartsTheme.spinner * 2, button = SwiftlyButtonSize.Regular,
            )
            return when (size) {
                SwiftlyDevice.Phone -> phone
                SwiftlyDevice.Pad -> phone.copy(textWidth = SwiftlyPartsTheme.statusTextWidthWide)
                SwiftlyDevice.Desktop -> phone.copy(button = SwiftlyButtonSize.Compact)
                SwiftlyDevice.Tv -> {
                    val k = SwiftlyPartsTheme.tvScale
                    SwiftlyStatusMetrics(
                        phone.disc * k, phone.symbol * k, phone.title.scaled(k), phone.text.scaled(k), phone.textWidth * k, phone.discGap * k,
                        phone.titleGap * k, phone.actionGap * k, phone.quietGap * k, phone.side * k, phone.spinner * k, SwiftlyButtonSize.Large,
                    )
                }
            }
        }

        /** The symbol's colour: an offline page rests quieter than an error or an empty one. */
        fun symbolIsQuiet(mode: SwiftlyStatusMode): Boolean = mode == SwiftlyStatusMode.Offline
    }
}

internal fun TypeToken.scaled(k: Float): TypeToken = TypeToken(size * k, weight, tracking * k, lineHeight * k)

// MARK: The page

/**
 * @param busy a retry is on its way: the symbol breathes, the main button waits instead of vanishing.
 * @param secondary the calm way out as a secondary button, where a page has one plain action that should neither shout (primary)
 *   nor hide as a link (quiet).
 * @param top inline only: space above (`null` is the standard room under a section's header).
 */
@Composable
fun SwiftlyStatusPage(
    mode: SwiftlyStatusMode,
    modifier: Modifier = Modifier,
    placement: SwiftlyStatusPlacement = SwiftlyStatusPlacement.Page,
    size: SwiftlyDevice? = null,
    symbol: SwiftlyGlyphSlot? = null,
    title: String? = null,
    text: String? = null,
    busy: Boolean = false,
    primary: SwiftlyStatusAction? = null,
    secondary: SwiftlyStatusAction? = null,
    quiet: SwiftlyStatusAction? = null,
    look: SwiftlyStatusLook = SwiftlyStatusLook.tokens,
    top: Dp? = null,
) {
    val device = size ?: SwiftlyDevice.current
    val m = remember(device) { SwiftlyStatusMetrics.of(device) }
    val c = StatusContext(mode, device, m, symbol, title, text, busy, primary, secondary, quiet, look, placement == SwiftlyStatusPlacement.Inline)
    val body: @Composable () -> Unit = {
        when (placement) {
            SwiftlyStatusPlacement.Page -> c.Page(modifier)
            SwiftlyStatusPlacement.Inline -> c.Inline(modifier, top)
            SwiftlyStatusPlacement.Card -> c.Card(modifier)
        }
    }
    if (look.typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides look.typeface, content = body) else body()
}

private class StatusContext(
    val mode: SwiftlyStatusMode, val device: SwiftlyDevice, val m: SwiftlyStatusMetrics, val symbol: SwiftlyGlyphSlot?, val title: String?,
    val text: String?, val busy: Boolean, val primary: SwiftlyStatusAction?, val secondary: SwiftlyStatusAction?,
    val quiet: SwiftlyStatusAction?, val look: SwiftlyStatusLook, val placementInline: Boolean,
) {
    val symbolColor: Color get() = if (SwiftlyStatusMetrics.symbolIsQuiet(mode)) look.symbolQuiet else look.symbol
    val hasButtons: Boolean get() = primary != null || secondary != null || quiet != null

    // MARK: Parts

    @Composable
    fun Mark(side: Float, symbolSize: Float) {
        if (mode == SwiftlyStatusMode.Loading) {
            SwiftlySpinner(color = symbolColor, diameter = m.spinner)
        } else if (symbol != null) {
            Box(
                Modifier.size(side.dp).swiftlyBreathing(busy, low = SwiftlyPartsTheme.statusBusy).clearAndSetSemantics { },
                contentAlignment = Alignment.Center,
            ) { DrawGlyph(symbol, symbolSize.dp, symbolColor) }
        }
    }

    @Composable
    fun Disc() {
        if (mode == SwiftlyStatusMode.Loading || symbol != null) {
            Box(contentAlignment = Alignment.Center) {
                if (mode != SwiftlyStatusMode.Loading) Box(Modifier.size(m.disc.dp).background(look.disc, CircleShape))
                Mark(m.disc, m.symbol)
            }
        }
    }

    @Composable
    fun Words(alignment: Alignment.Horizontal, textAlign: TextAlign, titleToken: TypeToken) {
        val textColor = if (placementInline && mode == SwiftlyStatusMode.Empty) look.textQuiet else look.text
        Column(Modifier.widthIn(max = m.textWidth.dp), verticalArrangement = Arrangement.spacedBy(m.titleGap.dp), horizontalAlignment = alignment) {
            if (title != null) {
                BasicText(title, Modifier.semantics { heading() }, style = partText(titleToken).copy(color = look.title, textAlign = textAlign))
            }
            if (text != null) BasicText(text, style = partText(m.text).copy(color = textColor, textAlign = textAlign))
        }
    }

    @Composable
    fun Buttons() {
        if (!hasButtons) return
        Column(verticalArrangement = Arrangement.spacedBy(m.quietGap.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            primary?.let { Button(it, SwiftlyButtonMode.Primary) }
            secondary?.let { Button(it, SwiftlyButtonMode.Secondary) }
            quiet?.let { Button(it, SwiftlyButtonMode.Quiet) }
        }
    }

    @Composable
    fun Button(action: SwiftlyStatusAction, buttonMode: SwiftlyButtonMode) {
        val isQuiet = buttonMode == SwiftlyButtonMode.Quiet
        val style = SwiftlyButtonStyle(buttonMode, size = m.button, stretches = false, tinted = isQuiet, look = look.button)
        SwiftlyButton(
            action.title, style, action.perform,
            glyph = if (action.glyph != null && !isQuiet) action.glyph else null,
            enabled = !(busy && !isQuiet),
        )
    }

    // MARK: Placements

    @Composable
    fun Page(modifier: Modifier) {
        val reduce = LocalReduceMotion.current
        // The entrance of the whole page: fade and scale from `statusEntryScale` (never from 0); Reduce Motion: fade only.
        var entered by remember { mutableStateOf(false) }
        LaunchedEffect(Unit) { entered = true }
        val progress by animateFloatAsState(if (entered) 1f else 0f, motion<Float>(SwiftlyMotion.Role.Standard), label = "statusEntry")
        val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE && device == SwiftlyDevice.Phone
        val pageOwnsErrorGlow = LocalSwiftlyPageOwnsErrorGlow.current
        BoxWithConstraints(
            modifier.graphicsLayer {
                alpha = progress.coerceIn(0f, 1f)
                val s = if (reduce) 1f else SwiftlyPartsTheme.statusEntryScale + (1f - SwiftlyPartsTheme.statusEntryScale) * progress
                scaleX = s; scaleY = s
            },
        ) {
            // A failed page rests on a faint red ground (`glow.error`); offline and empty keep the plain ground.
            if (mode == SwiftlyStatusMode.Error && !pageOwnsErrorGlow) SwiftlyPageBackdrop(SwiftlyBackdropMode.Error)
            // Natural height (centred when the room is larger); scrolls only when words and buttons outgrow a bounded room.
            val bounded = constraints.hasBoundedHeight
            Column(
                Modifier.fillMaxWidth().then(if (bounded) Modifier.verticalScroll(rememberScrollState()) else Modifier)
                    .then(if (bounded) Modifier.heightIn(min = maxHeight) else Modifier)
                    .padding(horizontal = m.side.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
            ) {
                if (landscape) {
                    Row(horizontalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xs).dp), verticalAlignment = Alignment.CenterVertically) {
                        Disc()
                        Column(verticalArrangement = Arrangement.spacedBy(m.titleGap.dp)) {
                            Words(Alignment.Start, TextAlign.Start, SwiftlyTokens.TypeScale.headingState)
                            if (hasButtons) Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { Buttons() }
                        }
                    }
                } else {
                    Box(Modifier.padding(bottom = if (title == null && text == null) Dp.Zero else m.discGap.dp)) { Disc() }
                    Words(Alignment.CenterHorizontally, TextAlign.Center, m.title)
                    Box(Modifier.padding(top = if (hasButtons) m.actionGap.dp else Dp.Zero)) { Buttons() }
                }
            }
        }
    }

    @Composable
    fun Inline(modifier: Modifier, top: Dp?) {
        Column(
            modifier.fillMaxWidth().padding(top = top ?: SwiftlyPartsTheme.statusInlineTop.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (mode == SwiftlyStatusMode.Loading) {
                SwiftlySpinner(color = symbolColor, diameter = SwiftlyPartsTheme.spinner)
            } else if (symbol != null) {
                Box(Modifier.padding(bottom = SwiftlyTokens.Spacing.md.dp)) { Mark(SwiftlyPartsTheme.statusSymbolInline, SwiftlyPartsTheme.statusSymbolInline) }
            }
            Words(Alignment.CenterHorizontally, TextAlign.Center, SwiftlyTokens.TypeScale.headingStateInline)
            Box(Modifier.padding(top = if (hasButtons) SwiftlyTokens.Spacing.sm.dp else Dp.Zero)) { Buttons() }
        }
    }

    @Composable
    fun Card(modifier: Modifier) {
        val shape = smoothRoundedShape(SwiftlyCorner.card.dp)
        Column(
            modifier.fillMaxWidth().background(look.card, shape).padding(SwiftlyTokens.Spacing.lg.dp)
                .semantics(mergeDescendants = true) { },
            verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp),
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.md + 2).dp), verticalAlignment = Alignment.CenterVertically) {
                if (symbol != null) {
                    Box(
                        Modifier.size(SwiftlyPartsTheme.statusPlate.dp).background(look.plate, shape).clearAndSetSemantics { },
                        contentAlignment = Alignment.Center,
                    ) { DrawGlyph(symbol, SwiftlyPartsTheme.statusPlateSymbol.dp, look.symbolQuiet) }
                }
                if (title != null) {
                    BasicText(title, style = partText(SwiftlyTokens.TypeScale.headingStateInline).copy(color = look.title))
                }
                Spacer(Modifier.weight(1f))
            }
            if (text != null) BasicText(text, style = partText(m.text).copy(color = look.text))
        }
    }
}
