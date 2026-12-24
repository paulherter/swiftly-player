// Twin of Parts/PlayerSheetStrip.swift: the pieces of the player sheet that hold a strip of tiles (Folgen, Kapitel) and the header that
// goes with it: the bar, the tabs, the drop, the tile and the strip. Nothing here knows what a tile means: the host gives the picture,
// the words and the progress.
//
// iOS -> Android: `matchedGeometryEffect` (the lit tab that glides) becomes a lit capsule that animates its x and width to the chosen
// item (`SwiftlyPlayerSegmentStrip`, shared with the sheet's segment groups in PlayerSheetContent.kt). The strip is a `LazyRow`; the
// running tile is brought to the centre on appear. A `LazyRow` clips to its bounds (`scrollClipDisabled` has no twin), so the host
// gives the strip the room it needs. Icons come from the menu look (`LocalSwiftlyMenuLook`).
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/** One tab of the sheet's header (the id comes back on a tap, the label is already in the right language). */
class SwiftlyPlayerSheetTab(val id: String, val label: String)

/**
 * The header row of a sheet that draws its own (Folgen): its pieces on the left, the right end free for the menu's X, which stays on
 * the player's X (`SwiftlyPlayerFullMenu`).
 */
@Composable
fun SwiftlyPlayerSheetBar(modifier: Modifier = Modifier, leading: @Composable RowScope.() -> Unit) {
    Row(
        modifier.fillMaxWidth().height(SwiftlyTokens.Size.playerGlass.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        leading()
        Spacer(Modifier.weight(1f))
        Spacer(Modifier.width(SwiftlyTokens.Size.playerGlass.dp))
    }
}

/**
 * A strip of single choices as wide as its words: a quiet track, the chosen one lit and gliding. [pickAlways] false: choosing the
 * chosen one does nothing (the tabs); [onWidth] reports the width the strip needs, so a group can be packed by it.
 */
@Composable
internal fun SwiftlyPlayerSegmentStrip(
    items: List<SwiftlyMenuCapsule>,
    selected: String?,
    pick: (String) -> Unit,
    modifier: Modifier = Modifier,
    pickAlways: Boolean = false,
    textPad: Float = tabPad,
    onWidth: ((Float) -> Unit)? = null,
) {
    val density = LocalDensity.current
    val capsule = RoundedCornerShape(percent = 50)
    val inner = SwiftlyPending.playerSegmentHeight - 2 * stripInset
    // Where each item stands in the row (x and width in px): the lit capsule glides between them.
    val bounds = remember { mutableStateMapOf<String, Pair<Int, Int>>() }
    val target = selected?.let { bounds[it] }
    val litX = remember { Animatable(0f) }
    val litW = remember { Animatable(0f) }
    var placed by remember { mutableStateOf(false) }
    val spec: AnimationSpec<Float> = motion(SwiftlyMotion.Role.Select)
    LaunchedEffect(target) {
        if (target == null) { placed = false; return@LaunchedEffect }
        if (!placed) {
            litX.snapTo(target.first.toFloat()); litW.snapTo(target.second.toFloat()); placed = true
        } else {
            launch { litX.animateTo(target.first.toFloat(), spec) }
            launch { litW.animateTo(target.second.toFloat(), spec) }
        }
    }
    Box(
        modifier
            .wrapContentWidth(Alignment.Start, unbounded = true)
            .onSizeChanged { onWidth?.invoke(with(density) { it.width.toDp().value }) }
            .height(SwiftlyPending.playerSegmentHeight.dp)
            .background(SwiftlyPending.playerSheetFillQuiet.color, capsule)
            .padding(stripInset.dp),
    ) {
        if (placed && target != null) {
            Box(
                Modifier
                    .offset { IntOffset(litX.value.roundToInt(), 0) }
                    .size(with(density) { litW.value.toDp() }, inner.dp)
                    .background(SwiftlyPending.playerSheetFillSelected.color, capsule),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(stripGap.dp)) {
            for (item in items) {
                val on = item.id == selected
                Box(
                    Modifier
                        .onPlaced { bounds[item.id] = it.positionInParent().x.roundToInt() to it.size.width }
                        .height(inner.dp)
                        .pressTap(PressKind.Standard, label = item.label) { if (pickAlways || !on) pick(item.id) }
                        .semantics { this.selected = on }
                        .padding(horizontal = textPad.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        item.label,
                        style = partFont(SwiftlyPending.playerSheetSegmentText)
                            .copy(color = if (on) SwiftlyTokens.Colors.textPrimary.color else SwiftlyPending.playerSheetSegmentInk.color),
                        maxLines = 1, softWrap = false,
                    )
                }
            }
        }
    }
}

private const val stripInset = 2f // PlayerSheetStrip.swift:60 (`.padding(2)`)
private const val stripGap = 2f // PlayerSheetStrip.swift:43 (`HStack(spacing: 2)`)
private const val tabPad = 12f // PlayerSheetStrip.swift:49 (`.padding(.horizontal, 12)`)

/** Two or more tabs as one segment strip as wide as its words: quiet track, the chosen one lit and gliding. */
@Composable
fun SwiftlyPlayerSheetTabs(tabs: List<SwiftlyPlayerSheetTab>, selected: String, pick: (String) -> Unit, modifier: Modifier = Modifier) {
    val items = remember(tabs) { tabs.map { SwiftlyMenuCapsule(it.id, it.label) } }
    SwiftlyPlayerSegmentStrip(items, selected, pick, modifier)
}

/** A word with a chevron down in a quiet capsule, 32 high ("Staffel 1 ⌄"). It opens a list of its own. */
@Composable
fun SwiftlyPlayerSheetDrop(label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val look = LocalSwiftlyMenuLook.current
    val ink = SwiftlyTokens.Colors.textPrimary.color
    Row(
        modifier
            .height(SwiftlyPending.playerSegmentHeight.dp)
            .pressTap(PressKind.Standard, label = label, onClick = onClick)
            .background(SwiftlyPending.playerSheetFillQuiet.color, RoundedCornerShape(percent = 50))
            .padding(start = SwiftlyTokens.Spacing.md.dp, end = SwiftlyTokens.Size.playerStripTrail.dp), // PlayerSheetStrip.swift:90
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicText(label, style = partFont(SwiftlyPending.playerSheetSegmentText).copy(color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Box(Modifier.size(chevronBox.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
            DrawGlyph(look.icon("chevron.down", chevronBox), chevronGlyph.dp, ink)
        }
    }
}

private const val chevronBox = 16f // PlayerSheetStrip.swift:88 (`look.icon("chevron.down", 16)`)
private const val chevronGlyph = 13f // PlayerSheetStrip.swift:88 (`.font(.system(size: 13, weight: .bold))`)

/**
 * One tile of the strip: a 16:9 still with rounded corners, an optional progress line at its foot, the running one with a white ring
 * and a "Läuft" mark ([nowLabel]), then the name and a quiet second line. [still] draws the picture into the tile's box.
 */
@Composable
fun SwiftlyPlayerSheetTile(
    title: String,
    meta: String?,
    progress: Double?,
    now: Boolean,
    nowLabel: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    still: @Composable () -> Unit,
) {
    val shape = smoothRoundedShape(SwiftlyPending.playerTileRadius.dp)
    Column(
        modifier
            .width(SwiftlyPending.playerTileWidth.dp)
            .pressTap(PressKind.Standard, onClick = onClick)
            .semantics { selected = now },
    ) {
        Box(
            Modifier
                .size(SwiftlyPending.playerTileWidth.dp, SwiftlyPending.playerTileHeight.dp)
                .clip(shape)
                .background(SwiftlyPending.playerTileGround.color),
        ) {
            still()
            if (progress != null && progress > 0) {
                Box(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = tileInset.dp, vertical = tileInset.dp)
                        .fillMaxWidth().height(tileLine.dp)
                        .clip(RoundedCornerShape(percent = 50))
                        .background(SwiftlyPending.playerTileTrack.color),
                ) {
                    Box(
                        Modifier
                            .fillMaxWidth(progress.toFloat().coerceIn(0f, 1f)).fillMaxHeight()
                            .background(SwiftlyPending.playerTileWhite.color),
                    )
                }
            }
            if (now) {
                Box(
                    Modifier
                        .align(Alignment.TopStart)
                        .padding(tileInset.dp)
                        .height(nowHeight.dp)
                        .background(SwiftlyPending.playerTileWhite.color, RoundedCornerShape(percent = 50))
                        .padding(horizontal = tileInset.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(nowLabel, style = partFont(SwiftlyPending.playerTileNow).copy(color = SwiftlyPending.playerTileNowInk.color), maxLines = 1)
                }
                Box(Modifier.matchParentSize().border(ringWidth.dp, SwiftlyPending.playerTileWhite.color, shape))
            }
        }
        BasicText(
            title, Modifier.padding(top = tileInset.dp),
            style = partFont(SwiftlyPending.playerTileName).copy(color = SwiftlyTokens.Colors.textPrimary.color),
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        if (!meta.isNullOrEmpty()) {
            BasicText(
                meta, style = partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetCaption.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private const val tileInset = 8f // PlayerSheetStrip.swift:120 (progress, mark and name offsets)
private const val tileLine = 3f // PlayerSheetStrip.swift:159
private const val nowHeight = 16f // PlayerSheetStrip.swift:127
private const val ringWidth = 2f // PlayerSheetStrip.swift:131

/**
 * The strip: tiles side by side, 12 apart, scrolling sideways. [focusIndex] (the running tile) is brought to the centre when the strip
 * appears.
 */
@Composable
fun SwiftlyPlayerSheetStrip(modifier: Modifier = Modifier, focusIndex: Int? = null, content: LazyListScope.() -> Unit) {
    val state = rememberLazyListState()
    LaunchedEffect(focusIndex) {
        val index = focusIndex ?: return@LaunchedEffect
        state.scrollToItem(index)
        val view = state.layoutInfo.viewportSize.width
        val item = state.layoutInfo.visibleItemsInfo.firstOrNull { it.index == index }?.size ?: return@LaunchedEffect
        state.scrollToItem(index, -((view - item) / 2))
    }
    LazyRow(modifier, state = state, horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerTileGap.dp), content = content)
}
