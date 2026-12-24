package de.paulherter.swiftly

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import androidx.compose.ui.zIndex
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook
import de.paulherter.swiftly.design.parts.SwiftlyMenuAction
import de.paulherter.swiftly.design.parts.SwiftlyMenuCapsule
import de.paulherter.swiftly.design.parts.SwiftlyMenuFooterButton
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelView
import de.paulherter.swiftly.design.parts.SwiftlyMenuNavigator
import de.paulherter.swiftly.design.parts.SwiftlyMenuRowSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuSegmentsSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuStepSpec
import de.paulherter.swiftly.design.parts.SwiftlyPlayerFullMenu
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuLevel
import de.paulherter.swiftly.rustcore.PlayerMenuTrackTab
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

// **The player's menus as one full-screen glass** (iOS `PlayerOptionsLayer`, `Sources/Shared/PlayerMenuLayer.swift`, sheet mode):
// Untertitel & Ton, Einstellungen and Übergeben an are the part `SwiftlyPlayerFullMenu` with different content. The core's pages
// still become levels through `PlayerMenuSpecs` (the TV player builds on the same); this maps a level to the part's level spec and
// carries the presses out as the old box did. The season list stays the anchored box (`PlayerSeasonMenu`).

private fun level(id: String) = id.removePrefix("l").toIntOrNull() ?: 0

private fun RowSpec.part(): SwiftlyMenuRowSpec = when (this) {
    is RowSpec.Value -> SwiftlyMenuRowSpec.Value(id, label, value)
    is RowSpec.Check -> SwiftlyMenuRowSpec.Check(id, label, detail, selected)
    is RowSpec.Toggle -> SwiftlyMenuRowSpec.Toggle(id, label, on)
    is RowSpec.Capsules -> SwiftlyMenuRowSpec.Capsules(id, caption, items.map { SwiftlyMenuCapsule(it.id, it.label) }, selected, compact)
    is RowSpec.Device -> SwiftlyMenuRowSpec.Device(id, name, kind, loading, enabled)
    is RowSpec.Person -> SwiftlyMenuRowSpec.Person(name, status)
    is RowSpec.Action -> SwiftlyMenuRowSpec.Action(id, label, symbol, destructive)
    is RowSpec.Section -> SwiftlyMenuRowSpec.Section(text)
    is RowSpec.Hint -> SwiftlyMenuRowSpec.Hint(text)
    is RowSpec.SleepLeft -> SwiftlyMenuRowSpec.SleepRemaining(deadlineMs)
    RowSpec.Divider -> SwiftlyMenuRowSpec.Divider
}

internal fun Built.part(id: String): SwiftlyMenuLevelSpec = SwiftlyMenuLevelSpec(
    id = id, backTitle = spec.backTitle,
    segments = spec.segmentSelected?.takeIf { spec.segments.isNotEmpty() }?.let { sel ->
        SwiftlyMenuSegmentsSpec(spec.segments.map { SwiftlyMenuCapsule(it.id, it.label) }, sel, spec.search)
    },
    rows = spec.rows.map { it.part() },
    step = spec.step?.let { SwiftlyMenuStepSpec(it.value, it.caption, it.earlier, it.later, -1, 1, it.reset, it.canReset) },
    fixedRows = spec.fixedRows.map { it.part() },
    footer = spec.footer.map { f ->
        val symbol = when (actions[f.id]) {
            is PlayerMenuAction.LockScreen -> "lock.fill"
            is PlayerMenuAction.ReportProblem -> "exclamationmark.triangle"
            else -> "person.2.fill"
        }
        SwiftlyMenuFooterButton(f.id, f.label, symbol, f.quiet)
    },
)

/** Aussehen: the width of the settings and of the example (iOS `PlayerOptionsLayer.pageWidth`). */
private const val LOOK_HALF = 360

/** The word in the sheet's header (iOS `sheetTitle`). */
private fun sheetTitle(kind: MenuKind): String? = when (kind) {
    MenuKind.Tracks -> translated("Untertitel & Ton")
    MenuKind.Settings -> translated("Einstellungen")
    MenuKind.Handoff -> translated("Übergeben an")
    MenuKind.Folgen -> null
    MenuKind.Seasons -> translated("Staffel")
}

/** The menus of the bar's buttons, full screen. Seasons are not drawn here. */
@Composable
internal fun PlayerSheetMenus(session: PlayerMenuSession, menus: () -> PlayerMenus, canReport: Boolean, canLock: Boolean,
                              press: (PlayerMenuAction) -> Unit, sleepDeadlineMs: () -> Long? = { null },
                              subtitleLook: () -> String = { "" }) {
    val kind = session.kind
    // Closing keeps it mounted while the glass fades (the part fades the content itself), then the session lets go.
    LaunchedEffect(session.isOpen, kind) {
        if (!session.isOpen && kind != null && kind != MenuKind.Seasons) { delay(450); session.finished() }
    }
    if (kind == null || kind == MenuKind.Seasons) return
    val navigator = remember { SwiftlyMenuNavigator() }
    // The part's navigator follows the session's stack: one id per pushed level.
    val depth = session.stack.size
    LaunchedEffect(depth, kind) {
        while (navigator.path.size > depth - 1 && navigator.path.isNotEmpty()) navigator.pop()
        while (navigator.path.size < depth - 1) navigator.push("l${navigator.path.size + 1}")
    }
    fun built(index: Int): Built? {
        val lv = session.stack.getOrNull(index) ?: return null
        return PlayerMenuSpecs(menus(), session.tab, session.handoffBusy, canReport, canLock, sleepDeadlineMs(), headed = true).build(lv, index == 0)
    }
    fun act(index: Int, action: SwiftlyMenuAction) {
        val b = built(index) ?: return
        fun doPress(id: String) { b.actions[id]?.let { a -> if (a is PlayerMenuAction.Open) session.push(a.level) else press(a) } }
        when (action) {
            SwiftlyMenuAction.Back -> session.back()
            is SwiftlyMenuAction.Segment -> session.tab = if (action.id == "audio") PlayerMenuTrackTab.AUDIO else PlayerMenuTrackTab.SUBTITLES
            is SwiftlyMenuAction.Select -> doPress(action.id)
            SwiftlyMenuAction.Search -> doPress("search")
            is SwiftlyMenuAction.Capsule -> doPress("${action.id}:${action.item}")
            is SwiftlyMenuAction.Step -> doPress(if (action.ms < 0) "earlier" else "later")
            SwiftlyMenuAction.Reset -> doPress("reset")
            is SwiftlyMenuAction.Footer -> doPress(action.id)
            is SwiftlyMenuAction.Toggle -> doPress(action.id)
        }
    }
    CompositionLocalProvider(LocalSwiftlyMenuLook provides rememberPlayerMenuLook()) {
      androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxSize().zIndex(6f)) {
        SwiftlyPlayerFullMenu(
            isOpen = session.isOpen, navigator = navigator, close = { session.close() }, back = { session.back() },
            contentKey = kind.name, title = sheetTitle(kind),
            levelTitle = { id -> built(level(id))?.spec?.backTitle },
            closeLabel = translated("Schließen"),
            // Android TV: no X and no back circle (Back closes or goes back), the content in the middle of the height.
            remote = LocalSheetTv.current,
            // Untertitel & Ton and Einstellungen are the two hand-built sheets (`PlayerSheetViews.kt`, twin of `PlayerMenuSheets.swift`);
            // every other root and every pushed level stays the menu part's.
            root = {
                val onAction: (PlayerMenuAction) -> Unit = { a -> if (a is PlayerMenuAction.Open) session.push(a.level) else press(a) }
                if (session.stack.firstOrNull() is PlayerMenuLevel.Tracks) PlayerTracksSheet(menus().tracks, onAction, session)
                else if (session.stack.firstOrNull() == PlayerMenuLevel.Options) PlayerSettingsSheet(menus(), canReport, session, onAction)
                else built(0)?.let { b -> SwiftlyMenuLevelView(b.part("l0"), { act(0, it) }) }
            },
            pushed = { id ->
                built(level(id))?.let { b ->
                    // Android TV: a pushed page is the TV menu's level view (its rows take the remote's focus), as on tvOS the sheet
                    // shows the same pages with the TV's focus; the header carries the back title.
                    val tvLevel = LocalSheetTvLevel.current
                    val list = @Composable {
                        if (tvLevel != null) tvLevel(b.spec.copy(backTitle = null)) { act(level(id), it) }
                        else SwiftlyMenuLevelView(b.part(id), { act(level(id), it) })
                    }
                    if (tvLevel != null) {
                        TvSheetPage(session.stack.getOrNull(level(id)) == PlayerMenuLevel.SubtitleLook, subtitleLook, list)
                        return@let
                    }
                    // **Aussehen in the player sheet: the settings on the left, the example on the right** (iOS
                    // PlayerMenuLayer.swift:141-147): the settings page's preview, fed by the look the player holds.
                    if (session.stack.getOrNull(level(id)) == PlayerMenuLevel.SubtitleLook) {
                        val metrics = androidx.compose.ui.platform.LocalContext.current.resources.displayMetrics
                        val previewHeight = (minOf(metrics.widthPixels, metrics.heightPixels) / metrics.density).dp
                        // iOS `levelView`: the pair stands in the middle of the sheet, the settings and the example each at most 360 wide.
                        val gap = SwiftlyTokens.Spacing.blockGap.dp
                        androidx.compose.foundation.layout.Row(androidx.compose.ui.Modifier.fillMaxWidth().padding(horizontal = gap),
                            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(gap, androidx.compose.ui.Alignment.CenterHorizontally)) {
                            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(LOOK_HALF.dp)) { list() }
                            SubtitlePreview(SubtitleFacts.of(subtitleLook(), false), previewHeight,
                                            androidx.compose.ui.Modifier.weight(1f, fill = false).widthIn(max = LOOK_HALF.dp), cornerRadius = Theme.cornerArea)
                        }
                    } else {
                        // iOS PlayerMenuLayer.swift:154: every other pushed page is one list of the menu width in the middle of the sheet.
                        androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.TopCenter) {
                            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(de.paulherter.swiftly.design.parts.SwiftlyMenuMetric.width.dp)) { list() }
                        }
                    }
                }
            },
        )
      }
    }
}

/** Android TV: draws a pushed level of the sheet with the TV menu's rows (set by the TV player's menu layer). */
internal val LocalSheetTvLevel = androidx.compose.runtime.staticCompositionLocalOf<
    (@Composable (LevelSpec, (de.paulherter.swiftly.design.parts.SwiftlyMenuAction) -> Unit) -> Unit)?> { null }

/**
 * Android TV, tvOS `PlayerMenuLayer.levelView`: a pushed page is one list in the middle of the sheet; Aussehen stands as the
 * settings and the example side by side, both centred in the height between the title band and an equal band below, the example
 * text 1.4 times its true share of the screen.
 */
@Composable
private fun TvSheetPage(look: Boolean, subtitleLook: () -> String, list: @Composable () -> Unit) {
    val pageWidth = 380.dp
    if (!look) {
        androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.TopCenter) {
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(pageWidth)) { list() }
        }
        return
    }
    val screen = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp.dp
    // The example is a small screen: its text is the real size times the example's share of the screen width (380 of 960), times 1.4.
    val textScale = pageWidth.value / 960f * 1.4f
    androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.fillMaxWidth().height(screen - 183.dp),
        contentAlignment = androidx.compose.ui.Alignment.Center) {
        androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically,
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(de.paulherter.swiftly.design.SwiftlyTokens.Spacing.blockGap.dp)) {
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(460.dp)) { list() }
            SubtitlePreview(SubtitleFacts.of(subtitleLook(), true), screen * textScale, androidx.compose.ui.Modifier.width(pageWidth),
                            cornerRadius = Theme.cornerArea)
        }
    }
}
