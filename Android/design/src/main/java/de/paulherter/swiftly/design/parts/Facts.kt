// Twin of Parts/Facts.swift: the facts line under a title (rating, age rating, the playback mark) as one quiet text line, no
// boxes, no chips. The "ok" fact (Direct Play) takes the accent. Plus [SwiftlyFactRow], one label/value line of the file facts.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

enum class SwiftlyFactTone { Quiet, Ok, Warning }

class SwiftlyFact(val text: String, val tone: SwiftlyFactTone = SwiftlyFactTone.Quiet, val glyph: (@Composable () -> Unit)? = null)

/**
 * @param reserving keeps the place of the last fact while it is not known yet (drawn invisible), so nothing moves when it arrives.
 * @param warningWord the spoken word before a warning ("Hinweis"), so it is not only a colour.
 */
@Composable
fun SwiftlyFactsLine(facts: List<SwiftlyFact>, modifier: Modifier = Modifier, reserving: String? = null, warningWord: String = "Hinweis") {
    fun color(tone: SwiftlyFactTone): Color = when (tone) {
        SwiftlyFactTone.Quiet -> SwiftlyTokens.Colors.textTertiary.color
        SwiftlyFactTone.Ok -> SwiftlyTokens.Colors.accentSelection.color
        SwiftlyFactTone.Warning -> SwiftlyTokens.Colors.stateWarning.color
    }
    @Composable
    fun fact(f: SwiftlyFact, oneLine: Boolean) {
        Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.factsInnerGap.dp), verticalAlignment = Alignment.CenterVertically) {
            CompositionLocalProvider(LocalContentColor provides color(f.tone)) {
                // The glyph is drawn at 13 pt, heavy when it is the "ok" fact.
                if (f.glyph != null) Box { f.glyph.invoke() }
                BasicText(
                    f.text, Modifier, partText(SwiftlyTokens.TypeScale.labelTile).copy(color = color(f.tone)),
                    maxLines = if (oneLine) 1 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
    val spoken = facts.joinToString(", ") { if (it.tone == SwiftlyFactTone.Warning) "$warningWord: ${it.text}" else it.text }
    // One line while it fits; at large type the facts wrap onto further lines instead of being cut off.
    SwiftlyViewThatFits(
        modifier.clearAndSetSemantics { contentDescription = spoken },
        {
            Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.factsGap.dp), verticalAlignment = Alignment.CenterVertically) {
                facts.forEach { fact(it, true) }
                if (reserving != null) BasicText(reserving, Modifier.alpha(0f), partText(SwiftlyTokens.TypeScale.labelTile), maxLines = 1)
            }
        },
        {
            SwiftlyFlowLayout(Modifier.fillMaxWidth(), SwiftlyPartsTheme.factsGap, SwiftlyPartsTheme.factsInnerGap) {
                facts.forEach { fact(it, false) }
            }
        },
    )
}

/**
 * One line of the file facts: a quiet label at the left, the value right-aligned in tabular figures (resolutions, frame rates and
 * bitrates stand in a column). At least `factRowMin` tall so rows stay even with a one-line value.
 */
@Composable
fun SwiftlyFactRow(label: String, value: String, modifier: Modifier = Modifier) {
    val style = partFont(SwiftlyTokens.TypeScale.captionDefault).copy(fontFeatureSettings = "tnum")
    Row(
        // The first lines share one baseline; the pair stands in the middle of the minimum height.
        modifier.fillMaxWidth().heightIn(min = SwiftlyPartsTheme.factRowMin.dp).wrapContentHeight(Alignment.CenterVertically),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp),
    ) {
        // The label keeps its width; a long value (a file name or path without gaps) shortens in the middle on two lines
        // instead of squeezing the label into a column of broken letters.
        BasicText(label, Modifier.alignByBaseline(), style.copy(color = SwiftlyTokens.Colors.textSecondary.color), maxLines = 1, softWrap = false)
        BasicText(
            value, Modifier.weight(1f).alignByBaseline(), style.copy(color = SwiftlyTokens.Colors.textPrimary.color, textAlign = TextAlign.End),
            maxLines = 2, overflow = TextOverflow.MiddleEllipsis,
        )
    }
}
