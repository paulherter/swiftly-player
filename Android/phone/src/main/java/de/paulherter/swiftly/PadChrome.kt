package de.paulherter.swiftly

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.layout.widthIn
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.design.parts.LocalSwiftlyTopDisc
import de.paulherter.swiftly.design.parts.SwiftlyLibraryRow
import de.paulherter.swiftly.design.parts.SwiftlyTopBackRest
import de.paulherter.swiftly.design.parts.SwiftlyTopRow
import de.paulherter.swiftly.design.parts.SwiftlySearchField
import de.paulherter.swiftly.design.parts.SwiftlySearchFieldMode
import de.paulherter.swiftly.design.parts.SwiftlyTabBar
import de.paulherter.swiftly.design.parts.SwiftlyTabBarMode
import de.paulherter.swiftly.design.parts.SwiftlyTabItem
import de.paulherter.swiftly.design.parts.SwiftlyTabLook
import de.paulherter.swiftly.design.parts.SwiftlyTabSection
import de.paulherter.swiftly.design.parts.partText
import de.paulherter.swiftly.design.parts.swiftlyZoomPick
import de.paulherter.swiftly.design.parts.swiftlyZoomPicture
import de.paulherter.swiftly.design.parts.swiftlyZoomSource
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.launchProfile

// The tablet's window parts, twin of `Sources/Shared/PadChrome.swift` and the sidebar in `StylePlayer.swift`: the sidebar with the
// areas and the bookmarks under them, and the row at the top of every root page (search field and profile picture). The page frames
// switch to these when the window is wide; below that width the phone's bottom bar and header stand as before.

/** The window is wide: sidebar instead of bottom bar, wide margins, pad-sized tiles (iOS `EnvironmentValues.wide`). */
val LocalWide = compositionLocalOf { false }

/** Width from which a window counts as wide (Compose window size class `Medium`; iOS: a regular horizontal size class). */
private const val WideFromDp = 600

/**
 * Whether the window is wide: a pad whose window is at least [WideFromDp] across, so a pad keeps the sidebar upright as well as sideways
 * (iOS `RootView.wide`: regular size class on a pad). A phone and a TV never are. Follows rotation and split screen (the activity handles size changes itself).
 */
@Composable
fun rememberWide(app: SwiftlyApplication): Boolean {
    val config = LocalConfiguration.current
    return !app.isTv && config.smallestScreenWidthDp >= WideFromDp && config.screenWidthDp >= WideFromDp
}

/** The bookmark whose title page is open on top of [section] at stack depth [depth] (iOS `SidebarMark`): its row stands marked and its page has no way back. */
class SidebarMark(val id: String, val section: Region, val depth: Int) { var armed = false }

/** The page in front hides its way back (a title opened from the sidebar). */
val LocalBackHidden = compositionLocalOf { false }

/** Picks an area from anywhere in the window (the top row's search field opens the Search area). */
val LocalSectionSelect = compositionLocalOf<(Region) -> Unit> { {} }

/** Room between the status bar and the wide layout's top row (the tablet's safe area is taller than the status bar alone). */
val PadTopRowGap = 8.dp

/** Room between the top row and the title line of a wide root page (iOS `Theme.padTitleTop`). */
val PadTitleTop = SwiftlyTopRow.titleTop

/** Extra room under a wide page's title line before its count, chips and grid (measured on the iPad against the title glyphs). */
val PadTitleRowExtra = 2.dp

/** Room above the first card of the split profile's list column, on top of the column pages' shared pull-up under the title. */
val PadProfileListGap = 27.dp

/**
 * The cells of a poster grid: [count] stretching columns on every width, the count from `Theme.columns` (iOS: every title grid is
 * `GridItem(.flexible())` repeated `Theme.columns(usableNow:wide:)` times).
 */
@Suppress("UNUSED_PARAMETER")
fun posterCells(count: Int, wide: Boolean): androidx.compose.foundation.lazy.grid.GridCells = androidx.compose.foundation.lazy.grid.GridCells.Fixed(count)

/** The space between the cells of a poster grid: `Theme.tileSpacing` on every width. */
@Suppress("UNUSED_PARAMETER")
fun posterGap(wide: Boolean): Dp = Theme.tileSpacing

/** Room under the top row on a page without a title line: the first row of the page starts this far below the field. */
val PadTitlelessBottom = 16.dp

/** The sidebar's rows, top to bottom (iOS `Sidebar.padBar`, the same on Mac, Windows and Linux). */
internal fun sidebarRows(liveOn: Boolean, downloads: Boolean, requests: Boolean): List<Region> = buildList {
    add(Region.Start); add(Region.Movies); add(Region.Series)
    if (liveOn) add(Region.LiveTv)
    if (downloads) add(Region.Downloads)
    if (requests) add(Region.Requests)
}

/**
 * Whether the window has its own way to Downloads. Wide: the sidebar's row, there while the switch is on and the account may load ([mayLoad],
 * `Settings.downloadButtonShow`); Live TV has a row of its own and takes nothing away. Narrow: the bar's tab hangs on the switch alone, and Live TV takes
 * its slot. What was loaded before stays reachable from the profile either way.
 */
internal fun downloadsHasEntry(wide: Boolean, switchedOn: Boolean, mayLoad: Boolean, liveOn: Boolean): Boolean =
    if (wide) mayLoad else switchedOn && !liveOn

/**
 * **The sidebar** (iOS `Sidebar.padBar`): Start, Movies, Series, Live TV where the server has it, Downloads while they are switched on and the account may
 * load, Requests while Seerr is connected (an area like the others); under them the bookmarks. Search and the profile stand in the page's top row.
 * What plays elsewhere and the open groups keep their badge at the foot.
 */
@Composable
fun PadSidebar(app: SwiftlyApplication, section: Region, away: Boolean, marked: String?, liveOn: Boolean, select: (Region) -> Unit, open: (Destination) -> Unit,
               modifier: Modifier = Modifier) {
    val rows = sidebarRows(liveOn, app.settings.downloadButtonShow, app.seerrConnected.value)
    val items = rows.map { b ->
        val on = b == section && !away
        SwiftlyTabItem(id = b.name, title = translated(b.title),
            glyph = { Symbol(b.symbol, 24.dp, color = LocalContentColor.current, filled = on) }, identifier = "side-${b.name}")
    }
    // The first row stands where the page's own header starts, under the status bar.
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + PadTopRowGap + Theme.headerTop
    SwiftlyTabBar(
        SwiftlyTabBarMode.Sidebar, listOf(SwiftlyTabSection(items = items)),
        selected = if (away || marked != null || section !in rows) null else section.name,
        modifier = modifier, look = SwiftlyTabLook(accent = Theme.accent, ground = Theme.reason), topInset = top,
        below = if (app.settings.watchlist) { { PadBookmarks(app, marked, open) } } else null,
        select = { id -> select(Region.valueOf(id)) },
        footer = { Box(Modifier.navigationBarsPadding()) { TakeoverCharacter(app, bottom = SwiftlyTokens.Spacing.md.dp) } },
    )
}

/** The row name the bookmarks' covers register under as zoom sources. */
private const val SidebarZoomRow = "sidebar"

/** The bookmarks under the sidebar's rows (iOS `SidebarBookmarks`): the heading opens the whole list, then the newest titles as library rows. */
@Composable
private fun PadBookmarks(app: SwiftlyApplication, marked: String?, open: (Destination) -> Unit) {
    val list = app.watchlist
    val zoom = swiftlyZoomPick()
    LaunchedEffect(app.accountId()) { list.adopt(app.rk) }
    Column(Modifier.padding(horizontal = SwiftlyTokens.Spacing.sm.dp)) {
        Row(
            Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).fillMaxWidth().height(SwiftlyTokens.Size.controlHeight.dp)
                .tapOn { open(Destination("merkliste", translated("Merkliste"), "Merkliste")) }
                .padding(horizontal = SwiftlyTokens.Spacing.sm.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicText(translated("Merkliste"), Modifier.weight(1f),
                style = partText(SwiftlyTokens.TypeScale.labelGroup).copy(color = SwiftlyTokens.Colors.textTertiary.color))
            Symbol(Glyph.AngleRight, 13.dp, color = SwiftlyTokens.Colors.textTertiary.color)
        }
        if (list.items.isEmpty() && !list.loads) {
            BasicText(translated("Noch nichts gemerkt"), Modifier.padding(horizontal = SwiftlyTokens.Spacing.sm.dp).padding(top = SwiftlyTokens.Spacing.xs.dp),
                style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color))
        }
        Column(Modifier.verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            list.items.take(12).forEach { t ->
                // The page grows out of the row's cover, which stays where it is (iOS `SidebarTitle.row`).
                SwiftlyLibraryRow(t.title, padLine(t), onClick = { zoom?.note(SidebarZoomRow, t.id); open(Destination(t.id, t.title, t.type)) }, marked = marked == t.id) {
                    Box(Modifier.fillMaxSize().swiftlyZoomSource(t.id, SidebarZoomRow, stays = true).swiftlyZoomPicture(t.id, SidebarZoomRow)) {
                        TileCover(t.poster, if (t.type == "Series") Glyph.Tv else Glyph.Film)
                    }
                }
            }
        }
    }
}

/** "Film · 2015": the kind and the year under a bookmark's title. */
private fun padLine(t: GridTile): String {
    val kind = when (t.type) {
        "Series" -> translated("Serie"); "Season" -> translated("Staffel"); "Episode" -> translated("Folge")
        "BoxSet" -> translated("Sammlung"); "Playlist" -> translated("Playlist"); else -> translated("Film")
    }
    return listOfNotNull(kind, t.year?.toString()).joinToString(" · ")
}

/** The Search area's own live field in the top row: the term and the focus belong to the page (iOS `PadTopSearch(live:)`). */
class PadSearch(val term: String, val change: (String) -> Unit, val focused: Boolean, val focus: (Boolean) -> Unit, val submit: () -> Unit)

/**
 * **The top row of a wide root page** (iOS `PadTopSearch`): the search field and the profile picture. The field is the entry to the
 * Search area: the first letter typed carries over to its page, which takes the focus and goes on from there. On the Search area the
 * row holds the live field itself ([live]), with "Abbrechen" beside it while it has the focus.
 *
 * At its start the way back: [back] on a pushed page, on a root page the same disc at rest. [action]: what the page adds before the picture (share).
 */
@Composable
fun PadTopSearch(app: SwiftlyApplication, openSearch: () -> Unit, open: (Destination) -> Unit, live: PadSearch? = null,
                 back: (() -> Unit)? = null, action: (@Composable () -> Unit)? = null) {
    var typed by remember { mutableStateOf("") }
    var opened by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().height(SwiftlyTopRow.height),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTopRow.gap), verticalAlignment = Alignment.CenterVertically,
    ) {
        // The row's place is fixed: a page opened from the sidebar's bookmarks has its way back too.
        if (back != null) CompositionLocalProvider(LocalBackHidden provides false, LocalSwiftlyTopDisc provides true) { PageBack(back) }
        else SwiftlyTopBackRest({ Symbol(Glyph.AngleLeft, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = Strength.Semibold) })
        Box(Modifier.weight(1f)) {
            SwiftlySearchField(live?.term ?: typed, { new ->
                if (live != null) live.change(new)
                else {
                    // Fast typing reaches this field again before the Search page has taken over: every letter goes on into the
                    // term, and the page is opened once (a second call would count as a second tap on the tab and close it).
                    typed = new; app.search.term = new
                    if (new.isNotEmpty() && !opened) { opened = true; openSearch() }
                }
            }, translated("Filme, Serien und Folgen"), translated("Eingabe löschen"),
                icon = { Symbol(Glyph.Magnifier, 17.dp, color = LocalContentColor.current) },
                clearIcon = { Symbol(Glyph.CrossCircleFilled, 17.dp, color = LocalContentColor.current) },
                mode = SwiftlySearchFieldMode.Floating,
                focused = live?.focused ?: false, onFocusedChange = { live?.focus?.invoke(it) }, onSubmit = { live?.submit?.invoke() })
        }
        if (live != null && (live.focused || live.term.isNotEmpty())) {
            BasicText(translated("Abbrechen"), Modifier.tapOn { live.change(""); live.focus(false) },
                style = partText(SwiftlyTokens.TypeScale.labelField).copy(color = Theme.accent))
        }
        if (action != null) CompositionLocalProvider(LocalSwiftlyTopDisc provides true) { action() }
        // No account picture flies in the wide layout: only the phone's header reports a landing spot (iOS `ProfileTarget`).
        LaunchedEffect(Unit) { AccountSwitchTransition.dropTarget() }
        Box(Modifier.size(PadAvatar).launchProfile().tapOn { open(Destination("profil", translated("Profil"), "Profil")) }) {
            ProfileImage(app, PadAvatar)
            val moved = LocalDownloadsMoved.current
            if (moved > 0) de.paulherter.swiftly.design.parts.SwiftlyBadge(
                de.paulherter.swiftly.design.parts.SwiftlyBadgeKind.Counter, moved.toString(),
                Modifier.align(Alignment.TopEnd).offset(11.dp, (-7).dp), fill = Theme.accent, compact = true)
        }
    }
}

/** The profile picture is as tall as the row it stands in. */
private val PadAvatar = SwiftlyTopRow.height

/** What the window's top row needs on a pushed page: the pages beside the sidebar carry it, covers and place sheets do not (`null`). */
class PushedTop(val app: SwiftlyApplication, val openSearch: () -> Unit, val open: (Destination) -> Unit)
val LocalPushedTop = compositionLocalOf<PushedTop?> { null }

/** **The window's top row on a page with a way back** (iOS `PageTop`): the root pages' row, in the same place, with a working arrow. */
@Composable
internal fun PageTop(top: PushedTop, back: () -> Unit, action: (@Composable () -> Unit)? = null) =
    PadTopSearch(top.app, top.openSearch, top.open, back = back, action = action)


/** The title page's text column: 420 wide in the wide layout (`titleColumn(wide:)`). */
fun Modifier.titleColumn(wide: Boolean): Modifier = if (wide) widthIn(max = Theme.formWidth) else this

/** The play button and action row as one block: half the reading column in the wide layout (`titleActionBlock(wide:)`). */
fun Modifier.titleActionBlock(wide: Boolean): Modifier = if (wide) widthIn(max = Theme.readWidth * 0.5f) else this

/** Running content stops at the reading width in the wide layout (`readColumn(wide:inset:)`); `inset` is padding inside the frame. */
fun Modifier.readColumn(wide: Boolean, inset: Dp = 0.dp): Modifier = if (wide) widthIn(max = Theme.readWidth + inset * 2) else this
