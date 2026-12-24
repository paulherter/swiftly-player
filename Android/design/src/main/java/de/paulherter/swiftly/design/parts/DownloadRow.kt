// Twin of Parts/DownloadRow.swift: download row: what, how far, how big, and what you can press. Model-free: the thumbnail, the ring
// or arrow at the end and the select mark come in as slots; the two lines as strings. [tone] colours the second line (loading
// accent, failed in the error colour, otherwise quiet). The tap, the selection mode and the live estimate stay in the app's wrapper.
// Differs from iOS: `mac` is [SwiftlyDownloadRowSize.Desktop] (the label side is one button with the dim press look, the trailing
// control stays outside it); the select mark is a glyph slot tinted here; the mark's move-in is a slide + fade on desktop, a fade
// otherwise and under Reduce Motion.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyVisibility
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens

enum class SwiftlyDownloadTone { Quiet, Loading, Failed }

/** `Phone` is the row of the touch apps; `Desktop` lays the label side out as one button and keeps the trailing control outside it. */
enum class SwiftlyDownloadRowSize { Phone, Desktop }

object SwiftlyDownloadRowRules {
    fun lineColor(tone: SwiftlyDownloadTone): ColorToken = when (tone) {
        SwiftlyDownloadTone.Quiet -> SwiftlyTokens.Colors.textTertiary
        SwiftlyDownloadTone.Loading -> SwiftlyTokens.Colors.accentSelection
        SwiftlyDownloadTone.Failed -> SwiftlyTokens.Colors.stateError
    }
}

@Composable
fun SwiftlyDownloadRow(
    title: String,
    line: String,
    modifier: Modifier = Modifier,
    tone: SwiftlyDownloadTone = SwiftlyDownloadTone.Quiet,
    share: Float? = null,
    mark: SwiftlyGlyphSlot? = null,
    marked: Boolean = false,
    size: SwiftlyDownloadRowSize = SwiftlyDownloadRowSize.Phone,
    tap: (() -> Unit)? = null,
    keyboardMark: Boolean = false,
    thumb: @Composable () -> Unit,
    trailing: @Composable () -> Unit,
) {
    val desktop = size == SwiftlyDownloadRowSize.Desktop
    val label: @Composable (Modifier) -> Unit = { m ->
        DownloadLabel(title, line, tone, share, mark, marked, desktop, m, thumb)
    }
    if (desktop) {
        Row(
            modifier.fillMaxWidth()
                .padding(vertical = SwiftlyTokens.Spacing.md.dp, horizontal = SwiftlyTokens.Spacing.railTitle.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            label(
                Modifier.weight(1f)
                    .swiftlyDimPress(onClick = { tap?.invoke() }, markShown = keyboardMark)
                    .semantics(mergeDescendants = true) {
                        contentDescription = title; stateDescription = line; this.selected = marked
                    },
            )
            trailing()
        }
    } else {
        Row(
            modifier.fillMaxWidth().padding(vertical = SwiftlyTokens.Spacing.sm.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            label(Modifier.weight(1f))
            trailing()
        }
    }
}

@Composable
private fun DownloadLabel(
    title: String, line: String, tone: SwiftlyDownloadTone, share: Float?, mark: SwiftlyGlyphSlot?, marked: Boolean, desktop: Boolean,
    modifier: Modifier, thumb: @Composable () -> Unit,
) {
    val reduce = LocalReduceMotion.current
    // The circle comes in from the left and pushes the row ahead of it; a cross-fade with reduced motion.
    var lastMark by remember { mutableStateOf(mark) }
    if (mark != null) lastMark = mark
    val fade: FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Standard, reduceMotion = reduce)
    val slide: FiniteAnimationSpec<IntOffset> = SwiftlyMotion.spec(SwiftlyMotion.Role.Standard, reduceMotion = reduce)
    Row(
        modifier,
        horizontalArrangement = Arrangement.spacedBy((if (desktop) SwiftlyTokens.Spacing.lg else SwiftlyTokens.Spacing.md).dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SwiftlyVisibility(
            visible = mark != null,
            enter = fadeIn(fade) + (if (desktop && !reduce) slideInHorizontally(slide) { -it } else androidx.compose.animation.EnterTransition.None),
            exit = fadeOut(fade) + (if (desktop && !reduce) slideOutHorizontally(slide) { -it } else androidx.compose.animation.ExitTransition.None),
        ) {
            val glyph = lastMark
            if (glyph != null) {
                Row(Modifier.clearAndSetSemantics { }) {
                    DrawGlyph(
                        glyph, SwiftlyTokens.TypeScale.headingCategory.size.dp,
                        if (marked) SwiftlyTokens.Colors.accentSelection.color else SwiftlyTokens.Colors.textTertiary.color,
                    )
                }
            }
        }
        thumb()
        Column(
            if (desktop) Modifier else Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xs / 2).dp),
        ) {
            BasicText(
                title, style = partText(SwiftlyTokens.TypeScale.labelRowTitle).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            // Tabular digits: sizes and runtimes stand one under another and must not wander.
            BasicText(
                line,
                style = partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyDownloadRowRules.lineColor(tone).color, fontFeatureSettings = "tnum"),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (share != null) {
                SwiftlyProgress(share, Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp), mode = SwiftlyProgressMode.Row)
            }
        }
    }
}
