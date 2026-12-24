package de.paulherter.swiftly.tv

import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.AppIcons
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.RowScope
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.LevelSpec
import de.paulherter.swiftly.MenuKind
import de.paulherter.swiftly.PlayerMenuSession
import de.paulherter.swiftly.PlayerMenuSpecs
import de.paulherter.swiftly.RowSpec
import de.paulherter.swiftly.StepSpec
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuLevel
import de.paulherter.swiftly.rustcore.PlayerMenuTrackTab
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

// **The player's menus on Android TV** (design "Player-Menues", TV frames 20 to 27, and the bar's TV frame).
//
// The core builds every level (`playerMenusFor` through `PlayerMenuSpecs`, shared with the phone and with
// `PlayerVm::menus`): which rows exist, their order, their words, what a press does. This file only draws a core
// page for ten feet and the remote: 36 dp rows, white focus with dark text, one box that takes the place of the
// bar's capsule (top right; the season box hangs under the "Staffel N" pill, top left). Back goes one level back,
// then closes. "Zeit anpassen": left / right steps the value without a focused button.

private object TvMenuMetric {
    val width = 300.dp
    val wide = 320.dp
    val row = 36.dp
    val pad = 12.dp
    val boxPad = 6.dp
    /** The box and, concentric inside its 6 dp pad, the rows (tvOS `SwiftlyMenuMetric.TV`: 28 and 16 pt). */
    val radius = 14.dp
    val rowRadius = 8.dp
    val label = 15.sp
    val detail = 12.sp
    val readout = 28.sp
    /** A choice pill, and the lower segment inside its tray. */
    val chip = 32.dp
    val segment = 28.dp
    val chipGap = 5.dp
    val trayRadius = 10.dp
    val glyph = 14.dp
    val arrow = 12.dp
    val glyphGap = 7.dp
    val checkSlot = 18.dp
    val section = 28.dp
}

/** A row's own words and what stands quietly beside them; both turn dark on the white of focus. */
private fun menuInk(lit: Boolean): Color = if (lit) Theme.reason else Theme.fontText
private fun menuSoft(lit: Boolean): Color = if (lit) Theme.reason.copy(alpha = SwiftlyTokens.State.menuLitSoft) else Theme.fontVeryQuiet

internal val menuOpenSpring = spring<Float>(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 440f)
internal val menuCloseCurve = CubicBezierEasing(0.23f, 1f, 0.32f, 1f)

/** One press of the box, turned into what the core expects (`PlayerMenuSpecs` keys every action). */
private sealed class TvAct {
    object Back : TvAct()
    data class Segment(val id: String) : TvAct()
    data class Select(val id: String) : TvAct()
    object Search : TvAct()
    data class Capsule(val group: String, val value: String) : TvAct()
    data class Step(val sign: Int) : TvAct()
    object Reset : TvAct()
}

private data class TvSlot(val level: PlayerMenuLevel, val depth: Int, val tab: PlayerMenuTrackTab)

/** Back on the remote: one level back inside a box, then closed. Returns false when no menu is open. */
internal fun PlayerMenuSession.backOrClose(): Boolean {
    if (kind == null || !isOpen) return false
    if (innerBack?.invoke() == true) return true
    if (stack.size > 1) back() else close()
    return true
}

/**
 * The menu layer over the player: nothing mounted while closed. Opens with a short spring (scale .96, fade), closes in
 * 0.14 s; switching a level is one cross-fade inside the same box. Focus stays inside until Back.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
internal fun TvPlayerMenuLayer(session: PlayerMenuSession, menus: () -> PlayerMenus, press: (PlayerMenuAction) -> Unit, modifier: Modifier = Modifier,
                               playing: () -> Boolean = { false }, copy: suspend (first: Boolean) -> androidx.compose.ui.graphics.ImageBitmap? = { null }) {
    // **Einstellungen is the full-screen sheet of every device** (tvOS `PlayerSettingsContent` in `PlayerOptionsLayer`): the shared
    // `PlayerSheetMenus` in its TV mode, not a box of its own.
    if (session.kind == MenuKind.Settings || session.kind == MenuKind.Tracks) {
        val app = androidx.compose.ui.platform.LocalContext.current.applicationContext as de.paulherter.swiftly.SwiftlyApplication
        // The full-screen glass (tvOS `swiftlyGlass(.vollbild)`): the running copy of the picture, smeared under the glass;
        // dropped once the sheet has faded out.
        val picture = remember { androidx.compose.runtime.mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
        de.paulherter.swiftly.design.parts.RunPlayerBackdrop(session.isOpen, picture, playing, copy)
        androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.LocalSheetTv provides true,
            de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerBackdrop provides picture,
            // The pushed pages (Zeit anpassen, Aussehen, the pickers) are this layer's TV level view.
            de.paulherter.swiftly.LocalSheetTvLevel provides { spec, act -> TvSheetLevel(spec, act) },
            // The sheet's own Back goes through the session, so an inner step (the choices) answers first.
            de.paulherter.swiftly.design.parts.LocalSwiftlyBackHandler provides { enabled, _ ->
                androidx.activity.compose.BackHandler(enabled) { session.backOrClose() }
            }) {
            // Focus stays in the sheet while it is open; once it closes, a card opened from it (watch together) may take the focus.
            Box(modifier.fillMaxSize().zIndex(8f).focusProperties { exit = { if (session.isOpen) FocusRequester.Cancel else FocusRequester.Default } }.focusGroup()) {
                de.paulherter.swiftly.PlayerSheetMenus(session, menus, canReport = false, canLock = false, press = press,
                    subtitleLook = { app.settings.subtitleLook })
            }
        }
        return
    }
    val shown = remember { Animatable(0f) }
    LaunchedEffect(session.isOpen) {
        if (session.isOpen) shown.animateTo(1f, menuOpenSpring)
        else { shown.animateTo(0f, tween(140, easing = menuCloseCurve)); session.finished() }
    }
    val kind = session.kind ?: return
    val level = session.stack.lastOrNull() ?: return
    val hangs = kind == MenuKind.Seasons
    val wide = level is PlayerMenuLevel.Tracks
    Box(modifier.fillMaxSize().zIndex(8f)) {
        // The season list opens under its button in the Folgen sheet (tvOS: "season list under its button"); the other boxes stand top right.
        val under = if (hangs) TvFolgenAnchor.under.value else null
        Box((if (under != null) Modifier.align(Alignment.TopStart).offset { androidx.compose.ui.unit.IntOffset(under.x.toInt(), under.y.toInt() + 4.dp.roundToPx()) }
             else Modifier.align(Alignment.TopEnd).padding(top = TvTheme.edgeTop - 6.dp, end = TvTheme.edgePage))
                .graphicsLayer {
                    val s = 0.96f + 0.04f * shown.value
                    scaleX = s; scaleY = s
                    alpha = shown.value.coerceIn(0f, 1f)
                    transformOrigin = if (under != null) TransformOrigin(0f, 0f) else TransformOrigin(1f, 0f)
                }
                .width(if (wide) TvMenuMetric.wide else TvMenuMetric.width)
                .clip(smoothRoundedShape(TvMenuMetric.radius)).background(Theme.raised)
                .border(BorderStroke(1.dp, TvTheme.edge), smoothRoundedShape(TvMenuMetric.radius))
                // Focus stays in the box until Back closes it.
                .focusProperties { exit = { FocusRequester.Cancel } }
                .focusGroup()) {
            val maxH = LocalConfiguration.current.screenHeightDp.dp * 0.78f
            Crossfade(TvSlot(level, session.stack.size, session.tab), animationSpec = tween(180), label = "tvMenuLevel") { slot ->
                val built = PlayerMenuSpecs(menus(), slot.tab, session.handoffBusy, canReport = false, canLock = false, tracksArrived = session.tracksArrived()).build(slot.level, slot.depth == 1)
                TvLevelView(built.spec, Modifier.padding(TvMenuMetric.boxPad), maxH) { act ->
                    fun doPress(id: String) { built.actions[id]?.let { a -> if (a is PlayerMenuAction.Open) session.push(a.level) else press(a) } }
                    when (act) {
                        is TvAct.Back -> session.back()
                        is TvAct.Segment -> session.tab = if (act.id == "audio") PlayerMenuTrackTab.AUDIO else PlayerMenuTrackTab.SUBTITLES
                        is TvAct.Select -> doPress(act.id)
                        TvAct.Search -> doPress("search")
                        is TvAct.Capsule -> doPress("${act.group}:${act.value}")
                        is TvAct.Step -> doPress(if (act.sign < 0) "earlier" else "later")
                        TvAct.Reset -> doPress("reset")
                    }
                }
            }
        }
    }
}

/** A pushed page of the full-screen sheet on Android TV: the box's level view, its presses as the sheet's menu actions. */
@Composable
internal fun TvSheetLevel(spec: LevelSpec, act: (de.paulherter.swiftly.design.parts.SwiftlyMenuAction) -> Unit) {
    val maxH = LocalConfiguration.current.screenHeightDp.dp * 0.78f
    TvLevelView(spec, Modifier, maxH) { a ->
        act(when (a) {
            TvAct.Back -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Back
            is TvAct.Segment -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Segment(a.id)
            is TvAct.Select -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Select(a.id)
            TvAct.Search -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Search
            is TvAct.Capsule -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Capsule(a.group, a.value)
            is TvAct.Step -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Step(a.sign)
            TvAct.Reset -> de.paulherter.swiftly.design.parts.SwiftlyMenuAction.Reset
        })
    }
}

/** The first thing the remote lands on: the step of "Zeit anpassen", the chosen row of a list, else the first row. */
private fun initialFocus(spec: LevelSpec): String? {
    if (spec.step != null) return "step"
    spec.rows.forEach { if (it is RowSpec.Check && it.selected) return it.id }
    (spec.rows + spec.fixedRows).forEach { r ->
        when (r) {
            is RowSpec.Value -> return r.id
            is RowSpec.Check -> return r.id
            is RowSpec.Toggle -> return r.id
            is RowSpec.Action -> return r.id
            is RowSpec.Device -> if (r.enabled) return r.id
            is RowSpec.Capsules -> return "${r.id}:${r.selected ?: r.items.firstOrNull()?.id.orEmpty()}"
            else -> {}
        }
    }
    spec.segmentSelected?.let { return "seg:$it" }
    return spec.footer.firstOrNull()?.id
}

@Composable
private fun TvLevelView(spec: LevelSpec, modifier: Modifier, maxHeight: Dp, act: (TvAct) -> Unit) {
    val first = remember(spec) { FocusRequester() }
    val initial = remember(spec) { initialFocus(spec) }
    fun Modifier.landing(id: String) = if (id == initial) this.focusRequester(first) else this
    LaunchedEffect(spec) {
        delay(50)
        repeat(8) { if (runCatching { first.requestFocus() }.isSuccess) return@LaunchedEffect; delay(TvTheme.focusDeadline) }
    }
    Column(modifier.fillMaxWidth().heightIn(max = maxHeight)) {
        spec.backTitle?.let { t ->
            TvMenuItem(Modifier.landing("back"), label = t, gap = TvMenuMetric.glyphGap, perform = { act(TvAct.Back) }) { lit ->
                Symbol(Glyph.AngleLeft, TvMenuMetric.arrow, color = if (lit) Theme.reason else Theme.fontQuiet, strength = Strength.Semibold)
                MenuText(t, if (lit) Theme.reason else Theme.fontQuiet, Modifier.weight(1f))
            }
        }
        if (spec.segments.isNotEmpty()) {
            val gap = SwiftlyPartsTheme.menuCapsuleGap.dp / 2
            Row(Modifier.fillMaxWidth().padding(bottom = 4.dp).clip(smoothRoundedShape(TvMenuMetric.trayRadius)).background(SwiftlyTokens.Colors.surfaceHover.color)
                    .padding(gap), horizontalArrangement = Arrangement.spacedBy(gap), verticalAlignment = Alignment.CenterVertically) {
                spec.segments.forEach { s ->
                    MenuChip(s.label, s.id == spec.segmentSelected, Modifier.weight(1f).landing("seg:${s.id}"), segment = true) { act(TvAct.Segment(s.id)) }
                }
                if (spec.search) TvMenuItem(Modifier.width(TvMenuMetric.chip), height = TvMenuMetric.segment, label = translated("Untertitel suchen …"), perform = { act(TvAct.Search) }, centre = true) { lit ->
                    Symbol(Glyph.TextSearch, 16.dp, color = if (lit) Theme.reason else Theme.font)
                }
            }
        }
        // Long lists scroll only here; the rows around stay put.
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            spec.rows.forEach { TvRowView(it, { id -> Modifier.landing(id) }, act) }
            spec.step?.let { TvStepView(it, Modifier.landing("step"), act) }
        }
        spec.fixedRows.forEach { TvRowView(it, { id -> Modifier.landing(id) }, act) }
        spec.footer.forEach { f ->
            TvMenuItem(Modifier.landing(f.id), label = f.label, perform = { act(TvAct.Select(f.id)) }) { lit ->
                MenuText(f.label, if (lit) Theme.reason else if (f.quiet) Theme.fontQuiet else Theme.fontText)
            }
        }
    }
}

@Composable
private fun MenuText(text: String, color: Color, modifier: Modifier = Modifier, size: androidx.compose.ui.unit.TextUnit = TvMenuMetric.label,
                   semibold: Boolean = true, lines: Int = 1, align: TextAlign = TextAlign.Start) {
    Text(text, style = Theme.listTitle.copy(fontSize = size, fontWeight = if (semibold) FontWeight.SemiBold else FontWeight.Normal, textAlign = align),
        color = color, maxLines = lines, overflow = TextOverflow.Ellipsis, modifier = modifier)
}

/** One focusable row: white with dark text when focused (OK performs), nothing at rest. */
@Composable
private fun TvMenuItem(modifier: Modifier = Modifier, label: String, height: Dp = TvMenuMetric.row, radius: Dp = TvMenuMetric.rowRadius,
                       enabled: Boolean = true, centre: Boolean = false, gap: Dp = 6.dp,
                       perform: () -> Unit, content: @Composable RowScope.(Boolean) -> Unit) {
    FocusArea(modifier.fillMaxWidth().focusProperties { canFocus = enabled }.semantics { contentDescription = label },
        magnifier = 1f, perform = perform) { lit ->
        Row(Modifier.fillMaxWidth().heightIn(min = height).clip(smoothRoundedShape(radius))
                .background(if (lit) Color.White else Color.Transparent).padding(horizontal = TvMenuMetric.pad),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = if (centre) Arrangement.Center else Arrangement.spacedBy(gap)) { content(lit) }
    }
}

/** A choice: a pill of its own, or ([segment]) one part of the tray above a list (tvOS `TVChoice`). */
@Composable
private fun MenuChip(label: String, on: Boolean, modifier: Modifier = Modifier, segment: Boolean = false, perform: () -> Unit) {
    FocusArea(modifier.semantics { contentDescription = label }, magnifier = 1f, perform = perform) { lit ->
        val rest = when {
            segment -> if (on) SwiftlyTokens.Colors.trackQuiet.color else Color.Transparent
            on -> SwiftlyTokens.Colors.glassPlayerOpen.color
            else -> SwiftlyTokens.Colors.surfaceTranslucent.color
        }
        Box(Modifier.fillMaxWidth().height(if (segment) TvMenuMetric.segment else TvMenuMetric.chip)
                .clip(if (segment) smoothRoundedShape(TvMenuMetric.rowRadius) else CircleShape)
                .background(if (lit) TvTheme.focusWhite else rest).padding(horizontal = 6.dp),
            contentAlignment = Alignment.Center) {
            // A long word grows smaller, down to 80 %, before it is cut.
            BasicText(label, style = Theme.listTitle.copy(fontSize = TvMenuMetric.label, fontWeight = FontWeight.SemiBold,
                          color = if (segment && !on && !lit) Theme.fontQuiet else menuInk(lit)),
                      maxLines = 1, overflow = TextOverflow.Ellipsis, autoSize = TextAutoSize.StepBased(TvMenuMetric.label * 0.8f, TvMenuMetric.label, 0.5.sp))
        }
    }
}

@Composable
private fun TvRowView(spec: RowSpec, landing: (String) -> Modifier, act: (TvAct) -> Unit) {
    when (spec) {
        is RowSpec.Value -> TvMenuItem(landing(spec.id), label = spec.label, perform = { act(TvAct.Select(spec.id)) }) { lit ->
            MenuText(spec.label, menuInk(lit), Modifier.weight(1f))
            spec.value?.let { MenuText(it, menuSoft(lit), semibold = false) }
            Symbol(Glyph.AngleRight, TvMenuMetric.arrow, color = menuSoft(lit), strength = Strength.Semibold)
        }
        is RowSpec.Check -> TvMenuItem(landing(spec.id), label = spec.label, gap = TvMenuMetric.glyphGap, perform = { act(TvAct.Select(spec.id)) }) { lit ->
            Box(Modifier.width(TvMenuMetric.checkSlot), contentAlignment = Alignment.Center) {
                if (spec.selected) Symbol(Glyph.Checkmark, TvMenuMetric.glyph, color = menuInk(lit), strength = Strength.Semibold)
            }
            MenuText(spec.label, menuInk(lit), Modifier.weight(1f))
            spec.detail?.let { MenuText(it, menuSoft(lit), size = TvMenuMetric.detail, semibold = false) }
        }
        // The TV says "An" or "Aus" at the row's end, it draws no switch.
        is RowSpec.Toggle -> TvMenuItem(landing(spec.id), label = spec.label, perform = { act(TvAct.Select(spec.id)) }) { lit ->
            MenuText(spec.label, menuInk(lit), Modifier.weight(1f))
            MenuText(translated(if (spec.on) "An" else "Aus"), menuSoft(lit), semibold = false)
        }
        is RowSpec.Capsules -> Column(Modifier.fillMaxWidth().padding(vertical = 7.dp)) {
            MenuText(spec.caption, Theme.fontQuiet, Modifier.padding(start = TvMenuMetric.pad, bottom = TvMenuMetric.chipGap), size = TvMenuMetric.detail, semibold = false)
            // Every choice takes the same share of the row, whatever its word (tvOS `MenuCapsuleRow`).
            Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), horizontalArrangement = Arrangement.spacedBy(TvMenuMetric.chipGap)) {
                spec.items.forEach { i -> MenuChip(i.label, i.id == spec.selected, Modifier.weight(1f).then(landing("${spec.id}:${i.id}"))) { act(TvAct.Capsule(spec.id, i.id)) } }
            }
        }
        is RowSpec.Device -> TvMenuItem(landing(spec.id), label = spec.name, enabled = spec.enabled, gap = TvMenuMetric.glyphGap, perform = { act(TvAct.Select(spec.id)) }) { lit ->
            Symbol(Glyph.Tv, TvMenuMetric.glyph, color = menuInk(lit))
            MenuText(spec.name, menuInk(lit), Modifier.weight(1f))
            if (spec.loading) de.paulherter.swiftly.Spinner(TvMenuMetric.glyph, Theme.accent)
            else if (spec.kind.isNotEmpty()) MenuText(spec.kind, menuSoft(lit), size = TvMenuMetric.detail, semibold = false)
        }
        is RowSpec.Person -> Row(Modifier.fillMaxWidth().height(TvMenuMetric.row).padding(horizontal = TvMenuMetric.pad), verticalAlignment = Alignment.CenterVertically) {
            MenuText(spec.name, Theme.fontText, Modifier.weight(1f))
            MenuText(spec.status, Theme.fontVeryQuiet, size = TvMenuMetric.detail, semibold = false)
        }
        is RowSpec.Action -> TvMenuItem(landing(spec.id), label = spec.label, gap = TvMenuMetric.glyphGap, perform = { act(TvAct.Select(spec.id)) }) { lit ->
            val ink = if (lit) Theme.reason else if (spec.destructive) SwiftlyTokens.Colors.stateWarning.color else Theme.fontText
            CompositionLocalProvider(LocalContentColor provides ink) { spec.symbol?.let { AppIcons(it, TvMenuMetric.glyph.value) } }
            MenuText(spec.label, ink)
        }
        is RowSpec.Section -> Box(Modifier.height(TvMenuMetric.section).padding(horizontal = TvMenuMetric.pad), contentAlignment = Alignment.CenterStart) {
            MenuText(spec.text, Theme.fontQuiet, size = TvMenuMetric.detail)
        }
        // The TV menu builds its specs without a sleep deadline today (no row is produced); the phone shows "noch 14 Min.".
        is RowSpec.SleepLeft -> Unit
        is RowSpec.Hint -> MenuText(spec.text, Theme.fontVeryQuiet, Modifier.padding(horizontal = TvMenuMetric.pad, vertical = 6.dp), size = TvMenuMetric.detail, semibold = false, lines = 4)
        RowSpec.Divider -> Box(Modifier.fillMaxWidth().padding(horizontal = TvMenuMetric.pad, vertical = 4.dp).height(1.dp).background(TvTheme.edge))
    }
}

/**
 * "Zeit anpassen" (tvOS `SwiftlyMenuPanel.stepView`): what the time does, the large value, the two directions as pills and a reset row.
 * The pills are one focus: left / right steps the value, and the pill of the last direction is the lit one.
 */
@Composable
private fun TvStepView(s: StepSpec, landing: Modifier, act: (TvAct) -> Unit) {
    var later by remember { mutableStateOf(true) }
    Column(Modifier.fillMaxWidth().padding(vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(TvMenuMetric.glyphGap)) {
        MenuText(s.caption, Theme.fontQuiet, Modifier.padding(horizontal = TvMenuMetric.pad), semibold = false, lines = 2, align = TextAlign.Center)
        Text(s.value, style = Theme.listTitle.copy(fontSize = TvMenuMetric.readout, fontWeight = FontWeight.Bold), color = Theme.fontText, maxLines = 1)
        FocusArea(landing.fillMaxWidth().semantics { contentDescription = s.value }.onPreviewKeyEvent { e ->
            if (e.type != KeyEventType.KeyDown) false
            else when (e.key) {
                Key.DirectionLeft -> { later = false; act(TvAct.Step(-1)); true }
                Key.DirectionRight -> { later = true; act(TvAct.Step(1)); true }
                else -> false
            }
        }, magnifier = 1f, perform = {}) { lit ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(TvMenuMetric.chipGap)) {
                TvStepPill(s.earlier, lit && !later, Modifier.weight(1f))
                TvStepPill(s.later, lit && later, Modifier.weight(1f))
            }
        }
        if (s.canReset) TvMenuItem(label = s.reset, centre = true, perform = { act(TvAct.Reset) }) { lit ->
            MenuText(s.reset, if (lit) Theme.reason else Theme.fontQuiet)
        }
    }
}

@Composable
private fun TvStepPill(label: String, lit: Boolean, modifier: Modifier) {
    Box(modifier.height(TvMenuMetric.chip).clip(CircleShape).background(if (lit) TvTheme.focusWhite else SwiftlyTokens.Colors.borderHairline.color),
        contentAlignment = Alignment.Center) { MenuText(label, menuInk(lit)) }
}

// MARK: The bar: ONE capsule (Folgen, Untertitel, Einstellungen); Back closes, so no X and no Übergeben on TV


/**
 * **One labelled glass pill of the row under the time bar** (tvOS `SwiftlyPlayerPill`, the TV size): symbol and name, glass at
 * rest, white with dark content when focused. 28 dp high, symbol 14, label 13, pure white on the glass (`text.on-glass`).
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
internal fun TvPlayerPill(glyph: Glyph, label: String, focus: FocusRequester, before: FocusRequester?, after: FocusRequester?,
                          modifier: Modifier = Modifier, perform: () -> Unit) {
    // Explicit left / right order over the row; at either end Left / Right stay put (Cancel), so the row never leaks into the
    // geometric search of Compose.
    FocusArea(modifier.focusRequester(focus).focusProperties {
            left = before ?: FocusRequester.Cancel
            right = after ?: FocusRequester.Cancel
        }, magnifier = TvTheme.focusPillMagnifier, perform = perform) { lit ->
        val ink = if (lit) Theme.reason else de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color
        Row(Modifier.height(TvPlayerPillMetric.height).clip(CircleShape)
                .then(if (lit) Modifier.background(TvTheme.focusWhite) else Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Knopf, CircleShape))
                .padding(start = 12.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Symbol(glyph, TvPlayerPillMetric.glyph, color = ink, strength = Strength.Medium)
            Text(label, style = TvTheme.tile, color = ink, maxLines = 1)
        }
    }
}

internal object TvPlayerPillMetric {
    val height = 28.dp
    val glyph = 14.dp
    /** Room between the pills (`playerControlGap` 8 pt x the TV sheet step 2). */
    val gap = 8.dp
    /** Under the time bar (`PlayerMetric.rowTop` 32 pt) and above the screen edge (`rowBottom` 60 pt). */
    val top = 16.dp
    val bottom = 30.dp
}

/** One entry of the pill row. */
internal class TvPill(val glyph: Glyph, val label: String, val focus: FocusRequester, val perform: () -> Unit)

/** The pill row under the time bar (tvOS `buttonRow`): Folgen / Senderliste, Untertitel & Ton, Einstellungen, from the left. */
@Composable
internal fun TvPlayerPills(pills: List<TvPill>, modifier: Modifier = Modifier,
                           /** What lies right of the last pill (the film player's offer button). */ end: FocusRequester? = null) {
    val order = pills.map { it.focus }
    Row(modifier.focusGroup(), horizontalArrangement = Arrangement.spacedBy(TvPlayerPillMetric.gap), verticalAlignment = Alignment.CenterVertically) {
        pills.forEachIndexed { i, p ->
            TvPlayerPill(p.glyph, p.label, p.focus, order.getOrNull(i - 1), order.getOrNull(i + 1) ?: end, perform = p.perform)
        }
    }
}
