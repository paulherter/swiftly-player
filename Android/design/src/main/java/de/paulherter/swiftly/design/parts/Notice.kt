// Twin of Parts/Notice.swift: one notice family ("Hinweis"). A card that tells you one thing and offers one way on (a request has
// arrived), and the quiet line that says the server does not answer (offline). Surface, radius, type, the close button and its
// reach are written once; a page never draws a notice itself. Model-free: texts and glyphs in, taps out.
//
// iOS -> Android: the two SwiftUI inits (`card:` / `line:`) are two composables. Glyphs and the picture are slots.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion

/** What the notice is. */
enum class SwiftlyNoticeMode {
    /** A card: picture, one line, one quiet action, a close button. */
    Card,
    /** One quiet line with a small glyph (no connection). Draws no surface, takes no tap. */
    Line,
}

/** Sizes of the card that other layouts depend on (the placeholder in the size of the real card). */
object SwiftlyNoticeMetric {
    /** The picture of the card (a poster at two to three), width x height. */
    val picture = androidx.compose.ui.geometry.Size(SwiftlyTokens.Size.noticeCoverW, SwiftlyTokens.Size.noticeCoverH)
    /** Padding inside the card. */
    val padding = SwiftlyTokens.Spacing.md
    /** The close button's field: the hit area, drawn small in its corner. */
    val closeField = SwiftlyTokens.Size.controlHeight
    val closeGlyph = SwiftlyTokens.Spacing.lg - SwiftlyTokens.Spacing.xs
    val lineGlyph = SwiftlyTokens.Spacing.lg - 1
}

/** The quiet line. [text] is a fixed word the app looks up, or a server text as it is. */
@Composable
fun SwiftlyNoticeLine(text: String, modifier: Modifier = Modifier, glyph: (@Composable () -> Unit)? = null) {
    val style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color)
    Row(
        modifier.fillMaxWidth().semantics(mergeDescendants = true) { },
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (glyph != null) CompositionLocalProvider(
            LocalContentColor provides SwiftlyTokens.Colors.textTertiary.color,
            LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.captionDefault),
        ) { Box(Modifier.clearAndSetSemantics { }) { glyph() } }
        BasicText(text, Modifier, style)
    }
}

/**
 * The card.
 * @param title the line (server text, shown as it is).
 * @param caption a small word under the line.
 * @param badge how many cards a closed stack holds (front card only).
 * @param picture the poster, already clipped to nothing; the card rounds it. `null` when the title has no poster: the slot
 *   collapses, the text starts at the card's padding.
 */
@Composable
fun SwiftlyNoticeCard(
    title: String,
    actionTitle: String,
    onAction: () -> Unit,
    closeLabel: String,
    onClose: () -> Unit,
    closeGlyph: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    caption: String? = null,
    badge: Int? = null,
    picture: (@Composable () -> Unit)? = null,
    actionGlyph: (@Composable () -> Unit)? = null,
    device: SwiftlyDevice = SwiftlyDevice.current,
) {
    val scale = if (device == SwiftlyDevice.Tv) SwiftlyPartsTheme.tvScale else 1f
    val shape = smoothRoundedShape(SwiftlyCorner.card.dp)
    Box(
        modifier.fillMaxWidth().clip(shape).background(SwiftlyTokens.Colors.surfaceControl.color),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier.fillMaxWidth().padding((SwiftlyNoticeMetric.padding * scale).dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            if (picture != null) Box(
                Modifier.size((SwiftlyNoticeMetric.picture.width * scale).dp, (SwiftlyNoticeMetric.picture.height * scale).dp)
                    .clip(smoothRoundedShape(SwiftlyTokens.Radius.small.dp)).clearAndSetSemantics { },
            ) { picture() }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                BasicText(
                    title, Modifier,
                    partText(SwiftlyTokens.TypeScale.labelNotice).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                if (caption != null || badge != null) Row(
                    horizontalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.sm - 2).dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (caption != null) BasicText(
                        caption, Modifier, partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                    )
                    if (badge != null) BasicText(
                        java.text.NumberFormat.getIntegerInstance().format(badge),
                        Modifier.clip(CircleShape).background(SwiftlyTokens.Colors.surfaceRaised.color)
                            .padding(horizontal = SwiftlyTokens.Size.noticePadH.dp, vertical = SwiftlyTokens.Size.noticePadV.dp),
                        partText(SwiftlyTokens.TypeScale.labelMeta).copy(color = SwiftlyTokens.Colors.textSecondary.color, fontFeatureSettings = "tnum"),
                    )
                }
            }
            // The one way on stands at the card's trailing edge, under the close button, so the card is filled across its width
            // and stays as low as the picture (no third line for the button).
            Box(Modifier.align(Alignment.Bottom)) {
                SwiftlyButton(
                    actionTitle, SwiftlyButtonStyle(SwiftlyButtonMode.Quiet, SwiftlyButtonSize.Compact, stretches = false),
                    onAction, glyph = actionGlyph,
                )
            }
        }
        // The close button dims while pressed, like the quiet button.
        val source = remember { MutableInteractionSource() }
        val pressed by source.collectIsPressedAsState()
        val dim by animateFloatAsState(
            if (pressed) SwiftlyTokens.State.pressedDim else 1f,
            if (pressed) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), label = "noticeClose",
        )
        Box(
            Modifier.align(Alignment.TopEnd).size(SwiftlyNoticeMetric.closeField.dp).graphicsLayer { alpha = dim }
                .semantics { contentDescription = closeLabel }
                .clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClose),
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(
                LocalContentColor provides SwiftlyTokens.Colors.textTertiary.color,
                LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelGroup),
            ) { closeGlyph() }
        }
    }
}
