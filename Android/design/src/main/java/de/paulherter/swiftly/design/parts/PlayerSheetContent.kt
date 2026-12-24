// Twin of Parts/PlayerSheetContent.swift: what the player sheet draws inside: the header with its title and round close button, the
// columns of "Untertitel & Ton", and the segment groups of "Einstellungen". Rows are 44, segments 32, every colour a white on the
// glass. The data comes as [SwiftlySheetLayout] from the host; nothing here knows what a row means.
//
// iOS -> Android: the layouts reach the menu levels through [LocalSwiftlySheetLayoutView] (MenuRows.kt); `SwiftlyPlayerFullMenu`
// provides [SwiftlyPlayerSheetLayoutView] there. `ViewThatFits` becomes a width check (`BoxWithConstraints`) with the same three
// candidates (side by side, two per line, one per line). A column's list does not snap to whole rows while scrolling (`viewAligned`
// has no twin in a plain scroll column); the list is still cut to a whole number of rows and fades at its foot. `matchedGeometryEffect`
// of the lit segment lives in `SwiftlyPlayerSegmentStrip` (PlayerSheetStrip.kt). Icons come from the menu look.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlin.math.floor
import kotlin.math.max

// MARK: - Header

private class HeaderState(val key: String, val title: String?, val level: String?) {
    override fun equals(other: Any?): Boolean = other is HeaderState && other.key == key && other.title == title && other.level == level
    override fun hashCode(): Int = (key.hashCode() * 31 + (title?.hashCode() ?: 0)) * 31 + (level?.hashCode() ?: 0)
}

/**
 * Title on the left; on a pushed level a round back arrow (40, glass) before the level's title. The right end stays free for the X,
 * which `SwiftlyPlayerFullMenu` keeps on the player's X. A new level cross-fades the header ([levelKey] is the level's id).
 */
@Composable
internal fun SwiftlyPlayerSheetHeader(title: String?, level: String?, levelKey: String, back: () -> Unit, modifier: Modifier = Modifier,
                                      /** The remote: the level's title without the back circle (Back goes back). */ remote: Boolean = false) {
    val look = LocalSwiftlyMenuLook.current
    val icon = rememberLookIcon()
    val ink = SwiftlyTokens.Colors.textPrimary.color
    SwiftlyCrossfade(HeaderState(levelKey, title, level), modifier.fillMaxWidth(), label = "sheetHeader", curve = SwiftlyMenuMotion.level()) { state ->
        Row(
            Modifier.fillMaxWidth().height(SwiftlyTokens.Size.playerGlass.dp),
            horizontalArrangement = Arrangement.spacedBy((SwiftlyPending.playerControlGap + 4).dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            val style = partFont(if (remote) RemoteSheet.title else SwiftlyPending.playerSheetTitle).copy(color = ink)
            if (state.level != null) {
                if (!remote) SwiftlyPlayerCircle(symbol = "chevron.left", label = look.backLabel, icon = icon, onClick = back)
                BasicText(state.level, Modifier.weight(1f, fill = false), style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            } else if (state.title != null) {
                BasicText(state.title, Modifier.weight(1f, fill = false), style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.weight(1f))
            // The X's place.
            Spacer(Modifier.width(SwiftlyTokens.Size.playerGlass.dp))
        }
    }
}

/** The round close button of the full-screen menu: the player's one X (`SwiftlyCloseButton`), so it looks and sits like the X that closes the player. */
@Composable
fun SwiftlyPlayerSheetClose(label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    SwiftlyCloseButton(label, rememberLookIcon(), onClick, modifier)
}

// MARK: - Rows

@Composable
private fun SheetCaption(text: String, modifier: Modifier = Modifier) {
    BasicText(
        text, modifier.fillMaxWidth().padding(bottom = captionGap.dp).height(captionHeight.dp),
        style = partFont(SwiftlyPending.playerSheetLabel).copy(color = SwiftlyPending.playerSheetCaption.color), maxLines = 1,
    )
}

private const val captionHeight = 16f // PlayerSheetContent.swift:56
private const val captionGap = 4f // PlayerSheetContent.swift:57

/** Rows that get a hairline under them (a hint does not). */
private val SwiftlyMenuRowSpec.isSheetLine: Boolean
    get() = this is SwiftlyMenuRowSpec.Check || this is SwiftlyMenuRowSpec.Value || this is SwiftlyMenuRowSpec.Action

/** One 44 high row with a hairline under it: a check slot on the left (checks) or a dim value and chevron on the right. */
@Composable
private fun SheetRow(row: SwiftlyMenuRowSpec, last: Boolean, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier = Modifier) {
    val look = LocalSwiftlyMenuLook.current
    val ink = SwiftlyTokens.Colors.textPrimary.color
    val dim = SwiftlyPending.playerSheetDim.color
    val separator = SwiftlyTokens.Colors.colorSeparator.color
    val rowHeight = SwiftlyPending.playerSheetRow
    val line = if (!last && row.isSheetLine) {
        Modifier.drawBehind { drawRect(separator, Offset(0f, size.height - SwiftlyTokens.Size.edgeLine.dp.toPx()), Size(size.width, SwiftlyTokens.Size.edgeLine.dp.toPx())) }
    } else Modifier
    Box(modifier.fillMaxWidth().then(line)) {
        when (row) {
            is SwiftlyMenuRowSpec.Check -> Row(
                Modifier.fillMaxWidth().height(rowHeight.dp)
                    .pressTap(PressKind.Standard, enabled = row.enabled) { act(SwiftlyMenuAction.Select(row.id)) }
                    .semantics { selected = row.selected },
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.width(SwiftlyPending.playerSheetCheckColumn.dp).alpha(if (row.selected) 1f else 0f).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                    DrawGlyph(look.icon("checkmark", glyphBox), checkGlyph.dp, ink)
                }
                BasicText(
                    row.label, Modifier.weight(1f),
                    style = partFont(if (row.selected) SwiftlyPending.playerSheetRowTextOn else SwiftlyPending.playerSheetRowText).copy(color = ink),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            is SwiftlyMenuRowSpec.Value -> Row(
                Modifier.fillMaxWidth().height(rowHeight.dp)
                    .pressTap(PressKind.Standard, enabled = row.enabled) { act(SwiftlyMenuAction.Select(row.id)) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // The label has the room first; the value gives way.
                BasicText(row.label, style = partFont(SwiftlyPending.playerSheetRowText).copy(color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.width(SwiftlyPending.playerControlGap.dp))
                Spacer(Modifier.weight(1f))
                if (!row.value.isNullOrEmpty()) {
                    BasicText(row.value, style = partFont(SwiftlyPending.playerSheetRowText).copy(color = dim), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.width(SwiftlyTokens.Spacing.xs.dp)) // PlayerSheetContent.swift:94
                }
                Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(look.icon("chevron.right", glyphBox), chevronGlyph.dp, dim) }
            }
            is SwiftlyMenuRowSpec.Action -> Row(
                Modifier.fillMaxWidth().height(rowHeight.dp)
                    .pressTap(PressKind.Standard) { act(SwiftlyMenuAction.Select(row.id)) },
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                if (row.symbol != null) {
                    Box(Modifier.width(SwiftlyPending.playerSheetCheckColumn.dp), contentAlignment = Alignment.Center) {
                        DrawGlyph(look.icon(row.symbol, glyphBox), actionGlyph.dp, dim)
                    }
                }
                BasicText(
                    row.label, Modifier.weight(1f),
                    style = partFont(SwiftlyPending.playerSheetRowText)
                        .copy(color = if (row.destructive) SwiftlyTokens.Colors.stateWarning.color else ink),
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(look.icon("chevron.right", glyphBox), chevronGlyph.dp, dim) }
            }
            // Sits in a list like a row (Spuren werden geladen …): a row's height, so it never sticks to a line.
            is SwiftlyMenuRowSpec.Hint -> Box(Modifier.fillMaxWidth().heightIn(min = rowHeight.dp), contentAlignment = Alignment.CenterStart) {
                BasicText(row.text, style = partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetCaption.color))
            }
            else -> Unit
        }
    }
}

private const val glyphBox = 16f // PlayerSheetContent.swift:70 (`look.icon(..., 16)`)
private const val checkGlyph = 14f // PlayerSheetContent.swift:71 (`.font(.system(size: 14, weight: .bold))`)
private const val chevronGlyph = 13f // PlayerSheetContent.swift:95 (`.font(.system(size: 13, weight: .semibold))`)
private const val actionGlyph = 15f // PlayerSheetContent.swift:107 (`.font(.system(size: 15, weight: .medium))`)

// MARK: - The layouts

/** The icons and rows the sheet draws are the menu's; this is the part the menu levels call for a layout (`LocalSwiftlySheetLayoutView`). */
val SwiftlyPlayerSheetLayoutView: @Composable (SwiftlySheetLayout, Float, (SwiftlyMenuAction) -> Unit) -> Unit =
    { layout, height, act -> SwiftlySheetLayoutView(layout, height, act) }

/** The level of the sheet as columns or as segment groups. [height] is what the sheet leaves for it; a long column scrolls on its own. */
@Composable
fun SwiftlySheetLayoutView(layout: SwiftlySheetLayout, height: Float, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier = Modifier) {
    val bottomInset = LocalSwiftlyMenuBottomInset.current
    when (layout) {
        is SwiftlySheetLayout.Columns -> SheetColumns(layout.columns, height, bottomInset, act, modifier)
        is SwiftlySheetLayout.Groups -> SheetGroups(layout, height, bottomInset, act, modifier)
    }
}

@Composable
private fun SheetColumns(columns: List<SwiftlySheetColumn>, height: Float, bottomInset: Float, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier) {
    val gap = SwiftlyPending.playerSheetColumnGap
    val min = SwiftlyPending.playerMenuColumnMin
    // Side by side where each column keeps its minimum width (landscape, pad); otherwise two per line (Ton left, Untertitel right),
    // all under each other only when even two do not fit (`ViewThatFits`).
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val width = maxWidth.value
        val side = columns.size * min + max(0, columns.size - 1) * gap
        val two = 2 * min + gap
        when {
            width >= side -> Row(Modifier.fillMaxWidth().height(height.dp), horizontalArrangement = Arrangement.spacedBy(gap.dp)) {
                // Each column is a list of its own: the caption stays, the rows scroll between it and the fixed rows, and the column is
                // never wider than `playerMenuColumnWidth`.
                for (column in columns) key(column.id) {
                    SheetColumn(
                        column, height, bottomInset, act,
                        Modifier.weight(1f, fill = false).widthIn(min = min.dp, max = SwiftlyPending.playerMenuColumnWidth.dp),
                    )
                }
            }
            width >= two -> SheetColumnStack(columns, 2, height, bottomInset, act)
            else -> SheetColumnStack(columns, 1, height, bottomInset, act)
        }
    }
}

/**
 * One column of the side-by-side layout: the caption, the list that scrolls on its own, the rows that stay put. The list is only as
 * tall as its rows, so the fixed rows follow the last row; a longer list stops after a whole number of rows and scrolls.
 */
@Composable
private fun SheetColumn(column: SwiftlySheetColumn, height: Float, bottomInset: Float, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier) {
    val density = LocalDensity.current
    var captionPx by remember { mutableIntStateOf(-1) }
    var fixedPx by remember { mutableIntStateOf(0) }
    var naturalPx by remember { mutableIntStateOf(-1) }
    val scroll = rememberScrollState()
    val atEnd by remember { derivedStateOf { scroll.value >= scroll.maxValue - 1 } }
    fun points(px: Int): Float = with(density) { px.toDp().value }
    val hasFixed = column.fixedRows.isNotEmpty()
    val inset = if (hasFixed) 0f else bottomInset
    // What the sheet leaves for the list: the height minus the caption and the fixed rows.
    val space: Float? = if (captionPx < 0) null else height - points(captionPx) - (if (hasFixed) points(fixedPx) else 0f)
    val natural: Float? = if (naturalPx < 0) null else points(naturalPx)
    val fits: Boolean? = if (space != null && natural != null) natural + inset <= space + 0.5f else null
    // The list's height: its rows when they fit, else the largest whole number of rows that fits (null until measured).
    val room: Float? = if (space == null || natural == null || column.rows.isEmpty()) null else if (natural + inset <= space + 0.5f) natural + inset else {
        val pitch = natural / column.rows.size
        max(1f, floor(max(space, pitch) / pitch)) * pitch
    }
    val fade = room != null && !atEnd && fits == false
    val separator = SwiftlyTokens.Colors.colorSeparator.color
    Column(modifier) {
        SheetCaption(column.title, Modifier.onSizeChanged { captionPx = it.height })
        Column(
            (if (room != null) Modifier.height(room.dp) else Modifier)
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    if (fade) {
                        val h = fadeHeight.dp.toPx()
                        drawRect(
                            Brush.verticalGradient(listOf(SwiftlyTokens.Colors.baseBlack.color, Color.Transparent), startY = size.height - h, endY = size.height),
                            topLeft = Offset(0f, size.height - h), size = Size(size.width, h), blendMode = BlendMode.DstIn,
                        )
                    }
                }
                .verticalScroll(scroll),
        ) {
            Column(Modifier.onSizeChanged { naturalPx = it.height }) {
                column.rows.forEachIndexed { index, row -> SheetRow(row, last = index == column.rows.size - 1, act) }
            }
            if (inset > 0f) Spacer(Modifier.height(inset.dp))
        }
        if (hasFixed) {
            Column(Modifier.onSizeChanged { fixedPx = it.height }.padding(bottom = bottomInset.dp)) {
                Box(Modifier.fillMaxWidth().height(SwiftlyTokens.Size.edgeLine.dp).background(separator))
                column.fixedRows.forEachIndexed { index, row -> SheetRow(row, last = index == column.fixedRows.size - 1, act) }
            }
        }
    }
}

private const val fadeHeight = 14f // PlayerSheetContent.swift:`LinearGradient ... .frame(height: 14)`

/** The columns in lines of [perRow], one scroll for all; a line's lone last column takes the whole width. */
@Composable
private fun SheetColumnStack(columns: List<SwiftlySheetColumn>, perRow: Int, height: Float, bottomInset: Float, act: (SwiftlyMenuAction) -> Unit) {
    val lines = columns.chunked(perRow)
    val separator = SwiftlyTokens.Colors.colorSeparator.color
    Column(Modifier.fillMaxWidth().height(height.dp).verticalScroll(rememberScrollState())) {
        Column(Modifier.padding(bottom = bottomInset.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyPending.playerSheetGroupGap.dp)) {
            for (line in lines) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerSheetColumnGap.dp)) {
                    for (column in line) {
                        Column(Modifier.weight(1f)) {
                            SheetCaption(column.title)
                            column.rows.forEachIndexed { index, row -> SheetRow(row, last = index == column.rows.size - 1, act) }
                            if (column.fixedRows.isNotEmpty()) {
                                Box(Modifier.fillMaxWidth().height(SwiftlyTokens.Size.edgeLine.dp).background(separator))
                                column.fixedRows.forEachIndexed { index, row -> SheetRow(row, last = index == column.fixedRows.size - 1, act) }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SheetGroups(layout: SwiftlySheetLayout.Groups, height: Float, bottomInset: Float, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier) {
    val density = LocalDensity.current
    val icon = rememberLookIcon()
    val colWidth = SwiftlyPending.playerMenuColumnWidth
    val colGap = SwiftlyPending.playerSheetColumnGap
    // The width each group's segment needs so no label truncates; a group grows past one column up to two for it.
    val needs = remember { mutableStateMapOf<String, Float>() }
    // The width the groups have; lines are packed by what their segments need.
    var available by remember { mutableFloatStateOf(2 * colWidth + colGap) }
    fun groupWidth(group: SwiftlySheetGroup): Float {
        val need = needs[group.id] ?: 0f
        return if (need == 0f) colWidth else if (group.hint == null) need else max(need, colWidth)
    }
    // Every group and the rows beneath are at most a column wide: two groups side by side where they fit, one under the other otherwise.
    Column(
        modifier.fillMaxWidth().height(height.dp)
            .onSizeChanged { available = with(density) { it.width.toDp().value } }
            .verticalScroll(rememberScrollState())
            .padding(bottom = bottomInset.dp),
        verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), // PlayerSheetContent.swift:`VStack(alignment: .leading, spacing: 4)`
    ) {
        val (lines, slots) = packGroups(layout.groups, ::groupWidth, available, colGap)
        Column(verticalArrangement = Arrangement.spacedBy(SwiftlyPending.playerSheetGroupGap.dp)) {
            for (line in lines) {
                Row(horizontalArrangement = Arrangement.spacedBy(colGap.dp)) {
                    line.forEachIndexed { slot, group ->
                        key(group.id) {
                            Column(Modifier.width(slots[slot].dp)) {
                                SheetCaption(group.title)
                                SwiftlyPlayerSegmentStrip(
                                    group.items.map { SwiftlyMenuCapsule(it.id, it.label) }, group.selected,
                                    pick = { act(SwiftlyMenuAction.Capsule(group.id, it)) },
                                    pickAlways = true, textPad = SwiftlyPending.playerSheetSegmentPad,
                                    onWidth = { needs[group.id] = it },
                                )
                                if (group.hint != null) {
                                    BasicText(
                                        group.hint, Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.sm.dp), // PlayerSheetContent.swift:`.padding(.top, 8)`
                                        style = partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetCaption.color),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        if (layout.buttons.isNotEmpty()) {
            // Proper buttons (Gemeinsam schauen): the player's glass pills, side by side, left-aligned.
            Row(
                Modifier.padding(top = SwiftlyPending.playerSheetGroupGap.dp, bottom = (SwiftlyPending.playerSheetGroupGap - 4).dp),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp),
            ) {
                for (button in layout.buttons) {
                    SwiftlyPlayerPill(symbol = button.symbol, title = button.label, icon = icon, onClick = { act(SwiftlyMenuAction.Footer(button.id)) })
                }
            }
        }
        for (row in layout.rows) SheetRow(row, true, act, Modifier.widthIn(max = colWidth.dp))
    }
}

/**
 * The groups packed into lines, and the width of each column slot (the widest group that stands in it). The lines form columns: the
 * n-th group of every line stands at one shared left edge, the widest n-th group's. Packing by the slot widths and the slot widths by
 * the packing depend on each other, so the pass repeats until nothing moves (two passes in practice).
 */
private fun packGroups(
    groups: List<SwiftlySheetGroup>, groupWidth: (SwiftlySheetGroup) -> Float, available: Float, gap: Float,
): Pair<List<List<SwiftlySheetGroup>>, List<Float>> {
    /** The widest group of each column of [lines]. */
    fun widths(lines: List<List<SwiftlySheetGroup>>): List<Float> {
        val out = mutableListOf<Float>()
        for (line in lines) line.forEachIndexed { i, group -> if (i < out.size) out[i] = max(out[i], groupWidth(group)) else out.add(groupWidth(group)) }
        return out
    }
    var slots: List<Float> = emptyList()
    var lines: List<List<SwiftlySheetGroup>> = emptyList()
    for (pass in 0 until packPasses) {
        val packed = mutableListOf<List<SwiftlySheetGroup>>()
        var line = mutableListOf<SwiftlySheetGroup>()
        var used = 0f
        for (group in groups) {
            val w = max(groupWidth(group), if (line.size < slots.size) slots[line.size] else 0f)
            if (line.isNotEmpty() && used + gap + w > available) { packed.add(line); line = mutableListOf(); used = 0f }
            line.add(group); used += (if (line.size > 1) gap else 0f) + w
        }
        if (line.isNotEmpty()) packed.add(line)
        lines = packed
        val next = widths(packed)
        if (next == slots) break
        slots = next
    }
    // The slots always belong to the lines they are drawn with, even when the passes did not settle.
    return lines to widths(lines)
}

private const val packPasses = 4 // PlayerSheetContent.swift:`for _ in 0..<4`
