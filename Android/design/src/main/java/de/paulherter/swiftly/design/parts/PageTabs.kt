// Twin of Parts/PageTabs.swift: tab row with a white line under the open entry; the line glides to the tapped tab. Model-free:
// ready labels, an optional chevron slot after the first label, the selected index.
//
// iOS -> Android: `ViewThatFits` is [SwiftlyViewThatFits] (the gap gives way before a word does, then the row scrolls);
// `matchedGeometryEffect` is one line whose offset and width are animated with `Role.Standard`. The 15 pt touch reach above the
// label comes from Compose's minimum touch target. The pointer's hover works with a mouse.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.unit.Dp
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateToneAsState
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.rememberGlidingMark

object SwiftlyPageTabsRules {
    val lineHeight = SwiftlyPartsTheme.tabLine
    /** Gaps tried in order; on a narrow screen the gap gives way, never the words. */
    val gaps = listOf(SwiftlyTokens.Spacing.pageWide, SwiftlyPartsTheme.tabGapMiddle, SwiftlyTokens.Spacing.railTitle)
    fun tabLabelColor(active: Boolean, hovered: Boolean = false): ColorToken =
        if (active) SwiftlyTokens.Colors.textPrimary else if (hovered) SwiftlyTokens.Colors.textSecondary else SwiftlyTokens.Colors.textTertiary
    /** Height of one tab's touch target: label line, space under it, and the reach above it. */
    val hitHeight: Float get() = SwiftlyTokens.TypeScale.labelButton.lineHeight + SwiftlyPartsTheme.tabBottom + SwiftlyPartsTheme.tabTouchReach
    fun isTappable(index: Int, hidden: Set<Int>): Boolean = index !in hidden
}

/**
 * @param chevronShown / chevronReserved the chevron's width stays reserved while it is not shown, so tabs after it do not move
 *   when it arrives.
 * @param hidden tabs that may still arrive. They keep width and gap from frame 1, drawn invisible and not tappable.
 * @param firstHint spoken hint of the first tab while its chevron is shown.
 */
@Composable
fun SwiftlyPageTabs(
    items: List<String>,
    selected: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    chevron: (@Composable () -> Unit)? = null,
    chevronShown: Boolean = false,
    chevronReserved: Boolean = false,
    chevronOpen: Boolean = false,
    hidden: Set<Int> = emptySet(),
    firstHint: String? = null,
    onReselect: ((Int) -> Unit)? = null,
) {
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        val hairline = SwiftlyTokens.Colors.borderHairline.color
        val hair = SwiftlyPartsTheme.tabHairline
        @Composable
        fun row(gap: Float, scroll: Boolean) = SwiftlyPageTabsRow(
            items, selected, onSelect, gap, scroll, chevron, chevronShown, chevronReserved, chevronOpen, hidden, firstHint, onReselect,
        )
        SwiftlyViewThatFits(
            modifier.fillMaxWidth().drawBehind {
                drawRect(hairline, Offset(0f, size.height - hair.dp.toPx()), Size(size.width, hair.dp.toPx()))
            },
            { row(SwiftlyPageTabsRules.gaps[0], false) },
            { row(SwiftlyPageTabsRules.gaps[1], false) },
            { row(SwiftlyPageTabsRules.gaps[2], false) },
            // Last stage: even the tightest gap does not fit (a capped long season name plus "Extras" in a narrow window):
            // the row scrolls sideways, no word is cut or pushed out of reach.
            { row(SwiftlyPageTabsRules.gaps[2], true) },
        )
    }
}

@Composable
private fun SwiftlyPageTabsRow(
    items: List<String>, selected: Int, onSelect: (Int) -> Unit, gap: Float, scroll: Boolean,
    chevron: (@Composable () -> Unit)?, chevronShown: Boolean, chevronReserved: Boolean, chevronOpen: Boolean,
    hidden: Set<Int>, firstHint: String?, onReselect: ((Int) -> Unit)?,
) {
    val density = LocalDensity.current
    val reduce = LocalReduceMotion.current
    val bounds = remember { mutableStateMapOf<Int, Pair<Float, Float>>() }
    val current = bounds[selected]
    val mark = rememberGlidingMark(selected, current, SwiftlyMotion.Role.Standard)
    val line = SwiftlyTokens.Colors.textPrimary.color
    Box(if (scroll) Modifier.horizontalScroll(rememberScrollState()) else Modifier) {
        Row(horizontalArrangement = Arrangement.spacedBy(gap.dp), verticalAlignment = Alignment.Bottom) {
            items.forEachIndexed { index, label ->
                val active = index == selected
                val tappable = SwiftlyPageTabsRules.isTappable(index, hidden)
                val source = remember { MutableInteractionSource() }
                val hovered by source.collectIsHoveredAsState()
                // The word turns white together with the line that glides under it; a pointer's hover is quicker (PageTabs.swift).
                var wasActive by remember { mutableStateOf(active) }
                val turned = wasActive != active
                LaunchedEffect(active) { wasActive = active }
                val color by animateToneAsState(
                    SwiftlyPageTabsRules.tabLabelColor(active, hovered).color,
                    motion(if (turned || active) SwiftlyMotion.Role.Standard else SwiftlyMotion.Role.Quick), label = "tabLabel",
                )
                Row(
                    Modifier
                        .onGloballyPositioned { bounds[index] = it.positionInParent().x to it.size.width.toFloat() }
                        .alpha(if (tappable) 1f else 0f)
                        .then(if (tappable) Modifier.swiftlyPressable(source, SwiftlyTokens.State.pressedMini, role = Role.Tab) {
                            if (index == selected) onReselect?.invoke(index) else onSelect(index)
                        } else Modifier.clearAndSetSemantics { })
                        .semantics { this.selected = active; if (index == 0 && chevronShown && firstHint != null) stateDescription = firstHint }
                        .padding(bottom = SwiftlyPartsTheme.tabBottom.dp),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.tabChevronGap.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    // The first label (a server's season name) is capped and ends in "…"; the other words keep their width.
                    // Every word keeps its own width from the first frame; one weight, so switching shifts nothing.
                    BasicText(
                        label,
                        if (index == 0) Modifier.widthIn(max = SwiftlyTokens.Size.tabFirstLabelMax.dp) else Modifier,
                        partText(SwiftlyTokens.TypeScale.labelButton).copy(color = color), maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis,
                    )
                    if (index == 0 && chevron != null && (chevronShown || chevronReserved)) {
                        val turn by animateFloatAsState(if (chevronOpen) 180f else 0f, motion(SwiftlyMotion.Role.Standard), label = "tabChevron")
                        val shown by animateFloatAsState(if (chevronShown) 1f else 0f, if (reduce) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Quick), label = "tabChevronShown")
                        CompositionLocalProvider(LocalContentColor provides color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelIndex)) {
                            Box(Modifier.rotate(turn).alpha(shown).then(if (chevronShown) Modifier else Modifier.clearAndSetSemantics { })) { chevron() }
                        }
                    }
                }
            }
            // iOS ends the HStack with `Spacer(minLength: 0)` (PageTabs.swift:120), which costs one more gap in the width
            // `ViewThatFits` measures: on a phone the 28 gap does not fit and the tabs sit 18 apart (runde9 cell 5). The empty
            // trailing child adds that same gap here.
            Spacer(Modifier.width(Dp.Zero))
        }
        // The white line under the open entry glides to the tapped tab.
        if (current != null) {
            val (lineX, lineW) = mark.now(current)
            Box(
                Modifier.align(Alignment.BottomStart)
                    .offset { androidx.compose.ui.unit.IntOffset(lineX.toInt(), 0) }
                    .width(with(density) { lineW.toDp() }).height(SwiftlyPageTabsRules.lineHeight.dp).background(line),
            )
        }
    }
}
