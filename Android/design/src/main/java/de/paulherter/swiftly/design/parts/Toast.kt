// Twin of Parts/Toast.swift: one toast family, a short message that goes away by itself. Touch floats a capsule above the bottom
// (or top) edge, the desktop a capsule with a hairline that the page places, the TV a warning card with its symbol. Showing,
// announcing to TalkBack and leaving after a time that fits the text are written once.
//
// iOS -> Android: `AccessibilityNotification.Announcement` is `View.announceForAccessibility`. The enter/leave fade is the
// holder's `AnimatedVisibility`; the toast itself only draws.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlinx.coroutines.delay

/** What follows the app: the typeface (see `LocalSwiftlyTypeface`), the warning colour (follows the user's look) and the warning symbol. */
class SwiftlyToastLook(
    val warning: () -> Color = { SwiftlyTokens.Colors.stateWarning.color },
    /** The icon set's glyph by name and size in points; the default draws nothing. */
    val icon: @Composable (name: String, size: Float?) -> Unit = { _, _ -> },
)

val LocalSwiftlyToastLook = compositionLocalOf { SwiftlyToastLook() }

/** Pure rules, apart from the view so a test can read them. */
object SwiftlyToastRules {
    /**
     * Seconds a text stays: three, longer texts a second per 18 characters, at most six; on the TV always six (nobody taps a
     * message away with a remote, and it must not stay).
     */
    fun seconds(text: String, device: SwiftlyDevice): Double {
        if (device == SwiftlyDevice.Tv) return SwiftlyPartsTheme.toastMax.toDouble()
        return minOf(SwiftlyPartsTheme.toastMax.toDouble(), maxOf(SwiftlyPartsTheme.toastMin.toDouble(), text.length / SwiftlyPartsTheme.toastCharsPerSecond.toDouble()))
    }

    /** With a button ("Undo") at least five seconds; [spoken]: TalkBack is on, and the button has to be found by ear. */
    fun seconds(text: String, device: SwiftlyDevice, hasAction: Boolean, spoken: Boolean = false): Double {
        val time = seconds(text, device)
        if (!hasAction) return time
        return maxOf(time, (if (spoken) SwiftlyPartsTheme.toastMinActionSpoken else SwiftlyPartsTheme.toastMinAction).toDouble())
    }
}

/** Where a touch toast floats. */
enum class SwiftlyToastPlacement { Bottom, Top }

/** A button at the end of a toast ("Undo"). The label is the caller's own string. */
class SwiftlyToastAction(val label: String, val run: () -> Unit)

/**
 * A toast. Model-free: the text in, a [close] that clears whatever holds the message out.
 *
 * @param close called when the time is up; `null` keeps the toast until its holder removes it (the desktop's, tap to clear).
 * @param placement where the touch toast floats; the desktop's and the TV's are placed by the page.
 * @param action an optional button after the text (touch and desktop); a tap runs it and then closes the toast.
 */
@Composable
fun SwiftlyToast(
    text: String,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    placement: SwiftlyToastPlacement = SwiftlyToastPlacement.Top,
    action: SwiftlyToastAction? = null,
    close: (() -> Unit)? = null,
) {
    val look = LocalSwiftlyToastLook.current
    val view = LocalView.current
    val currentClose by rememberUpdatedState(close)
    // Bound to the text: a second message that arrives while the first shows gets its own time.
    key(text) {
        LaunchedEffect(text) {
            // The toast appears without focus, so TalkBack is told.
            view.announceForAccessibility(text)
            if (currentClose == null) return@LaunchedEffect
            val spoken = (view.context.getSystemService(android.content.Context.ACCESSIBILITY_SERVICE) as? android.view.accessibility.AccessibilityManager)
                ?.isTouchExplorationEnabled == true
            delay((SwiftlyToastRules.seconds(text, device, hasAction = action != null, spoken = spoken) * 1000).toLong())
            currentClose?.invoke()
        }
        when (device) {
            SwiftlyDevice.Phone, SwiftlyDevice.Pad -> ToastFloating(text, modifier, placement, action, close)
            SwiftlyDevice.Desktop -> ToastCapsuleWithEdge(text, modifier, action, close)
            SwiftlyDevice.Tv -> ToastCard(text, modifier, look)
        }
    }
}

@Composable
private fun ToastActionButton(action: SwiftlyToastAction?, close: (() -> Unit)?) {
    if (action == null) return
    val source = remember { MutableInteractionSource() }
    // The button brings a finger's own height, so the capsule does not grow by its padding too.
    val hit = if (SwiftlyDevice.current == SwiftlyDevice.Desktop) 0f else SwiftlyTokens.Size.controlHeight
    Box(
        Modifier.swiftlyPressable(source, SwiftlyTokens.State.pressedScale) { action.run(); close?.invoke() }
            .defaultMinSize(minWidth = hit.dp, minHeight = hit.dp),
        contentAlignment = Alignment.Center,
    ) { BasicText(action.label, Modifier, partText(SwiftlyPartsTheme.toastText).copy(color = SwiftlyTokens.Colors.accentSelection.color)) }
}

/** Touch: a capsule above the bottom edge that lets every touch through (with a button only the capsule takes touches). */
@Composable
private fun ToastFloating(text: String, modifier: Modifier, placement: SwiftlyToastPlacement, action: SwiftlyToastAction?, close: (() -> Unit)?) {
    val bottom = placement == SwiftlyToastPlacement.Bottom
    Box(modifier.fillMaxSize(), contentAlignment = if (bottom) Alignment.BottomCenter else Alignment.TopCenter) {
        Row(
            Modifier
                .padding(
                    top = (if (bottom) 0f else SwiftlyTokens.Size.toastEdgeTop).dp,
                    bottom = (if (bottom) SwiftlyPartsTheme.toastBottom else 0f).dp,
                    start = SwiftlyPartsTheme.toastSide.dp, end = SwiftlyPartsTheme.toastSide.dp,
                )
                .clip(CircleShape).background(SwiftlyTokens.Colors.surfaceControl.color)
                .padding(horizontal = SwiftlyPartsTheme.toastPadH.dp, vertical = (if (action == null) SwiftlyPartsTheme.toastPadV else 0f).dp),
            horizontalArrangement = Arrangement.spacedBy((SwiftlyPartsTheme.toastGapTV / 2).dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            val style = partText(SwiftlyPartsTheme.toastText).copy(color = SwiftlyTokens.Colors.textPrimary.color, textAlign = TextAlign.Center)
            if (action == null) {
                BasicText(text, Modifier.weight(1f, fill = false), style, maxLines = 2, overflow = TextOverflow.Ellipsis)
            } else {
                // What can be undone stands at the end ("… entfernt"): the title gives way, not the word. Compose cuts the middle of a single line only.
                BoxWithConstraints(Modifier.weight(1f, fill = false)) {
                    val measurer = rememberTextMeasurer()
                    val width = constraints.maxWidth
                    val shown = remember(text, width, style) {
                        middleCut(text) { !measurer.measure(it, style, maxLines = 2, constraints = Constraints(maxWidth = width)).hasVisualOverflow }
                    }
                    BasicText(shown, Modifier.semantics { contentDescription = text }, style, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            ToastActionButton(action, close)
        }
    }
}

/** [text], or its longest form with "…" in the middle that [fits]. */
internal fun middleCut(text: String, fits: (String) -> Boolean): String {
    if (fits(text)) return text
    fun cut(keep: Int) = text.take((keep + 1) / 2).trimEnd() + "…" + text.takeLast(keep / 2).trimStart()
    var fit = 0
    var over = text.length
    while (over - fit > 1) {
        val keep = (fit + over) / 2
        if (fits(cut(keep))) fit = keep else over = keep
    }
    return cut(fit)
}

/** Desktop: a capsule that floats above the page; the hairline is one of the few edges the design allows. */
@Composable
private fun ToastCapsuleWithEdge(text: String, modifier: Modifier, action: SwiftlyToastAction?, close: (() -> Unit)?) {
    Row(
        modifier.height(SwiftlyPartsTheme.toastMacHeight.dp)
            .clip(CircleShape).background(SwiftlyTokens.Colors.surfaceRaised.color)
            .border(SwiftlyPartsTheme.rowHairline.dp, SwiftlyTokens.Colors.borderEdge.color, CircleShape)
            .padding(horizontal = SwiftlyPartsTheme.toastMacPadH.dp),
        horizontalArrangement = Arrangement.spacedBy((SwiftlyPartsTheme.toastGapTV / 2).dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicText(
            text, Modifier, partText(SwiftlyTokens.TypeScale.bodyDefault).copy(color = SwiftlyTokens.Colors.textPrimary.color),
            maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        ToastActionButton(action, close)
    }
}

/** TV: a warning card with its symbol and a thin edge in the warning colour. */
@Composable
private fun ToastCard(text: String, modifier: Modifier, look: SwiftlyToastLook) {
    val warning = look.warning()
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.tile.dp)
    Row(
        modifier.widthIn(max = SwiftlyPartsTheme.toastWidthTV.dp)
            .clip(shape).background(SwiftlyTokens.Colors.surfaceRaised.color)
            .border(SwiftlyPartsTheme.toastLineTV.dp, warning.copy(alpha = SwiftlyPartsTheme.toastLineTVOpacity), shape)
            .padding(horizontal = SwiftlyPartsTheme.toastPadHTV.dp, vertical = SwiftlyPartsTheme.toastPadVTV.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.toastGapTV.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides warning, LocalTextStyle provides partFont(SwiftlyPartsTheme.toastTextTV)) {
            look.icon("exclamationmark.triangle.fill", SwiftlyPartsTheme.toastGlyphTV)
        }
        BasicText(
            text, Modifier.weight(1f, fill = false), partText(SwiftlyPartsTheme.toastTextTV).copy(color = warning, textAlign = TextAlign.Start),
            maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
    }
}
