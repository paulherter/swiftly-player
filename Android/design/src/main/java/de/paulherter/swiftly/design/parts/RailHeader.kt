// Twin of Parts/RailHeader.swift: heading above a row of tiles (heading.rail), with an optional quiet link word at the right edge
// (label.link). Model-free: the two texts and their colours go in. The link is only a drawing: the caller wraps the header in the
// control that opens the full list (`Modifier.clickable`), so the whole row is the tap area. The row is 28 pt (the rails' height
// is computed from it); Compose widens the hit area to its 48 dp minimum touch target by itself, so `touchExtra` is not drawn.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken

/** Values the rail header needs that no design token names yet. */
object SwiftlyRailTheme {
    /** Height of the heading row when it carries a link. */
    const val linkRowHeight = 28f
}

object SwiftlyRailHeaderRules {
    /** On the TV the heading is the section heading at the TV factor (22 bold becomes 44 bold), as the app has always had it. */
    fun titleToken(device: SwiftlyDevice = SwiftlyDevice.Phone): TypeToken {
        if (device != SwiftlyDevice.Tv) return SwiftlyTokens.TypeScale.headingRail
        val t = SwiftlyTokens.TypeScale.headingSection
        val f = SwiftlyTokens.TV.factor
        return TypeToken(t.size * f, t.weight, t.tracking * f, t.lineHeight * f)
    }
    val linkToken: TypeToken get() = SwiftlyTokens.TypeScale.labelLink
    /** The row with a link keeps a minimum height: the rails' height is computed from it. */
    fun minHeight(hasLink: Boolean): Float? = if (hasLink) SwiftlyRailTheme.linkRowHeight else null
    /** Height the row takes in the layout. */
    fun layoutHeight(hasLink: Boolean, device: SwiftlyDevice = SwiftlyDevice.Phone): Float = minHeight(hasLink) ?: titleToken(device).lineHeight
    /** How far the tap area reaches above and below the row (none for a remote). */
    fun touchExtra(hasLink: Boolean, device: SwiftlyDevice = SwiftlyDevice.Phone): Float =
        if (device == SwiftlyDevice.Tv) 0f else maxOf(0f, (SwiftlyPartsTheme.minTarget - layoutHeight(hasLink, device)) / 2)
    /** The height of the tap area. */
    fun touchHeight(hasLink: Boolean, device: SwiftlyDevice = SwiftlyDevice.Phone): Float =
        layoutHeight(hasLink, device) + 2 * touchExtra(hasLink, device)
}

@Composable
fun SwiftlyRailHeader(
    title: String,
    titleColor: Color,
    linkColor: Color,
    modifier: Modifier = Modifier,
    link: String? = null,
    linkLabel: String? = null,
    device: SwiftlyDevice = SwiftlyDevice.current,
) {
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        Row(
            modifier.fillMaxWidth().heightIn(min = (SwiftlyRailHeaderRules.minHeight(link != null) ?: 0f).dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicText(
                title, if (link != null) Modifier.weight(1f) else Modifier,
                partText(SwiftlyRailHeaderRules.titleToken(device)).copy(color = titleColor), maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (link != null) {
                BasicText(
                    link, Modifier.semantics { contentDescription = linkLabel ?: link },
                    partText(SwiftlyRailHeaderRules.linkToken).copy(color = linkColor), maxLines = 1,
                )
            }
        }
    }
}
