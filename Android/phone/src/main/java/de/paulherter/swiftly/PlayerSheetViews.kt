package de.paulherter.swiftly

import androidx.compose.ui.draw.drawBehind
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.blur
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import kotlinx.coroutines.launch
import androidx.compose.ui.draw.drawWithContent
import de.paulherter.swiftly.tv.findsTarget
import de.paulherter.swiftly.tv.tvGlass
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuBleed
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuMaxHeight
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuBottomInset
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPill
import de.paulherter.swiftly.design.parts.partFont
import de.paulherter.swiftly.rustcore.PlayerIntent
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuChoice
import de.paulherter.swiftly.rustcore.PlayerMenuLevel
import de.paulherter.swiftly.rustcore.PlayerMenuTrackChoice
import de.paulherter.swiftly.rustcore.PlayerMenuTrackTabPage
import de.paulherter.swiftly.rustcore.PlayerMenuTracksPage
import de.paulherter.swiftly.rustcore.PlayerMenuWords
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.rustcore.PlayerPictureMode
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

// **The two full-screen player menus, by hand** (twin of `Sources/Shared/PlayerMenuSheets.swift`).
// The glass, the header with its X and the motion stay `SwiftlyPlayerFullMenu`'s; this is only what stands inside. The core gives the
// data (choices, words, what is chosen, the actions); the arrangement is this screen's own: plain lists on the glass, no boxes, a
// choice is always a row with a check mark. Pushed levels (Zeit anpassen, Aussehen, Gemeinsam schauen) are still the menu part's.

private object SheetLook {
    /** `SheetLook.cardGap`, `.listWidth`, `.rowPad`, `.rowRadius`, `.twoColumns`, `.captionHeight`, `.captionGap` of PlayerMenuSheets.swift:11-25. */
    val cardGap = 20.dp
    val listWidth = 340.dp
    val rowPad = 14.dp
    val rowRadius = 12.dp
    val twoColumns = 560.dp
    val captionHeight = 16.dp
    val captionGap = 6.dp
    val row = SwiftlyPending.playerSheetRow.dp
    val columnGap = SwiftlyPending.playerSheetColumnGap.dp
    val check = SwiftlyPending.playerSheetCheckColumn.dp
}

private val ink get() = SwiftlyTokens.Colors.textPrimary.color

/** The levels whose choices open on the right of "Einstellungen"; every other row opens its page or runs its action. */
private val picks = listOf(PlayerMenuLevel.Speed, PlayerMenuLevel.Sleep, PlayerMenuLevel.Picture, PlayerMenuLevel.Quality)

/** The row "Einstellungen" opens with: the first one with choices the core lists. */
internal fun firstPick(actions: List<PlayerMenuAction>): PlayerMenuLevel =
    actions.firstNotNullOfOrNull { (it as? PlayerMenuAction.Open)?.level?.takeIf { l -> l in picks } } ?: PlayerMenuLevel.Speed

private val sleepShown = setOf(15, 30, 60)
private val bitrateShown = setOf(40, 20, 8, 4)

private fun numberOf(words: PlayerMenuWords): String = if (words is PlayerMenuWords.Count) words.count.toString() else words.text()
private fun minutesOf(words: PlayerMenuWords): Int = numberOf(words).toIntOrNull() ?: -1

private fun symbolOf(level: PlayerMenuLevel): String = when (level) {
    PlayerMenuLevel.Speed -> "speedometer"
    PlayerMenuLevel.Picture -> "arrow.up.left.and.arrow.down.right"
    PlayerMenuLevel.Sleep -> "moon"
    PlayerMenuLevel.Quality -> "chart.bar"
    else -> "slider.horizontal.3"
}

/** **Android TV mode of the two sheets** (tvOS `SheetRowTVStyle`, `PlayerSettingsContent` tvOS parts): rows take the remote's
 *  focus as the TV's menus do, a white surface with every ink of the row multiplied dark; focus lands at once, no scale. */
internal val LocalSheetTv = androidx.compose.runtime.staticCompositionLocalOf { false }

/** The one row frame of the sheets: the phone's press row, or on the TV a focus surface whose `onClick` is the remote's Select. */
@Composable
private fun SheetRowFrame(modifier: Modifier, height: androidx.compose.ui.unit.Dp, on: Boolean, action: () -> Unit,
                          pad: androidx.compose.ui.unit.Dp = SheetLook.rowPad, content: @Composable () -> Unit) {
    val shape = smoothRoundedShape(SheetLook.rowRadius)
    if (!LocalSheetTv.current) {
        // iOS `.animation(SwiftlyMotion.select, value: on)`: the lit row eases in and out (Reduce Motion: the short fade, never a cut).
        val lit by de.paulherter.swiftly.design.animateAlphaAsState(if (on) 1f else 0f,
            de.paulherter.swiftly.design.motion<Float>(de.paulherter.swiftly.design.SwiftlyMotion.Role.Select),
            de.paulherter.swiftly.design.LocalReduceMotion.current, "sheetRowLit")
        val fill = SwiftlyPending.playerSheetFillQuiet.color
        Box(modifier.fillMaxWidth().height(height).clip(shape)
                .drawBehind { drawRect(fill, alpha = lit) }
                .pressRow(action).semantics { role = Role.Button; selected = on }
                .padding(horizontal = pad),
            contentAlignment = Alignment.CenterStart) { content() }
        return
    }
    de.paulherter.swiftly.tv.FocusArea(modifier.fillMaxWidth().semantics { role = Role.Button; selected = on }, magnifier = 1f, perform = action) { focused ->
        Box(Modifier.fillMaxWidth().height(height).clip(shape)
                .background(if (focused) de.paulherter.swiftly.tv.TvTheme.focusWhite
                            else if (on) SwiftlyPending.playerSheetFillQuiet.color else androidx.compose.ui.graphics.Color.Transparent)
                .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    // tvOS `.colorMultiply(Color(white: 0.08))`: the row's own white words and symbols turn dark on the white.
                    if (focused) drawRect(androidx.compose.ui.graphics.Color(0.08f, 0.08f, 0.08f), blendMode = androidx.compose.ui.graphics.BlendMode.Modulate)
                }
                .padding(horizontal = pad),
            contentAlignment = Alignment.CenterStart) { content() }
    }
}

@Composable
private fun SheetHairline(modifier: Modifier = Modifier) {
    Box(modifier.padding(horizontal = SheetLook.rowPad, vertical = SwiftlyPending.playerSheetLineGap.dp).fillMaxWidth().height(SwiftlyTokens.Size.edgeLine.dp)
        .background(SwiftlyTokens.Colors.colorSeparator.color))
}

/** Between the parts of a row; tvOS keeps its 12 points of a 1920 wide screen, which are half as many here. */
private val rowGap: androidx.compose.ui.unit.Dp
    @Composable get() = SwiftlyTokens.Spacing.md.dp / (if (LocalSheetTv.current) 2 else 1)

/** The name and, at the right end, the dim word: the name keeps its room, the word is what gets cut (iOS `layoutPriority(1)`). */
@Composable
private fun SheetRowWords(label: String, labelStyle: androidx.compose.ui.text.TextStyle, end: String?, endStyle: androidx.compose.ui.text.TextStyle, modifier: Modifier) {
    val between = rowGap * 2 + SwiftlyTokens.Spacing.sm.dp / (if (LocalSheetTv.current) 2 else 1)
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        BasicText(label, style = labelStyle, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (!end.isNullOrEmpty()) BasicText(end, Modifier.weight(1f).padding(start = between),
            style = endStyle.copy(textAlign = androidx.compose.ui.text.style.TextAlign.End), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A row of the settings list: symbol, name, dim value on the right; the picked row is lit, a row that opens a page carries a chevron. */
@Composable
private fun SheetPickRow(label: String, value: String?, symbol: String, on: Boolean, opens: Boolean = false, modifier: Modifier = Modifier,
                         action: () -> Unit) {
    SheetRowFrame(modifier, SheetLook.row, on, action) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(rowGap)) {
            Box(Modifier.width(SheetLook.check), contentAlignment = Alignment.Center) {
                CompositionLocalProvider(LocalContentColor provides (if (on) ink else SwiftlyPending.playerSheetSegmentInk.color)) { AppIcons(symbol, SwiftlyTokens.Size.sheetRowSymbolFont) }
            }
            SheetRowWords(label, partFont(SwiftlyPending.playerSheetRowTextOn).copy(color = ink), value,
                partFont(SwiftlyPending.playerSheetRowText).copy(color = if (on) ink else SwiftlyPending.playerSheetDim.color), Modifier.weight(1f))
            if (opens) CompositionLocalProvider(LocalContentColor provides SwiftlyPending.playerSheetDim.color) { AppIcons("chevron.right", SwiftlyTokens.Size.sheetChevronFont) }
        }
    }
}

/** A choice: the check mark in its column, the word, a dim detail on the right; the chosen one lit. */
@Composable
private fun SheetChoiceRow(label: String, detail: String?, on: Boolean, modifier: Modifier = Modifier, action: () -> Unit) {
    val look = LocalSwiftlyMenuLook.current
    SheetRowFrame(modifier, SheetLook.row, on, action) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(rowGap)) {
            Box(Modifier.width(SheetLook.check).alpha(if (on) 1f else 0f), contentAlignment = Alignment.Center) {
                CompositionLocalProvider(LocalContentColor provides look.accent) { AppIcons("checkmark", SwiftlyTokens.Size.sheetCheckFontLarge) }
            }
            SheetRowWords(label, partFont(if (on) SwiftlyPending.playerSheetRowTextOn else SwiftlyPending.playerSheetRowText).copy(color = ink), detail,
                partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetDim.color), Modifier.weight(1f))
        }
    }
}

/** A rare action, small and quiet (Problem melden). */
@Composable
private fun SheetQuietRow(label: String, symbol: String, modifier: Modifier = Modifier, action: () -> Unit) {
    SheetRowFrame(modifier, SwiftlyTokens.Size.sheetRowHeight.dp, false, action, pad = SheetLook.rowPad + SwiftlyTokens.Size.insetFine.dp) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            CompositionLocalProvider(LocalContentColor provides SwiftlyPending.playerSheetDim.color) { AppIcons(symbol, SwiftlyTokens.Size.sheetSmallSymbolFont) }
            BasicText(label, style = partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetDim.color), maxLines = 1)
        }
    }
}

// MARK: - Einstellungen

/**
 * "Einstellungen": on the left a calm list that reads what is set (Geschwindigkeit Normal, Bild Original, ...), on the right only
 * the choices of the row that was tapped, each a row with a check mark, like Untertitel & Ton. The first row is picked when the
 * menu opens (Geschwindigkeit; Schlafzeit for a channel, which has no speed). Below the list Gemeinsam schauen, and Problem melden small and quiet. The rows, their order, words and values are the
 * core's (`menus.options`); nothing is listed here. [press] runs an action (a row that opens a page pushes it).
 */
@Composable
internal fun PlayerSettingsSheet(menus: PlayerMenus, canReport: Boolean, session: PlayerMenuSession? = null, press: (PlayerMenuAction) -> Unit) {
    var picked by remember { mutableStateOf(firstPick(menus.options.rows.map { it.action })) }
    // **Android TV** (tvOS `PlayerSettingsContent`): focus on a left row already shows its choices on the right, at once; Select or
    // Right moves the focus into them and the left side steps back (dim, blurred, out of reach) until Back returns to its row.
    val tv = LocalSheetTv.current
    var inChoices by remember { mutableStateOf(false) }
    var focusedPick by remember { mutableStateOf<PlayerMenuLevel?>(null) }
    val pickTargets = remember { HashMap<PlayerMenuLevel, androidx.compose.ui.focus.FocusRequester>() }
    val choiceTargets = remember { HashMap<Int, androidx.compose.ui.focus.FocusRequester>() }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val room = (LocalSwiftlyMenuMaxHeight.current - LocalSwiftlyMenuBottomInset.current).coerceAtLeast(0f).dp

    class Row(val label: String, val value: String?, val symbol: String, val action: PlayerMenuAction) {
        val level: PlayerMenuLevel? get() = (action as? PlayerMenuAction.Open)?.level?.takeIf { it in picks }
    }
    val rows = menus.options.rows
    val pickRows = ArrayList<Row>(); val rest = ArrayList<Row>()
    for (r in rows) {
        val a = r.action
        val level = (a as? PlayerMenuAction.Open)?.level
        if (level != null && level in picks) pickRows += Row(r.title.text(), r.value.text(), symbolOf(level), a)
        else {
            val together = a is PlayerMenuAction.StartTogether || (a is PlayerMenuAction.Open && a.level == PlayerMenuLevel.Together)
            rest += Row(r.title.text(), if (together) null else r.value.text(), if (together) "person.2" else "slider.horizontal.3", a)
        }
    }
    val report = if (canReport) menus.options.footer.firstOrNull { it.action is PlayerMenuAction.ReportProblem } else null

    // The choices of one row. A function of the level, not of `picked`: while the right column crossfades, the leaving layer must
    // still show the choices it had (read from `picked`, both layers showed the new ones and the crossfade was a cut).
    fun choicesOf(level: PlayerMenuLevel): List<PlayerMenuChoice> = when (level) {
        PlayerMenuLevel.Speed -> menus.speed.choices
        PlayerMenuLevel.Picture -> menus.picture.choices
        PlayerMenuLevel.Sleep -> {
            val page = menus.sleep
            listOfNotNull(page.choices.firstOrNull()) +
                page.minutes.filter { minutesOf(it.label) in sleepShown || it.selected } +
                listOfNotNull(page.choices.getOrNull(1))
        }
        PlayerMenuLevel.Quality -> {
            val q = menus.quality
            if (!q.offered) listOf(q.original) else listOf(q.original) + q.bitrates.filter { minutesOf(it.label) in bitrateShown || it.selected }
        }
        else -> emptyList()
    }
    val choices = choicesOf(picked)
    fun label(level: PlayerMenuLevel, c: PlayerMenuChoice): String = when (level) {
        PlayerMenuLevel.Sleep -> minutesOf(c.label).let { n ->
            if (n > 0) (if (n == 60) translated("1 Std.") else translated("%lld Min.", n)) else c.label.text()
        }
        PlayerMenuLevel.Quality -> numberOf(c.label).toLongOrNull()?.let { translated("%lld Mbit/s", it.toInt()) } ?: c.label.text()
        else -> c.label.text()
    }
    val zoomChosen = menus.picture.choices.any { c ->
        val a = c.action
        c.selected && a is PlayerMenuAction.Player && (a.intent as? PlayerIntent.Picture)?.mode == PlayerPictureMode.ZOOM
    }

    // A focus request can land before the recomposition that makes its target focusable again; ask until it holds.
    fun focusSoon(target: androidx.compose.ui.focus.FocusRequester?, landed: () -> Boolean = { true }) {
        if (target == null) return
        scope.launch {
            repeat(10) {
                kotlinx.coroutines.delay(if (it == 0) 16 else 50)
                runCatching { target.requestFocus() }
                kotlinx.coroutines.delay(16)
                if (landed()) return@launch
            }
        }
    }
    fun enterChoices() {
        if (!tv) return
        inChoices = true
        focusSoon(choiceTargets[choices.indexOfFirst { it.selected }.coerceAtLeast(0)])
    }
    fun leaveChoices() { inChoices = false; val back = picked; focusSoon(pickTargets[back]) { focusedPick == back } }
    if (tv && session != null) {
        // The player catches Back first (`backOrClose`); in the choices it goes back to their row, on the left it closes the sheet.
        androidx.compose.runtime.DisposableEffect(session) {
            onDispose { session.innerBack = null }
        }
        session.innerBack = { if (inChoices) { leaveChoices(); true } else false }
        // The first row holds the focus when the sheet opens.
        androidx.compose.runtime.LaunchedEffect(Unit) { val first = picked; focusSoon(pickTargets[first]) { focusedPick == first } }
    }

    BoxWithConstraints(Modifier.fillMaxWidth().height(room)) {
        val wide = maxWidth >= SheetLook.twoColumns
        // The list steps back and comes forward softly (tvOS), never in one frame.
        val back by androidx.compose.animation.core.animateFloatAsState(if (tv && inChoices) 1f else 0f,
            de.paulherter.swiftly.design.motion<Float>(de.paulherter.swiftly.design.SwiftlyMotion.Role.Select), label = "stepsBack")
        val list: @Composable (Modifier) -> Unit = { m ->
            Column(m.then(if (!tv) Modifier else Modifier
                    // tvOS `StepsBack`: quiet, softened, out of reach while the choices hold the focus.
                    .alpha(1f - 0.6f * back).blur(6.dp * back)
                    .focusProperties { canFocus = !inChoices }
                    .onPreviewKeyEvent { e ->
                        // Right on a row with choices goes into them, like Select.
                        if (!inChoices && e.type == KeyEventType.KeyDown && e.key == Key.DirectionRight && focusedPick != null) {
                            enterChoices(); true
                        } else false
                    })) {
                pickRows.forEach { r ->
                    val level = r.level
                    val target = if (level != null) pickTargets.getOrPut(level) { androidx.compose.ui.focus.FocusRequester() } else null
                    SheetPickRow(r.label, r.value, r.symbol, on = level != null && level == picked,
                        modifier = if (!tv || target == null) Modifier else Modifier.focusProperties { canFocus = !inChoices }.focusRequester(target).onFocusChanged { f ->
                            focusedPick = if (f.isFocused) level else if (focusedPick == level) null else focusedPick
                            // The right side shows what the focused row holds before any press, switching at once (no fade).
                            if (f.isFocused && !inChoices && level != null) picked = level
                        }) {
                        level?.let { picked = it }
                        enterChoices()
                    }
                }
                if (rest.isNotEmpty() || report != null) SheetHairline()
                val away = if (tv) Modifier.focusProperties { canFocus = !inChoices } else Modifier
                rest.forEach { r -> SheetPickRow(r.label, r.value, r.symbol, on = false, opens = true, modifier = away) { press(r.action) } }
                report?.let { r -> SheetQuietRow(r.title.text(), "exclamationmark.triangle", away) { press(r.action) } }
            }
        }
        val choiceRows: @Composable (PlayerMenuLevel) -> Unit = { level ->
                Column {
                    choicesOf(level).forEachIndexed { i, c ->
                        val target = choiceTargets.getOrPut(i) { androidx.compose.ui.focus.FocusRequester() }
                        // The choices take focus only from their row (Select or Right there), as on the settings page.
                        SheetChoiceRow(label(level, c), c.detail?.text(), c.selected,
                            modifier = if (!tv) Modifier else Modifier.focusRequester(target).focusProperties { canFocus = inChoices }) { press(c.action) }
                    }
                    if (level == PlayerMenuLevel.Picture && zoomChosen) {
                        BasicText(translated("Zoomen füllt oben und unten, rechts und links bleibt Rand."),
                            Modifier.padding(horizontal = SheetLook.rowPad).padding(top = SwiftlyTokens.Spacing.sm.dp),
                            style = partFont(SwiftlyPending.playerSheetHint).copy(color = SwiftlyPending.playerSheetDim.color))
                    }
                }
        }
        val choiceList: @Composable (Modifier) -> Unit = { m ->
            if (tv) Box(m) { choiceRows(picked) }
            // iOS `.id(picked).transition(.opacity)`: the old choices fade out as the new ones fade in; Reduce Motion: the same short fade.
            else de.paulherter.swiftly.design.SwiftlyCrossfade(picked, m, label = "pickedChoices") { level -> choiceRows(level) }
        }
        // On a large screen the block stands in the middle of the glass, not at its top (iOS `minHeight: box.size.height, alignment: .center`).
        val centred = sheetCentred()
        Column(Modifier.fillMaxWidth().fillMaxHeight().verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())
            .then(if (centred) Modifier.heightIn(min = maxHeight) else Modifier).padding(bottom = SheetLook.cardGap),
            verticalArrangement = if (centred) Arrangement.Center else Arrangement.Top) {
            // Centred in the sheet (iOS PlayerMenuSheets.swift:145-151): a spacer at each end of the HStack, so each side
            // keeps the column gap plus half the room a wide screen adds.
            if (wide) Row(Modifier.fillMaxWidth().padding(horizontal = SheetLook.columnGap),
                          horizontalArrangement = Arrangement.spacedBy(SheetLook.columnGap, Alignment.CenterHorizontally)) {
                list(Modifier.weight(1f, fill = false).widthIn(max = SheetLook.listWidth))
                choiceList(Modifier.weight(1f, fill = false).widthIn(max = SheetLook.listWidth))
            } else Column(verticalArrangement = Arrangement.spacedBy(SheetLook.cardGap)) {
                list(Modifier.fillMaxWidth())
                choiceList(Modifier.fillMaxWidth())
            }
        }
    }
}

// MARK: - Untertitel & Ton

/**
 * "Untertitel & Ton": Ton and Untertitel as two plain lists side by side, no boxes; each list takes the whole height and only the
 * lists scroll. The tools stand as one row at the bottom, always in the same place: Zeit anpassen (once, with Untertitel and Ton
 * inside), Aussehen, Untertitel suchen.
 */
/** A large screen (tablet): the sheet's block stands in the middle of the glass, not at its top (iOS `swiftlySheetCentred`). */
@Composable
internal fun sheetCentred(): Boolean {
    // The TV is a large screen too (tvOS: 1080 pt high); its 540 dp only count half the points.
    if (LocalSheetTv.current) return true
    val config = androidx.compose.ui.platform.LocalConfiguration.current
    return minOf(config.screenWidthDp, config.screenHeightDp) >= SheetCentredMinWidth
}

/** iOS `SwiftlyPending.playerSheetCentredMinWidth`: from this short side on the sheet centres its block. */
private const val SheetCentredMinWidth = 700

/** The list the remote starts in: "Ton", or "Untertitel" while no sound track is chosen there (tracks still loading). */
internal fun tracksStart(page: PlayerMenuTracksPage): PlayerMenuTrackTabPage =
    if (page.audio.rows.any { it.selected } || page.subtitles.rows.none { it.selected }) page.audio else page.subtitles

@Composable
internal fun PlayerTracksSheet(page: PlayerMenuTracksPage, press: (PlayerMenuAction) -> Unit, session: PlayerMenuSession? = null) {
    val room = (LocalSwiftlyMenuMaxHeight.current - LocalSwiftlyMenuBottomInset.current).coerceAtLeast(0f).dp
    val centred = sheetCentred()
    val bleed = LocalSwiftlyMenuBleed.current
    val tv = LocalSheetTv.current
    val toolTargets = remember { List(3) { androidx.compose.ui.focus.FocusRequester() } }
    val chosenTarget = remember { androidx.compose.ui.focus.FocusRequester() }
    // Android TV: the focus opens in the list "Ton" like on Apple TV (`tracksStart`); back from a tool's page it lands on that tool.
    // Keyed on the depth: the sheet stays composed under a pushed page, so coming back must ask again.
    val atRoot = (session?.stack?.size ?: 1) == 1
    if (tv) androidx.compose.runtime.LaunchedEffect(atRoot) {
        if (!atRoot) return@LaunchedEffect
        // No wait before the first ask: the focus pill is part of the sheet and fades in with it (a late 120 ms delay made it
        // jump in one frame after the content had faded in, measured r4-a0). One frame lets the rows attach.
        val back = session?.tvTool ?: -1
        val target = if (back in 0..2) toolTargets[back] else chosenTarget
        repeat(10) {
            kotlinx.coroutines.delay(if (it == 0) 16 else 50)
            if (target.findsTarget()) { session?.tvTool = -1; return@LaunchedEffect }
        }
    }
    val startList = tracksStart(page)
    fun tool(i: Int, action: PlayerMenuAction) { session?.tvTool = i; press(action) }
    Column(Modifier.fillMaxWidth().height(room)) {
        // Both columns centred in the sheet (iOS PlayerMenuSheets.swift:328-332): a spacer at each end of the HStack,
        // so each side keeps the column gap plus half the room left; a column is at most `listWidth`. On a large screen the pair
        // stands in the middle of the room above the tools, each list only as tall as its rows.
        Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = if (centred) Alignment.Center else Alignment.TopCenter) {
            val tall = if (centred) Modifier else Modifier.fillMaxHeight()
            Row(Modifier.fillMaxWidth().then(tall).padding(horizontal = SheetLook.columnGap),
                horizontalArrangement = Arrangement.spacedBy(SheetLook.columnGap, Alignment.CenterHorizontally)) {
                Box(Modifier.weight(1f, fill = false).widthIn(max = SheetLook.listWidth).then(tall)) {
                    TrackColumn(page.audio, press, centred, Modifier.fillMaxWidth(), session?.pictureShown, if (startList === page.audio) chosenTarget else null) }
                Box(Modifier.weight(1f, fill = false).widthIn(max = SheetLook.listWidth).then(tall)) {
                    TrackColumn(page.subtitles, press, centred, Modifier.fillMaxWidth(), session?.pictureShown, if (startList === page.subtitles) chosenTarget else null) }
            }
        }
        Spacer(Modifier.height(SheetLook.cardGap - 6.dp))
        // Zeit anpassen, Aussehen, Untertitel suchen: the player's glass pills in one row at the foot, from the left edge as on every device.
        if (tv) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp)) {
            SheetToolTv("clock", page.subtitleTime.title.text(), toolTargets[0]) { tool(0, page.subtitleTime.action) }
            SheetToolTv("textformat.size", page.look.title.text(), toolTargets[1]) { tool(1, page.look.action) }
            page.subtitles.search?.let { search -> SheetToolTv("magnifyingglass", translated("Untertitel suchen"), toolTargets[2]) { tool(2, search) } }
        } else
        // Over the sheet's margins on both sides, given back inside the scroll (iOS `contentMargins(bleed)`): the pills slide to the screen's edge.
        Row(Modifier.fillMaxWidth().layout { m, c ->
                val extra = (2 * bleed).dp.roundToPx()
                val p = m.measure(c.copy(minWidth = c.maxWidth + extra, maxWidth = c.maxWidth + extra))
                layout(c.maxWidth, p.height) { p.place(-extra / 2, 0) }
            }.horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).padding(horizontal = bleed.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp)) {
            SwiftlyPlayerPill("clock", page.subtitleTime.title.text(), AppIcons, { press(page.subtitleTime.action) })
            SwiftlyPlayerPill("textformat.size", page.look.title.text(), AppIcons, { press(page.look.action) })
            page.subtitles.search?.let { search -> SwiftlyPlayerPill("magnifyingglass", translated("Untertitel suchen"), AppIcons, { press(search) }) }
        }
    }
}

/** One list: its caption, the tracks as rows with a check mark; a long list scrolls under the caption. */
@Composable
private fun TrackColumn(tab: PlayerMenuTrackTabPage, press: (PlayerMenuAction) -> Unit, centred: Boolean, modifier: Modifier = Modifier,
                        pictureShown: (() -> Boolean)? = null, chosen: androidx.compose.ui.focus.FocusRequester? = null) {
    fun label(row: PlayerMenuTrackChoice) = if (row.labelIsKey) PlayerMenuWords.Key(row.label).text() else row.label
    Column(if (centred) modifier else modifier.fillMaxHeight()) {
        BasicText(tab.title.text().uppercase(), Modifier.fillMaxWidth().height(SheetLook.captionHeight).padding(horizontal = SheetLook.rowPad),
            style = partFont(SwiftlyPending.playerSheetLabel).copy(color = SwiftlyPending.playerSheetCaption.color), maxLines = 1)
        Spacer(Modifier.height(SheetLook.captionGap))
        if (tab.rows.isEmpty()) {
            var silent by remember { mutableStateOf(false) }
            // The tracks come with the picture; two seconds more are room for a slow answer.
            if (pictureShown != null) androidx.compose.runtime.LaunchedEffect(Unit) {
                while (!pictureShown()) kotlinx.coroutines.delay(500)
                kotlinx.coroutines.delay(2000)
                silent = true
            }
            Row(Modifier.fillMaxWidth().height(SheetLook.row).padding(horizontal = SheetLook.rowPad), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                Box(Modifier.width(SheetLook.check), contentAlignment = Alignment.Center) { if (!silent) Loader(size = 16.dp, strength = 2.dp) }
                BasicText(translated(if (silent) "Kein Ton" else "Spuren werden geladen …"), style = partFont(SwiftlyPending.playerSheetRowText).copy(color = SwiftlyPending.playerSheetDim.color))
            }
        } else Column((if (centred) Modifier.heightIn(max = SheetLook.row * tab.rows.size) else Modifier.weight(1f)).verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            tab.rows.forEach { row ->
                SheetChoiceRow(label(row), null, row.selected, if (chosen != null && row.selected) Modifier.focusRequester(chosen) else Modifier) { press(row.action) }
            }
        }
    }
}

/** Android TV: a tool of "Untertitel & Ton": the same glass pill as in the row under the time bar, white with dark ink under the focus. */
@Composable
private fun SheetToolTv(symbol: String, label: String, target: androidx.compose.ui.focus.FocusRequester, action: () -> Unit) {
    de.paulherter.swiftly.tv.FocusArea(Modifier.focusRequester(target).semantics { role = Role.Button }, magnifier = 1f, perform = action) { focused ->
        val shape = androidx.compose.foundation.shape.CircleShape
        val tint = if (focused) de.paulherter.swiftly.shared.Theme.reason else SwiftlyTokens.Colors.textOnGlass.color
        Row(Modifier.height(de.paulherter.swiftly.tv.TvPlayerPillMetric.height).clip(shape)
                .then(if (focused) Modifier.background(de.paulherter.swiftly.tv.TvTheme.focusWhite)
                      else Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Knopf, shape))
                .padding(start = SwiftlyTokens.Spacing.md.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            CompositionLocalProvider(LocalContentColor provides tint) { AppIcons(symbol, 14f) }
            BasicText(label, style = de.paulherter.swiftly.tv.TvTheme.tile.copy(color = tint), maxLines = 1)
        }
    }
}
