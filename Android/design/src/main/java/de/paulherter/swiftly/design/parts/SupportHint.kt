// Twin of Parts/SupportHint.swift: the support hint on the home page and the row "Support Swiftly". Model-free.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.smoothRoundedShape

/** Sizes of the support hint and the support row. */
object SwiftlySupportHintMetric {
    const val heightWide = 96f
    const val heightNarrow = 146f
    /** The size under a finger (`SwiftlySupportPressStyle`). */
    const val pressed = 0.97f
    /** From this text size on the card's words need its whole width: the icons and the one-line form give way. */
    const val largeText = 1.5f
    internal val button = TypeToken(14f, TypeWeight.Semibold, 0f, 17f)
    internal val title = TypeToken(16f, TypeWeight.Semibold, 0f, 20f)
    internal val text = TypeToken(14f, TypeWeight.Regular, 0f, 19f)
    internal val rowTitle = TypeToken(17f, TypeWeight.Medium, 0f, 21f)
    internal val rowText = TypeToken(13f, TypeWeight.Regular, 0f, 16f)
}

@Composable
internal fun supportTextIsLarge(): Boolean = LocalDensity.current.fontScale >= SwiftlySupportHintMetric.largeText

/**
 * **The support hint on the home page**: Swiftly is free, supporting it is a choice, and the icons that come with it rise out of the
 * card's lower edge. The whole card opens the page, the X puts it away. A phone stacks it, a wide page lays it in one line. A part of
 * its own: [SwiftlyNoticeCard] stays the card for requests.
 */
@Composable
fun SwiftlySupportHint(
    title: String, text: String, button: String, icons: List<SwiftlyIconPicture>, closeGlyph: SwiftlyGlyphSlot, closeLabel: String,
    wide: Boolean, onOpen: () -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier,
) = SwiftlyTextScales(true) {
    val large = supportTextIsLarge()
    val line = wide && !large
    val shape = smoothRoundedShape(SwiftlyCorner.area.dp)
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    Box(modifier.fillMaxWidth()) {
        Box(
            Modifier.fillMaxWidth().graphicsLayer { alpha = if (pressed) 0.85f else 1f }.clip(shape)
                .background(SwiftlyTokens.Colors.surfaceGroup.color).border(0.5.dp, SwiftlyTokens.Colors.borderHairline.color, shape)
                .clearAndSetSemantics {
                    contentDescription = "$title. $text"
                    role = Role.Button
                    onClick(label = button) { onOpen(); true }
                }
                .clickable(touch, indication = null, onClick = onOpen),
        ) {
            if (line) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = SwiftlySupportHintMetric.heightWide.dp).padding(start = 6.dp, end = (14 + 36 + 20).dp),
                    horizontalArrangement = Arrangement.spacedBy(20.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    SwiftlyIconFan(icons, SwiftlyIconFanPlace.Edge, wide = true)
                    HintWords(title, text, Modifier.weight(1f))
                    HintButton(button, height = 36f, side = 16f, corner = 12f)
                }
            } else {
                if (!large) SwiftlyIconFan(icons, SwiftlyIconFanPlace.Edge, Modifier.align(Alignment.BottomEnd))
                Column(
                    Modifier.fillMaxWidth().heightIn(min = SwiftlySupportHintMetric.heightNarrow.dp).padding(horizontal = 18.dp, vertical = 16.dp),
                    verticalArrangement = Arrangement.SpaceBetween,
                ) {
                    HintWords(title, text, Modifier.padding(end = 26.dp, bottom = 12.dp))
                    HintButton(button, height = 40f, side = 18f, corner = 14f)
                }
            }
        }
        // 44 points under a finger; in the wide card the X stands on the line's middle.
        Box(
            Modifier.align(Alignment.TopEnd).padding(top = if (line) 26.dp else 4.dp, end = if (line) 10.dp else 4.dp).size(44.dp)
                .semantics { contentDescription = closeLabel }
                .swiftlyPressable(remember { MutableInteractionSource() }, SwiftlySupportHintMetric.pressed, onClick = onClose),
            contentAlignment = Alignment.Center,
        ) { DrawGlyph(closeGlyph, 14.dp, SwiftlyTokens.Colors.textTertiary.color) }
    }
}

@Composable
private fun HintWords(title: String, text: String, modifier: Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        LookText(title, SwiftlySupportHintMetric.title, SwiftlyTokens.Colors.textPrimary.color)
        LookText(text, SwiftlySupportHintMetric.text, SwiftlyTokens.Colors.textSecondary.color, extraLine = 1.5f)
    }
}

@Composable
private fun HintButton(label: String, height: Float, side: Float, corner: Float) {
    Box(
        Modifier.heightIn(min = height.dp).background(SwiftlyTokens.Colors.baseWhite.color.copy(alpha = 0.11f), smoothRoundedShape(corner.dp))
            .padding(horizontal = side.dp),
        contentAlignment = Alignment.Center,
    ) { LookText(label, SwiftlySupportHintMetric.button, SwiftlyTokens.Colors.textPrimary.color, maxLines = 1) }
}

/** **The row "Support Swiftly"** in a profile or a list: the centred fan, two lines, the way on. The caller gives the card around it and the tap. */
@Composable
fun SwiftlySupportRow(title: String, text: String, icons: List<SwiftlyIconPicture>, chevron: SwiftlyGlyphSlot, chevronSize: Float, modifier: Modifier = Modifier) =
    SwiftlyTextScales(true) {
        val measurer = rememberTextMeasurer()
        val titleStyle = partText(SwiftlySupportHintMetric.rowTitle)
        val textStyle = partText(SwiftlySupportHintMetric.rowText)
        val large = supportTextIsLarge()
        BoxWithConstraints(
            modifier.fillMaxWidth().heightIn(min = 76.dp).padding(start = 4.dp, end = 20.dp, top = 12.dp, bottom = 12.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            val words = with(LocalDensity.current) {
                maxOf(measurer.measure(title, titleStyle, maxLines = 1, softWrap = false).size.width,
                      measurer.measure(text, textStyle, maxLines = 1, softWrap = false).size.width).toDp() + 1.dp
            }
            val room = maxWidth - chevronSize.dp - 10.dp
            val fan = SwiftlyIconFanMetric.room(SwiftlyIconFanPlace.Centred, false).width.dp
            // In a narrow column the icons give way before a word breaks.
            val withFan = !large && fan + 10.dp + words <= room
            val lines = if (withFan || words + 16.dp <= room) 1 else 3
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                if (withFan) SwiftlyIconFan(icons, SwiftlyIconFanPlace.Centred)
                Column(Modifier.weight(1f).padding(start = if (withFan) 0.dp else 16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    LookText(title, SwiftlySupportHintMetric.rowTitle, SwiftlyTokens.Colors.textPrimary.color, maxLines = lines)
                    LookText(text, SwiftlySupportHintMetric.rowText, SwiftlyTokens.Colors.textTertiary.color, maxLines = lines)
                }
                Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(chevron, chevronSize.dp, SwiftlyTokens.Colors.textPrimary.color) }
            }
        }
    }
