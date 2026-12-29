package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.border
import de.paulherter.swiftly.shared.DesignTokens
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.graphics.graphicsLayer
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.produceState
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.offset
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyChip
import de.paulherter.swiftly.design.parts.SwiftlySegmented
import de.paulherter.swiftly.design.parts.SwiftlySegmentedItem
import de.paulherter.swiftly.design.parts.SwiftlyRefreshable
import de.paulherter.swiftly.design.parts.rememberSwiftlyFling
import de.paulherter.swiftly.design.parts.swiftlyPressFeedback
import de.paulherter.swiftly.rustcore.LiveActivation
import de.paulherter.swiftly.rustcore.LiveFailure
import de.paulherter.swiftly.rustcore.LivePageNotice
import de.paulherter.swiftly.rustcore.LivePageNoticeAction
import de.paulherter.swiftly.rustcore.LivePageNoticeKind
import de.paulherter.swiftly.rustcore.LivePageTroubleKind
import de.paulherter.swiftly.rustcore.LiveChannelGroup
import de.paulherter.swiftly.design.parts.SwiftlySkeletonGrid
import de.paulherter.swiftly.design.parts.SwiftlySkeletonRows
import de.paulherter.swiftly.design.parts.SwiftlySkeletonRowKind
import de.paulherter.swiftly.design.parts.SwiftlyPressMenu
import de.paulherter.swiftly.design.parts.SwiftlyPressMenuShape
import de.paulherter.swiftly.design.parts.SwiftlyMenuEntry
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import de.paulherter.swiftly.rustcore.LivePageState
import de.paulherter.swiftly.rustcore.LiveCellDetail
import de.paulherter.swiftly.rustcore.LiveCellKind
import de.paulherter.swiftly.rustcore.LiveChannelAction
import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveEditEntry
import de.paulherter.swiftly.rustcore.LiveListView
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

/**
 * **The Live TV tab (phone)**, twin of `Sources/Shared/LiveTVView.swift` (iPhone): the core decides every state, row, group
 * title and word; this draws the channel list (portrait) or the guide grid (landscape) and forwards intents. No bars, no
 * LIVE badge: the time left is the core's text. "Programm", a channel's page and "Sender bearbeiten" are pages of the tab's stack.
 */
@Composable
fun LiveTvPage(app: SwiftlyApplication, open: (Destination) -> Unit = {}, onTune: () -> Unit) {
    // A narrow window of a wide device gets the list, not the guide grid (iOS `tightGuide`: the page's own width, not the device's).
    BoxWithConstraints(Modifier.fillMaxSize()) {
        LiveTvPageBody(app, open, onTune, tight = LocalWide.current && maxWidth < SwiftlyTokens.Size.guideGridMinWidth.dp)
    }
}

@Composable
private fun LiveTvPageBody(app: SwiftlyApplication, open: (Destination) -> Unit, onTune: () -> Unit, tight: Boolean) {
    val store = rememberLiveStore(app)
    if (store == null) { Box(Modifier.fillMaxSize().background(Theme.reason)); return }
    KeepLiveOpen(store)
    val guide = { open(Destination("liveprogramm", translated("Programm"), "LiveProgramm")) }
    val program: (String) -> Unit = { id -> open(Destination(id, store.row(id)?.channel?.name.orEmpty(), "LiveSender")) }
    val edit = { open(Destination("livesenderbearbeiten", translated("Sender bearbeiten"), "LiveSenderBearbeiten")) }
    // Tuning a channel opens the player screen (its own activity, so the system can shrink it into the small window).
    val tune: (String) -> Unit = { id -> store.select(id); onTune() }
    val info: (LiveCellDetail) -> Unit = { d -> liveDetailShow(app, store, d, tune) }
    val margin = Theme.margin(false)
    val landscape = LocalConfiguration.current.let { it.screenWidthDp > it.screenHeightDp }
    val guideScroll = rememberScrollState()
    val days = { liveDaysShow(app, store) }
    /** The time chip on screen in the portrait list (`null` = "Jetzt"); the tick's UTC ms from the core's ruler. */
    var slot by rememberSaveable { mutableStateOf<Long?>(null) }

    val wide = LocalWide.current && !tight
    TabStillEffect { slot = null }
    if (wide) {
        // **The wide window's guide is a root page** (iOS `gridPage`): the top row (field and picture) is its header, the group chips and the
        // day under it, the grid as its content.
        val glow = store.channelRows.firstOrNull()?.channel?.logo?.url ?: StartGlow.image
        TabPage(app, translated("Live TV"), { 0f }, open, glowImage = glow, titleless = true,
            below = { _ ->
                Column {
                    Row(Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).bleed(Theme.margin(true)).horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())
                            .padding(horizontal = Theme.margin(true)).heightIn(min = SwiftlyTokens.Size.chipHeight.dp),
                        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
                        store.groups.forEach { g -> GroupChip(store, g) }
                        val day = store.shownDay?.title
                        // iOS `dayChip`: the day chip stands only when there is more than one day to choose.
                        if (day != null && store.days.size > 1) SwiftlyChip(day, days, icon = { Symbol(Glyph.Calendar, LiveChipGlyph, color = LocalContentColor.current) })
                    }
                    Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { Banner(store, 0.dp) }
                }
            }) { headerDp ->
            Column(Modifier.fillMaxSize().padding(top = headerDp)) {
                when (store.listView) {
                    LiveListView.Idle, LiveListView.Loading -> SwiftlySkeletonGrid(translated("Wird aktualisiert"), Modifier.padding(start = Theme.margin(true)),
                        tileCorner = Theme.corner.value, fill = Theme.area)
                    LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed -> Notice(app, store, edit)
                    else -> PortraitGuide(store, guideScroll, tune, info, program, edit, portrait = false)
                }
            }
        }
    } else if (landscape && !LocalWide.current) {
        // The guide grid: its own full-screen layout with one slim top bar (iOS shows the grid as a pushed subpage, the phone never turns for it).
        Column(Modifier.fillMaxSize().background(Theme.reason).statusBarsPadding()) {
            LandscapeTopBar(store, guideScroll, days)
            Banner(store, margin)
            when (store.listView) {
                LiveListView.Idle, LiveListView.Loading -> Skeleton()
                LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed -> Notice(app, store, edit)
                else -> SwiftlyRefreshable({ store.refreshAll() }, 0.dp) { GuideGrid(store, guideScroll, tune, info, program, edit) }
            }
        }
    } else {
        // **The portrait list is a `TabPage`** like Start and Search (iOS `listPage`): the title row and the page's fixed rows (group
        // chips, time rail, status line) in the frame's header, the channels as its content.
        val list = androidx.compose.foundation.lazy.rememberLazyListState()
        ToTopEffect(list)
        TopWithEveryGroup(list, store.activeGroup)
        val density = LocalDensity.current
        val offset by remember { derivedStateOf { if (list.firstVisibleItemIndex > 0) 100f else list.firstVisibleItemScrollOffset / density.density } }
        // The header carries chips, time rail and status line: the top veil hangs down over them by their height, at least `xl`
        // (iOS `swiftlyTopVeilReach`), so the rows of the list do not read through the chips.
        var belowHeight by remember { mutableStateOf(0.dp) }
        val belowDensity = LocalDensity.current
        androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyTopVeilReach provides maxOf(SwiftlyTokens.Spacing.xl.dp, belowHeight)) {
        TabPage(app, translated("Live TV"), { offset }, open, glowImage = store.channelRows.firstOrNull()?.channel?.logo?.url ?: StartGlow.image,
            // No control in the header (iOS `trailing: { EmptyView() }`): channels and programmes are found by the Search page;
            // "Sender bearbeiten" is in the long-press menu of a channel.
            below = { _ ->
                Column(Modifier.onSizeChanged { belowHeight = with(belowDensity) { it.height.toDp() } }) {
                    if (store.groups.isNotEmpty() && !store.noChannelsToChoose) {
                        Row(Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).bleed(margin).horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())
                                .padding(horizontal = margin).heightIn(min = SwiftlyTokens.Size.chipHeight.dp),
                            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
                            // The first chip opens the full guide grid as a subpage (iOS `chips(gridChip: true)`, `square.grid.2x2`).
                            SwiftlyChip(translated("Programm"), guide,
                                icon = { Symbol(Glyph.Grid, LiveChipGlyph, color = LocalContentColor.current) })
                            store.groups.forEach { g -> GroupChip(store, g) }
                        }
                    }
                    // While the groups are not known the chips' room stands already, so nothing under them moves.
                    else if (store.listView.let { it is LiveListView.Idle || it is LiveListView.Loading })
                        Spacer(Modifier.height((SwiftlyTokens.Spacing.md + SwiftlyTokens.Size.chipHeight).dp))
                    if (store.page is LivePageState.Rows) {
                        TimeRail(store, slot, Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { slot = it }
                    }
                    if (store.page is LivePageState.Rows) Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { Banner(store, 0.dp) }
                }
            }) { headerDp ->
            when (val v = store.listView) {
                LiveListView.Idle, LiveListView.Loading -> Box(Modifier.padding(top = headerDp)) { Skeleton() }
                LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed ->
                    Box(Modifier.padding(top = headerDp)) { Notice(app, store, edit) }
                else -> {
                    // Pull to refresh: the core's own guide + channel refresh (`refreshAll`), the same as the "Aktualisieren" text. It only
                    // asks; the status line says when the answer is there.
                    SwiftlyRefreshable({ store.refreshAll() }, headerDp) {
                        ChannelList(store, slot, headerDp, list, tune, info, program, edit)
                    }
                }
            }
        }
        }
    }

}

/** The store the pages last stood on: a page opened from another starts with it in its first frame. */
private var liveStoreShown: Pair<String, LiveStore>? = null

@Composable
private fun rememberLiveStore(app: SwiftlyApplication): LiveStore? {
    val account = app.accountId()
    var store by remember(account) { mutableStateOf(liveStoreShown?.takeIf { it.first == account }?.second) }
    // Built off the composition: its state objects must not be born inside a composition snapshot that can be discarded (crash on rotation).
    LaunchedEffect(account) {
        store = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) }?.also { liveStoreShown = account to it }
    }
    return store
}

/** Tells the core while the page around it shows channels under the name [place] (iOS `showsChannelList`); a page that is not in front is not composed. */
@Composable
internal fun ChannelListInSight(store: LiveStore?, place: String) {
    DisposableEffect(store, place) {
        store?.listInSight(place, true)
        onDispose { store?.listInSight(place, false) }
    }
}

private val liveHolders = java.util.WeakHashMap<LiveStore, Int>()

/** The store is live while any page of Live TV is on screen: the page below leaves the composition while another stands on it. */
@Composable
private fun KeepLiveOpen(store: LiveStore) {
    DisposableEffect(store) {
        val before = liveHolders[store] ?: 0
        liveHolders[store] = before + 1
        if (before == 0) { store.startObserving(); store.open() }
        onDispose {
            val left = (liveHolders[store] ?: 1) - 1
            if (left > 0) liveHolders[store] = left else { liveHolders.remove(store); store.close() }
        }
    }
}

/** A programme in the app's own sheet (strong dim, handle, card), the same one every other page opens. */
private fun liveDetailShow(app: SwiftlyApplication, store: LiveStore, d: LiveCellDetail, tune: (String) -> Unit) {
    val progress = if (d.airing) store.row(d.channelId)?.progress else null
    app.sheet.value = SheetRequest("", emptyList(), null, heading = false,
        content = { close -> DetailSheet(d, progress) { tune(d.channelId); close() } }, select = {})
}

/**
 * "Programm": the guide as a page of its own over the list (iOS LiveTVView.swift `navigationDestination` + `Subpage(title: "Programm")`).
 * It runs on the window's black (the iPhone shot measures 0,0,0 under the guide). The phone never turns for it.
 */
@Composable
internal fun LiveGuidePage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    val store = rememberLiveStore(app)
    Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color)) {
        Subpage(PushedTitle(translated("Programm"), back), { 0f }) { headerDp ->
            if (store != null) {
                KeepLiveOpen(store)
                val tune: (String) -> Unit = { id -> store.select(id); openPlayerInLiveMode(context) }
                Column(Modifier.fillMaxSize().padding(top = headerDp)) {
                    PortraitGuide(store, rememberScrollState(), tune, { liveDetailShow(app, store, it, tune) },
                                  { id -> open(Destination(id, store.row(id)?.channel?.name.orEmpty(), "LiveSender")) },
                                  { open(Destination("livesenderbearbeiten", translated("Sender bearbeiten"), "LiveSenderBearbeiten")) })
                }
            }
        }
    }
}

/** How far [list] has scrolled, as far as a header asks (dp). */
@Composable
private fun headerWay(list: LazyListState): () -> Float {
    val density = LocalDensity.current.density
    return remember(list, density) { { if (list.firstVisibleItemIndex > 0) 100f else list.firstVisibleItemScrollOffset / density } }
}

/** A channel's own page (iOS `LiveChannelPage`): the app's back arrow and the channel's name, over the list or the guide. */
@Composable
internal fun LiveChannelPage(app: SwiftlyApplication, target: Destination, back: () -> Unit) {
    val context = LocalContext.current
    val store = rememberLiveStore(app)
    val list = rememberLazyListState()
    Subpage(PushedTitle(target.name, back), headerWay(list), rest = list) { headerDp ->
        if (store != null) {
            KeepLiveOpen(store)
            val tune: (String) -> Unit = { id -> store.select(id); openPlayerInLiveMode(context) }
            ChannelPage(store, target.id, headerDp, list, tune) { liveDetailShow(app, store, it, tune) }
        }
    }
}

/** What "Sender bearbeiten" shows: it opens from the settings too, without the Live TV page before it (Apple `LiveEditShows`, F-222). */
internal sealed interface LiveEditShows {
    data object Loading : LiveEditShows
    data object Channels : LiveEditShows
    /** The server has no channel: the core's words and its way out. */
    data class Empty(val notice: LivePageNotice) : LiveEditShows
    /** [cause] in the words [PageFailure] reads. */
    data class Failed(val cause: String) : LiveEditShows
}

/** [page] is the core's page state of the channel list. A list that is there stays, also when a later refresh failed. */
internal fun liveEditShows(page: LivePageState?, hasChannels: Boolean): LiveEditShows = when {
    hasChannels -> LiveEditShows.Channels
    page is LivePageState.Empty && page.notice.kind == LivePageNoticeKind.NO_CHANNELS -> LiveEditShows.Empty(page.notice)
    page is LivePageState.Offline -> LiveEditShows.Failed(liveFailureWord(page.trouble.kind))
    page is LivePageState.Error -> LiveEditShows.Failed(liveFailureWord(page.trouble.kind))
    else -> LiveEditShows.Loading
}

/** "Sender bearbeiten" (iOS `LiveEditChannels`): one switch per channel in the app's settings rows, the number under the name. */
@Composable
internal fun LiveEditPage(app: SwiftlyApplication, back: () -> Unit) {
    val store = rememberLiveStore(app)
    val list = rememberLazyListState()
    Subpage(PushedTitle(translated("Sender bearbeiten"), back), headerWay(list), rest = list) { headerDp ->
        if (store != null) {
            KeepLiveOpen(store)
            when (val shows = liveEditShows(store.page, store.editList.isNotEmpty())) {
            LiveEditShows.Loading -> Box(Modifier.padding(top = headerDp)) { Skeleton() }
            is LiveEditShows.Empty -> Box(Modifier.fillMaxSize().padding(top = headerDp)) { LiveNoticePage(store, shows.notice) {} }
            is LiveEditShows.Failed -> Box(Modifier.fillMaxSize().padding(top = headerDp)) { PageDisruption(app, shows.cause) { store.refreshAll() } }
            LiveEditShows.Channels -> LazyColumn(Modifier.fillMaxSize(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list, contentPadding = androidx.compose.foundation.layout.PaddingValues(
                top = headerDp + SwiftlyTokens.Spacing.sm.dp, bottom = Theme.stripHeight + 12.dp + LocalHeaderRestRoom.current)) {
                item {
                    CardView {
                        val lines: List<LiveEditEntry> = store.editList
                        lines.forEachIndexed { i, entry ->
                            if (i > 0) SeparatorLine()
                            EditLine(store, entry.channel, entry.shown)
                        }
                    }
                }
            }
            }
        }
    }
}

/**
 * The guide's state in one quiet line under the time row: the core's `LivePageRows.status` (text and the refresh label), as iOS
 * `statusLine` reads it. Nothing of its own here: the line says only what the core's rule says.
 */
@Composable
private fun Banner(store: LiveStore, margin: androidx.compose.ui.unit.Dp) {
    val quiet = Theme.small
    val status = (store.page as? LivePageState.Rows)?.page?.status
    Row(Modifier.padding(horizontal = margin), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
        // The line's height is reserved while there is no text yet, so the rows below do not jump when it arrives (iOS `statusLine`:
        // a hidden " " in the small font).
        Text(" ", style = quiet, modifier = Modifier.width(0.dp))
        if (status != null) {
            Text(status.text, color = Theme.fontQuiet, style = quiet)
            status.refreshLabel?.let { Text(it, color = Theme.font, style = quiet, modifier = Modifier.tapOn { store.refreshAll() }) }
        }
    }
}

/** "Title · Episode" when the episode has its own name (iOS `liveProgrammeName`, LiveTVView.swift:672-676). */
internal fun liveProgrammeName(title: String, episode: String?): String {
    val e = episode?.trim().orEmpty()
    return if (e.isEmpty() || e.equals(title, ignoreCase = true)) title else "$title \u00B7 $e"
}

/** The row runs [by] wider than its parent on both sides (the chips scroll from screen edge to screen edge: iOS `.padding(.horizontal, -margin)`). */
internal fun Modifier.bleed(by: androidx.compose.ui.unit.Dp): Modifier = layout { measurable, constraints ->
    val extra = by.roundToPx()
    val placeable = measurable.measure(constraints.offset(horizontal = 2 * extra))
    layout(placeable.width - 2 * extra, placeable.height) { placeable.place(-extra, 0) }
}

/** The channel list before it exists (iOS `SwiftlySkeletonRows(.channel, count: 8)`). */
@Composable
private fun Skeleton() = SwiftlySkeletonRows(SwiftlySkeletonRowKind.Channel, 8, translated("Wird aktualisiert"), fill = Theme.area, edge = Theme.margin(false).value)

/** The whole-page states, in the core's words (iOS `wholePage`): nothing to show, everything hidden, or the server does not answer. */
@Composable
private fun Notice(app: SwiftlyApplication, store: LiveStore, edit: () -> Unit) {
    Box(Modifier.fillMaxSize().padding(bottom = if (LocalWide.current) 0.dp else Theme.stripHeight)) {
        val p = store.page
        val cause = when (p) {
            is LivePageState.Offline -> liveFailureWord(p.trouble.kind)
            is LivePageState.Error -> liveFailureWord(p.trouble.kind)
            else -> (store.listView as? LiveListView.Failed)?.let { liveFailureWord(it.failure) }
        }
        when {
            p is LivePageState.Empty -> LiveNoticePage(store, p.notice, edit)
            p is LivePageState.AllHidden -> LiveNoticePage(store, p.notice, edit)
            cause != null -> PageDisruption(app, cause) { store.refreshAll() }
        }
    }
}

@Composable
private fun LiveNoticePage(store: LiveStore, notice: LivePageNotice, edit: () -> Unit) {
    val act = {
        when (notice.action) {
            LivePageNoticeAction.SHOW_ALL_CHANNELS -> store.group("all")
            LivePageNoticeAction.EDIT_CHANNELS -> edit()
            else -> store.refreshAll()
        }
    }
    EmptyState(if (store.page is LivePageState.AllHidden) Glyph.EyeSlash else Glyph.Tv, notice.title, notice.text,
        primaryButton = if (notice.actionQuiet) null else notice.actionLabel to act,
        secondQuietButton = if (notice.actionQuiet) notice.actionLabel to act else null)
}

/** The page's trouble in the words [PageFailure] reads (iOS `LivePageTroubleKind.appTrouble`). */
private fun liveFailureWord(kind: LivePageTroubleKind): String = when (kind) {
    LivePageTroubleKind.UNREACHABLE -> "offline"
    LivePageTroubleKind.UNREADABLE -> "unlesbar"
    LivePageTroubleKind.SERVER -> "server"
}

/** The same words for the list's own failure, while the page's state is missing; the core sorts them alike (`trouble_state`). */
private fun liveFailureWord(failure: LiveFailure): String = when (failure) {
    LiveFailure.OFFLINE -> "offline"
    LiveFailure.UNREADABLE -> "unlesbar"
    else -> "server"
}

/** iOS draws a chip's icon in the chip's own font, so the glyph measures about 14 (iPhone shot), not the 11 of its stroke class. */
private val LiveChipGlyph = 14.dp

/** One channel group as a chip; the favourites carry the star. */
@Composable
private fun GroupChip(store: LiveStore, group: LiveChannelGroup) =
    SwiftlyChip(group.title, { store.group(group.id) }, selected = group.id == store.activeGroup,
        icon = if (group.id == "favourites") ({ Symbol(Glyph.Star, LiveChipGlyph, color = LocalContentColor.current) }) else null)

// ---- list (portrait) ---------------------------------------------------------------------------------------------

/** The long-press menu of one channel: the entries, their words and icons are the core's (`channelMenu`), the same on every system. */
private fun channelMenu(store: LiveStore, row: LiveChannelRow, tune: (String) -> Unit, info: (LiveCellDetail) -> Unit,
                        program: (String) -> Unit, edit: () -> Unit) = SwiftlyPressMenu(SwiftlyPressMenuShape.Small) {
    val id = row.channel.id
    store.channelMenu(row).map { entry ->
        SwiftlyMenuEntry(entry.label, entry.symbol) {
            when (entry.action) {
                LiveChannelAction.TUNE -> tune(id)
                LiveChannelAction.FAVOURITE -> store.toggleFavourite(id)
                LiveChannelAction.INFO -> row.now?.let { now ->
                    store.nowDetail(id) { d -> info(d ?: LiveCellDetail(id, now.title, now.episodeTitle, row.label, row.label, null, null, null, true, row.label, translated("Einschalten"))) }
                }
                LiveChannelAction.PROGRAMME -> program(id)
                LiveChannelAction.HIDE -> store.hide(id)
                LiveChannelAction.EDIT -> edit()
            }
        }
    }
}

@Composable
private fun ChannelList(store: LiveStore, slot: Long?, top: androidx.compose.ui.unit.Dp, listState: androidx.compose.foundation.lazy.LazyListState,
                        tune: (String) -> Unit, info: (LiveCellDetail) -> Unit, program: (String) -> Unit, edit: () -> Unit) {
    val rows = store.channelRows
    val favourites = rows.filter { it.channel.favourite }
    // Design: "Favoriten" / "Alle Sender" only on the all-channels list at "Jetzt" when there are favourites.
    val sectioned = store.activeGroup == "all" && favourites.isNotEmpty() && slot == null
    val others = if (sectioned) rows.filter { !it.channel.favourite } else rows
    // The favourites' rows first, then the others; a row of "Alle Sender" carries its section in the key.
    val keys = remember(rows, sectioned) {
        val top = if (sectioned) favourites.map { it.channel.id } else emptyList()
        val rest = others.map { it.channel.id }
        RowKeys(top + rest, top + if (sectioned) rest.map { "a$it" } else rest)
    }
    val keysNow by rememberUpdatedState(keys)
    ReportVisibleRows(listState, store.activeGroup, { store.rowOrder }, channelOf = { keysNow.channel(it) }, tell = store::visibleRows)
    val lastId = store.lastChannel?.id
    @Composable fun one(row: LiveChannelRow) {
        val menu = channelMenu(store, row, tune, info, program, edit)
        Box(Modifier.pressRowMenu(menu) { tune(row.channel.id) }) { PortraitRow(store, row, slot, row.channel.id == lastId) }
    }
    LazyColumn(Modifier.fillMaxSize(), state = listState, flingBehavior = rememberSwiftlyFling(), contentPadding = androidx.compose.foundation.layout.PaddingValues(top = top, bottom = LocalTabRoom.current)) {
        if (sectioned) item(key = "h-fav") { ListHeader(translated("Favoriten")) }
        if (sectioned) items(favourites.size, key = { keys[it] }) { one(favourites[it]) }
        if (sectioned) item(key = "h-all") { ListHeader(translated("Alle Sender")) }
        items(others.size, key = { keys[it + keys.size - others.size] }) { one(others[it]) }
    }
}

/** The section title of the portrait list ("Favoriten", "Alle Sender"; iOS `LiveListHeader`). */
@Composable
private fun ListHeader(text: String) {
    Text(text, color = Theme.font, style = Theme.rail,
        modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.margin(false)).padding(top = SwiftlyTokens.Spacing.lg.dp, bottom = SwiftlyTokens.Spacing.sm.dp).semantics { heading() })
}

/**
 * The time rail under the group chips: "Jetzt" and the next full hours (the core's ruler ticks, ready text) in the package's
 * segmented control, chip-round (iOS `timeRail`, `AppParts.segments(fill: true, round: true)`). 0 is "Jetzt".
 */
@Composable
private fun TimeRail(store: LiveStore, slot: Long?, modifier: Modifier = Modifier, pick: (Long?) -> Unit) {
    val now = store.window?.window?.now ?: 0L
    val ticks = store.ruler.filter { it.at > now && it.localMinute.toInt() == 0 }.take(5)
    val items = listOf(SwiftlySegmentedItem(0L, translated("Jetzt"))) + ticks.map { SwiftlySegmentedItem(it.at, it.label) }
    SwiftlySegmented(items, slot ?: 0L, { pick(it.takeIf { id -> id != 0L }) }, modifier.fillMaxWidth(), round = true)
}

/** One channel of the portrait list (iOS `LivePortraitRow`): number, logo, title with the time left, progress bar, "Danach"; its line on top. */
@Composable
private fun PortraitRow(store: LiveStore, row: LiveChannelRow, slot: Long?, current: Boolean) {
    val line = Theme.line
    val lineStart = (SwiftlyTokens.Spacing.xl * 5 + SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.xs).dp
    Row(Modifier.fillMaxWidth().heightIn(min = 76.dp).background(if (current) Theme.selected else Color.Transparent)
            .drawWithContent { drawContent(); drawRect(line, Offset(lineStart.toPx(), 0f), Size(size.width - lineStart.toPx(), 1.dp.toPx())) }
            .semantics { contentDescription = row.label },
        verticalAlignment = Alignment.CenterVertically) {
        val small = Theme.footnote.copy(fontFeatureSettings = "tnum")
        // iOS `longNumber`: up to three digits end 8 before the logo; a longer number starts at the page margin instead of left of
        // it, takes half of that gap and gets a little smaller.
        val long = row.channel.number.length > 3
        val margin = Theme.margin(false)
        val room = if (long) 48.dp - margin else 44.dp
        val numberStyle = small.copy(fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal)
        val measurer = androidx.compose.ui.text.rememberTextMeasurer()
        val full = if (long) with(LocalDensity.current) { measurer.measure(row.channel.number, numberStyle, maxLines = 1, softWrap = false).size.width.toDp() } else 0.dp
        val scale = if (full > room) (room / full).coerceAtLeast(0.5f) else 1f
        if (long) Spacer(Modifier.width(margin))
        Text(row.channel.number, color = if (current) Theme.font else Theme.fontVeryQuiet, textAlign = TextAlign.End, maxLines = 1, softWrap = false,
            style = numberStyle.copy(fontSize = numberStyle.fontSize * scale), modifier = Modifier.width(room))
        Spacer(Modifier.width((if (long) SwiftlyTokens.Spacing.xs else SwiftlyTokens.Spacing.sm).dp))
        LogoTile(row.channel, 64.dp, 40.dp)
        BoxWithConstraints(Modifier.weight(1f).padding(start = SwiftlyTokens.Spacing.md.dp, end = Theme.margin(false))) {
            // Little room for the text: the title takes two lines and the time left goes under it.
            val tight = maxWidth < SwiftlyTokens.Size.liveRowTightText.dp
            Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                val title = Theme.listTitle
                val now = row.now
                if (slot != null) {
                    val cell = store.airingAt(row.channel.id, slot)
                    val texts by produceState<de.paulherter.swiftly.rustcore.LiveRowTexts?>(null, slot, row.channel.id, store.guideRows.size) { value = store.rowTextsOf(row.channel.id, slot) }
                    if (cell != null) {
                        Text(cell.title, color = Theme.font, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        texts?.rangeText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1) }
                        texts?.afterText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    } else NoData(title, small)
                } else if (now != null) {
                    val name = liveProgrammeName(now.title, now.episodeTitle)
                    val left = row.remainingText
                    if (tight) {
                        Text(name, color = Theme.font, style = title, maxLines = if (left != null) 2 else 1, overflow = TextOverflow.Ellipsis)
                        if (left != null) Text(left, color = Theme.fontVeryQuiet, style = small, maxLines = 1)
                    } else Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                        Text(name, color = Theme.font, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).alignByBaseline())
                        if (left != null) Text(left, color = Theme.fontVeryQuiet, style = small, maxLines = 1, softWrap = false, modifier = Modifier.alignByBaseline())
                    }
                    ProgressBar((row.progress ?: 0f).toDouble().coerceIn(0.0, 1.0), round = true)
                    row.afterText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                } else NoData(title, small)
            }
        }
    }
}

@Composable
private fun NoData(title: androidx.compose.ui.text.TextStyle, small: androidx.compose.ui.text.TextStyle) {
    Text(translated("Keine Programmdaten"), color = Theme.fontQuiet, style = title, maxLines = 1)
    Text(translated("Umschalten geht trotzdem"), color = Theme.fontVeryQuiet, style = small, maxLines = 1)
}

/** One channel: logo (or initials on a hue tile), number, name, what runs now, the time left as text. No bar. */
@Composable
fun ChannelRowView(row: LiveChannelRow) {
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp).semantics { contentDescription = row.label }, verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        LogoTile(row.channel)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val body = Theme.listTitle.copy(fontSize = 14.sp, fontWeight = FontWeight.Normal)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(row.channel.number, color = Theme.fontQuiet, style = body, maxLines = 1, softWrap = false)
                Text(row.channel.name, color = Theme.font, style = body, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            val now = row.now
            if (now != null) {
                Text(now.title, color = Theme.font, style = body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                row.remainingText?.let { Text(it, color = Theme.fontQuiet, style = body, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            } else Text(translated("Keine Programmdaten"), color = Theme.fontQuiet, style = body, maxLines = 1)
            row.afterText?.let { Text(it, color = Theme.fontQuiet, style = body, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        if (row.channel.favourite) Symbol(Glyph.HeartFilled, 14.dp, color = Theme.font)
    }
}

@Composable
fun LogoTile(channel: LiveChannelCard, width: androidx.compose.ui.unit.Dp = 56.dp, height: androidx.compose.ui.unit.Dp = 40.dp) {
    // The logo sits freely on the page, no plate behind it (iOS `LiveLogoImage`: a colour plate was never meant for a real logo);
    // only the initials of a channel without a logo get the quiet surface.
    val logo = channel.logo
    if (logo != null) {
        ServerPicture(logo.url, null, Modifier.size(width, height), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
    } else Box(Modifier.size(width, height).clip(smoothRoundedShape(Theme.corner)).background(Theme.area), contentAlignment = Alignment.Center) {
        Text(channel.initials, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = if (width > 48.dp) 13.sp else 11.sp, fontWeight = FontWeight.SemiBold), maxLines = 1)
    }
}

// ---- grid (landscape) --------------------------------------------------------------------------------------------

private const val DP_PER_MIN = 5
/** The landscape side inset of the design (59 dp) and the channel column (112 dp); the column in the grid is both. */
private const val SIDE_INSET = 59
private const val CHANNEL_COL = 112
private const val STICKY_KEEP_DP = 140

/** Landscape top bar of the design (`lg-top`): title, group chips, the "Jetzt" button while now is out of view, the day button. */
@Composable
private fun LandscapeTopBar(store: LiveStore, scroll: androidx.compose.foundation.ScrollState, openDays: () -> Unit) {
    val window = store.window
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val vwDp = LocalConfiguration.current.screenWidthDp - SIDE_INSET - CHANNEL_COL - SIDE_INSET
    val today = window == null || store.shownDay?.isToday != false
    val nowMin = window?.let { ((it.window.now - it.window.origin) / 60_000L).toInt() } ?: 0
    // Shown when now is scrolled out of the visible part, or when another day is open (design `onScroll`).
    val showNow by remember(window, today) { derivedStateOf {
        if (window == null) false else if (!today) true else {
            val x = with(density) { scroll.value.toDp().value }; val nx = (nowMin * DP_PER_MIN).toFloat()
            !(nx >= x && nx <= x + vwDp)
        }
    } }
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = SIDE_INSET.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(translated("Live TV"), color = Theme.font, style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.headingCategory.size.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.22).sp), maxLines = 1, softWrap = false)
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            store.groups.forEach { g -> GroupChip(store, g) }
        }
        val quick = de.paulherter.swiftly.design.motion<Float>(SwiftlyMotion.Role.Quick)
        val leap = de.paulherter.swiftly.design.motion<Float>(SwiftlyMotion.Role.Leap)
        val small = SwiftlyTokens.Motion.menu.scale ?: 1f
        de.paulherter.swiftly.design.SwiftlyVisibility(showNow, enter = androidx.compose.animation.fadeIn(quick) + androidx.compose.animation.scaleIn(quick, small),
            exit = androidx.compose.animation.fadeOut(quick) + androidx.compose.animation.scaleOut(quick, small)) {
            Row(Modifier.tapOn {
                if (!today || window == null) store.jumpToNow()
                else scope.launch { scroll.animateScrollTo(with(density) { ((nowMin - 18).coerceAtLeast(0) * DP_PER_MIN).dp.roundToPx() }, leap) }
            }.height(32.dp).clip(CircleShape).background(Theme.font).padding(horizontal = SwiftlyTokens.Spacing.md.dp).semantics { contentDescription = translated("Jetzt") }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Symbol(Glyph.Clock, 15.dp, color = Theme.reason)
                Text(translated("Jetzt"), color = Theme.reason, style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelGroup.size.sp, fontWeight = FontWeight.SemiBold), maxLines = 1)
            }
        }
        // The day button (design `dayb`): Lucide calendar plus the core's name of the open day; a tap opens the day sheet.
        if (store.days.isNotEmpty() && window != null) Row(Modifier.tapOn(openDays).height(32.dp).clip(CircleShape).background(Theme.area).padding(horizontal = SwiftlyTokens.Spacing.md.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Symbol(Glyph.Calendar, 15.dp, color = Theme.font)
            Text(store.shownDay?.title.orEmpty(), color = Theme.font,
                style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelGroup.size.sp, fontWeight = FontWeight.SemiBold), maxLines = 1, softWrap = false)
        }
    }
}

/** The sheet that picks the guide's day (the day chip of the page or of the landscape bar opens it): the family's pick list. */
private fun liveDaysShow(app: SwiftlyApplication, store: LiveStore) {
    if (store.window == null) return
    val days = store.days
    app.sheet.value = SheetRequest(store.daySheetTitle, days.mapIndexed { i, chip -> Choice("$i", chip.title) },
        "${days.indexOfFirst { it.dayStartUtcMs == store.shownDay?.dayStartUtcMs }.coerceAtLeast(0)}") { picked -> days.getOrNull(picked.toInt())?.let(store::day) }
}

/** One lane of the guide. All lanes and the ruler share [scroll]; a band of its own would pull the touched lane alone out of line. */
@Composable
private fun Modifier.guideScroll(scroll: androidx.compose.foundation.ScrollState): Modifier =
    horizontalScroll(scroll, overscrollEffect = null, flingBehavior = rememberSwiftlyFling())

/** Runs [align] once for each window of the guide that starts at [origin], and not again when the page comes back from under another. */
@Composable
private fun OncePerWindow(origin: Long, align: suspend () -> Unit) {
    var done by rememberSaveable { mutableStateOf<Long?>(null) }
    LaunchedEffect(origin) { if (done != origin) { align(); done = origin } }
}

/** Landscape: channel column left (sticky, 59 dp inset), ruler on top, programmes 5 dp per minute, the now line and tag; a tap does what the core says. */
@Composable
private fun GuideGrid(store: LiveStore, scroll: androidx.compose.foundation.ScrollState,
                      tune: (String) -> Unit, info: (LiveCellDetail) -> Unit, program: (String) -> Unit, edit: () -> Unit) {
    val window = store.window ?: return
    val minutes = ((window.window.end - window.window.origin) / 60_000L).toInt().coerceAtLeast(60)
    val density = LocalDensity.current
    val nowMin = ((window.window.now - window.window.origin) / 60_000L).toInt()
    val today = store.shownDay?.isToday != false
    OncePerWindow(window.window.origin) { scroll.scrollTo(with(density) { ((nowMin - 18).coerceAtLeast(0) * DP_PER_MIN).dp.roundToPx() }.takeIf { today } ?: 0) }
    val colWidth = (SIDE_INSET + CHANNEL_COL).dp
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().height(28.dp)) {
            Box(Modifier.width(colWidth).fillMaxHeight().padding(start = SIDE_INSET.dp, end = SwiftlyTokens.Spacing.sm.dp), contentAlignment = Alignment.CenterStart) {
                Text(store.shownDay?.title.orEmpty(), color = Theme.fontQuiet, maxLines = 1, softWrap = false,
                    style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelMeta.size.sp, fontWeight = FontWeight.Normal))
            }
            Box(Modifier.weight(1f).guideScroll(scroll)) {
                Box(Modifier.width((minutes * DP_PER_MIN + SIDE_INSET).dp).height(28.dp)) {
                    store.ruler.forEach { t ->
                        Text(t.label, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal), maxLines = 1,
                            modifier = Modifier.padding(start = (t.minute.toInt() * DP_PER_MIN).dp, top = 6.dp))
                    }
                    if (today) NowTag(store.nowLabel, Modifier.offset(x = (nowMin * DP_PER_MIN - 20).dp, y = 5.dp))
                }
            }
        }
        val rows = androidx.compose.foundation.lazy.rememberLazyListState()
        TopWithEveryGroup(rows, store.activeGroup)
        val rowKeys = remember(store) { derivedStateOf { RowKeys(store.guideRows.map { it.channelId }) } }
        ReportVisibleRows(rows, store.activeGroup, { store.rowOrder }, channelOf = { rowKeys.value.channel(it) }, tell = store::visibleRows)
        LazyColumn(Modifier.fillMaxSize(), state = rows, flingBehavior = rememberSwiftlyFling()) {
            val keys = rowKeys.value
            items(keys.size, key = { keys[it] }) { r ->
                // A row composed once more after the list got shorter (a group was chosen) has nothing left to show.
                val g = store.guideRows.getOrNull(r) ?: return@items
                val ch = store.row(g.channelId)
                // The hold menu of the list (iOS `LiveGuideChannelLayer`).
                val menu = ch?.let { channelMenu(store, it, tune, info, program, edit) }
                Row(Modifier.fillMaxWidth().height(56.dp)) {
                    Box(Modifier.width(colWidth).fillMaxSize().pressTextMenu(menu) { program(g.channelId) }.padding(start = SIDE_INSET.dp, end = SwiftlyTokens.Spacing.sm.dp), contentAlignment = Alignment.CenterStart) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            ch?.let { LogoTile(it.channel, 40.dp, 28.dp) }
                            Text(ch?.channel?.number.orEmpty(), color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal), maxLines = 1, softWrap = false)
                        }
                    }
                    Box(Modifier.weight(1f).guideScroll(scroll)) {
                        Box(Modifier.width((minutes * DP_PER_MIN + SIDE_INSET).dp).fillMaxSize()) {
                            g.cells.forEachIndexed { c, cell ->
                                val gap = cell.kind is LiveCellKind.Gap
                                val w = ((cell.endMin.toInt() - cell.startMin.toInt()) * DP_PER_MIN).coerceAtLeast(8)
                                val left = cell.startMin.toInt() * DP_PER_MIN + 1
                                val shape = smoothRoundedShape(Theme.cornerSmall)
                                Box(Modifier.padding(start = left.dp, top = 3.dp, bottom = 3.dp).width((w - 2).dp).fillMaxHeight()
                                    .pressCell {
                                        store.activate(r, c) { a ->
                                            when (a) {
                                                is LiveActivation.Tune -> tune(a.channelId)
                                                is LiveActivation.Detail -> info(a.detail)
                                                LiveActivation.Nothing -> {}
                                            }
                                        }
                                    }
                                    .clip(shape)
                                    .then(if (gap) Modifier.border(1.dp, Theme.margin, shape) else Modifier.background(if (cell.airing) Theme.raised else Theme.area))
                                    .semantics { contentDescription = cell.label }) {
                                    // Title and the core's time range, as designed; the bar shows how far an airing programme is.
                                    // The core's label is "<title>, <time range>"; the time range is its tail, as the core wrote it.
                                    val time = if (gap) "" else cell.label.removePrefix(cell.title).removePrefix(", ")
                                    // Sticky title (design LT-05): the label rides the left edge of the viewport until 140 dp before the cell's end.
                                    val maxShift = (w - 2 - STICKY_KEEP_DP).coerceAtLeast(0)
                                    Column(Modifier.fillMaxHeight().padding(horizontal = 10.dp)
                                        .graphicsLayer { translationX = (scroll.value - left.dp.toPx()).coerceIn(0f, maxShift.dp.toPx()) },
                                        verticalArrangement = Arrangement.Center) {
                                        Text(if (gap) translated("Keine Programmdaten") else cell.title, color = if (gap) Theme.fontQuiet else Theme.font,
                                            style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelTile.size.sp, fontWeight = if (gap) FontWeight.Medium else FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        if (time.isNotEmpty()) Text(time, color = Theme.fontVeryQuiet, modifier = Modifier.padding(top = 2.dp),
                                            style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum"), maxLines = 1)
                                    }
                                    if (cell.airing && !gap) {
                                        val frac = ((window.window.now - cell.start).toFloat() / (cell.end - cell.start).coerceAtLeast(1)).coerceIn(0f, 1f)
                                        Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color(DesignTokens.Palette.RING_TRACK))) {
                                            Box(Modifier.fillMaxHeight().fillMaxWidth(frac).background(Theme.accent))
                                        }
                                    }
                                }
                            }
                            // The now line.
                            if (today) NowLine(nowMin)
                        }
                    }
                }
            }
        }
    }
}

/** Measures of the touch guide (iOS LiveGuideGrid.swift:6 `LiveGuideSpec`, the `Touch` tokens). */
private object PortraitGuideSpec {
    val perMinute = DesignTokens.Touch.SIZE_GUIDE_POINTS_PER_MINUTE // 6
    val ruler = DesignTokens.Touch.SIZE_GUIDE_RULER // 32
    val nowLine = DesignTokens.Touch.SIZE_NOW_LINE // 2
    const val gap = 4f // LiveGuideGrid.swift:14
    const val segmentMinutes = 120 // LiveGuideGrid.swift:16: the longest stretch drawn as one round cell
    val label = SwiftlyTokens.Size.guidePortraitChannel // 30
    val tile = SwiftlyTokens.Size.guidePortraitRow // 48
    val rowGap = SwiftlyTokens.Spacing.sm // LiveGuideGrid.swift:20
    const val nowLead = 76f // LiveGuideGrid.swift `nowLead` (56) plus the page margin the scroll view insets by: the line rests this far right of the first column of content
    const val margin = 20f // `Theme.margin(wide: false)`: the page's side margin around the whole guide
    const val minText = 56f // LiveGuideGrid.swift:22
    const val minCutText = 100f // LiveGuideGrid.swift `minCutText`
    const val cutText = 120f // LiveGuideGrid.swift `cutText`
    /** The landscape and wide guide: tile row, channel column and the now line's rest position (`LiveGuideSpec.row`, `column`, `guideNowLead`). */
    val row = DesignTokens.Touch.SIZE_GUIDE_ROW // 64
    val column = DesignTokens.Touch.SIZE_GUIDE_CHANNEL_COLUMN // 184
    val nowLeadWide = SwiftlyTokens.Spacing.guideNowLead // 20
}

/**
 * **The portrait guide** (iOS `LiveGuideGrid(portrait: true)`): per channel a label line (logo, name, number)
 * over a lane of round programme tiles, the ruler with the teal "now" pill on top, all inside the page's 20 margin. The running tile
 * says the time left, later ones their time range, an empty stretch "Keine Daten". Cells and words come from the core; a tap does
 * what the core says (`activate`). [portrait] = false is the wide window's guide (iOS `LiveGuideGrid(portrait: false)`): a channel column
 * (logo, number over the name) at the left, the tiles carry the title only, the side margin is the wide page margin.
 * While now is scrolled out of sight, "Jetzt" floats at the bottom edge, so it never covers the ruler's labels.
 */
@Composable
private fun PortraitGuide(store: LiveStore, scroll: androidx.compose.foundation.ScrollState, tune: (String) -> Unit,
                          info: (LiveCellDetail) -> Unit, program: (String) -> Unit, edit: () -> Unit, portrait: Boolean = true) {
    val window = store.window ?: return
    val w = window.window
    val minutes = ((w.end - w.origin) / 60_000L).toInt().coerceAtLeast(60)
    val nowMin = ((w.now - w.origin) / 60_000L).toInt()
    val spec = PortraitGuideSpec
    val nowX = nowMin * spec.perMinute
    val content = (minutes * spec.perMinute).dp
    val col = if (portrait) 0f else spec.column
    val labelH = if (portrait) spec.label else 0f
    val tileH = if (portrait) spec.tile else spec.row
    val rowGap = if (portrait) spec.rowGap else spec.gap
    val nowLead = if (portrait) spec.nowLead else spec.nowLeadWide
    val density = LocalDensity.current
    fun clock(ms: Long): String {
        val m = (((ms / 60_000L + w.tzOffsetMin) % 1440) + 1440) % 1440
        return "%02d:%02d".format(m / 60, m % 60)
    }
    // Rest position: the now line `nowLead` right of the visible left edge (LiveGuideGrid.swift:161 `alignToNow`).
    val rest = with(density) { (nowX - nowLead).coerceAtLeast(0f).dp.roundToPx() }
    val scope = rememberCoroutineScope()
    OncePerWindow(w.origin) { scroll.scrollTo(rest) }
    val scrolled = { scroll.value / density.density }
    // In portrait the side margin is a content margin of the scrolled rows (start and end of the scrolled content), not padding around them, so
    // cells slide out under the screen's edge instead of being cut at a line inside it.
    val pad = if (portrait) spec.margin.dp else 0.dp
    // What sticks to the visible left edge (ruler labels, channel labels, running titles) stands this much further in: in portrait the
    // iOS guide measures the edge inside its content margin, so the sticking parts keep one margin more than the tiles.
    val edgeIn = if (portrait) spec.margin else 0f
    val startEdge = if (portrait) 0.dp else Theme.margin(true)
    BoxWithConstraints(Modifier.fillMaxSize()) {
    val lane = (maxWidth - startEdge).value - col
    val nowVisible by remember(nowX, lane, density) { derivedStateOf { scrolled().let { nowX >= it && nowX <= it + lane } } }
    SwiftlyRefreshable({ store.refreshAll() }, 0.dp) {
    Column(Modifier.fillMaxSize().padding(start = startEdge)) {
        // The ruler: ticks in the tertiary tone, the now line's head and the teal pill with the clock (LiveGuideGrid.swift:213).
        Box(Modifier.fillMaxWidth().height(spec.ruler.dp)) {
        Row(Modifier.fillMaxSize()) {
        if (!portrait) Spacer(Modifier.width(col.dp))
        Box(Modifier.weight(1f).fillMaxHeight().clipToBounds().guideScroll(scroll)) {
            Box(Modifier.width(content + pad * 2).fillMaxHeight().padding(horizontal = pad)) {
                // A label never stands cut at the left edge: past the edge it sticks there in full until the next tick comes too close,
                // and it fades out where it meets the now pill, which owns its stretch of the ruler (LiveGuideGrid.swift `LiveGuideRuler`).
                val tickLabel = 44f // LiveGuideSpec.tickLabel
                val pillHalf = tickLabel / 2 + SwiftlyTokens.Spacing.sm
                val pillX = nowX + spec.nowLine / 2
                val ticks = store.ruler
                ticks.forEachIndexed { i, t ->
                    val tickX = t.minute.toInt() * spec.perMinute
                    val nextX = ticks.getOrNull(i + 1)?.let { it.minute.toInt() * spec.perMinute } ?: Float.MAX_VALUE
                    Text(t.label, color = SwiftlyTokens.Colors.textTertiary.color, maxLines = 1, softWrap = false,
                        style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"),
                        modifier = Modifier.padding(top = 6.dp).layout { m, c ->
                            val p = m.measure(c.copy(minWidth = 0, maxWidth = Int.MAX_VALUE))
                            layout(p.width, p.height) {
                                val edge = scrolled() + edgeIn
                                val labelX = maxOf(tickX, edge)
                                val span = SwiftlyTokens.Size.guideFadeSpan
                                val labelFade = if (tickX >= edge) 1f else ((nextX - edge - tickLabel) / span).coerceIn(0f, 1f)
                                val pillDistance = maxOf(pillX - pillHalf - (labelX + tickLabel), labelX - (pillX + pillHalf))
                                val pillFade = (pillDistance / span).coerceIn(0f, 1f)
                                p.placeWithLayer((labelX + SwiftlyTokens.Spacing.xs).dp.roundToPx(), 0) { alpha = labelFade * pillFade }
                            }
                        })
                }
                Box(Modifier.offset(x = nowX.dp).width(spec.nowLine.dp).fillMaxHeight().background(Theme.accent))
            }
        }
        }
        // The pill over the ruler, outside the scrolled (clipped) lane: next to the channel column it stands whole over the column's
        // edge instead of being cut there (iOS draws it over the column).
        Text(store.nowLabel.ifEmpty { clock(w.now) }, color = SwiftlyTokens.Colors.textOnAccent.color, maxLines = 1, softWrap = false,
            style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"),
            modifier = Modifier.layout { m, c ->
                val p = m.measure(c.copy(minWidth = 0, maxWidth = Int.MAX_VALUE))
                layout(p.width, p.height) {
                    val x = (col + nowX + spec.nowLine / 2).dp.toPx() + pad.toPx() - scroll.value - p.width / 2f
                    p.place(x.toInt(), SwiftlyTokens.Spacing.xs.dp.roundToPx())
                }
            }.height((spec.ruler - SwiftlyTokens.Spacing.sm).dp).background(Theme.accent, CircleShape)
                .padding(horizontal = SwiftlyTokens.Spacing.sm.dp).wrapContentHeight(Alignment.CenterVertically))
        }
        val rows = androidx.compose.foundation.lazy.rememberLazyListState()
        TopWithEveryGroup(rows, store.activeGroup)
        val rowKeys = remember(store) { derivedStateOf { RowKeys(store.guideRows.map { it.channelId }) } }
        ReportVisibleRows(rows, store.activeGroup, { store.rowOrder }, channelOf = { rowKeys.value.channel(it) }, tell = store::visibleRows)
        LazyColumn(Modifier.fillMaxSize().clipToBounds(), state = rows, flingBehavior = rememberSwiftlyFling()) {
            val keys = rowKeys.value
            items(keys.size, key = { keys[it] }) { r ->
                // A row composed once more after the list got shorter (a group was chosen) has nothing left to show.
                val g = store.guideRows.getOrNull(r) ?: return@items
                val ch = store.row(g.channelId)
                Box(Modifier.fillMaxWidth().height((labelH + tileH + rowGap).dp)) {
                    Row(Modifier.fillMaxSize()) {
                    if (!portrait) Spacer(Modifier.width(col.dp))
                    // The lane: round tiles, a long stretch cut into 2-hour cells (LiveGuideGrid.swift:296); the now line crosses the
                    // whole row, the label line and the gap included, quieter than its head (`guideNowLineRowAlpha`).
                    Box(Modifier.weight(1f).fillMaxHeight().guideScroll(scroll)) {
                        Box(Modifier.width(content + pad * 2).fillMaxHeight().padding(horizontal = pad)) {
                            Box(Modifier.padding(top = labelH.dp).height(tileH.dp).fillMaxWidth()) {
                                g.cells.forEachIndexed { c, cell ->
                                    val start = cell.startMin.toInt(); val end = cell.endMin.toInt()
                                    val pieces = if (end <= start) listOf(start to end) else (start until end step spec.segmentMinutes).map { it to minOf(it + spec.segmentMinutes, end) }
                                    pieces.forEachIndexed { n, (from, to) ->
                                        GuideTile(store, r, c, cell, from, to, first = n == 0, nowX = nowX, scrolled = { scrolled() + edgeIn },
                                                  remaining = cell.remainingTextOf(ch), clock = ::clock, tune = tune, info = info, portrait = portrait)
                                    }
                                }
                            }
                            Box(Modifier.offset(x = nowX.dp).width(spec.nowLine.dp).fillMaxHeight()
                                .background(Theme.accent.copy(alpha = SwiftlyTokens.State.guideNowLineRowAlpha)))
                        }
                    }
                    }
                    // The channel column (iOS `LiveGuideChannelLine`, landscape): logo, the number over the name, on the page's ground, standing at the left.
                    if (!portrait && ch != null) Row(Modifier.width(col.dp).height(tileH.dp).background(Theme.reason).pressTextMenu(channelMenu(store, ch, tune, info, program, edit)) { program(g.channelId) }
                            .padding(horizontal = SwiftlyTokens.Spacing.xs.dp).semantics { contentDescription = ch.label },
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                        LogoTile(ch.channel, 32.dp, 24.dp)
                        Column(Modifier.weight(1f)) {
                            Text(ch.channel.number, color = SwiftlyTokens.Colors.textTertiary.color, maxLines = 1, softWrap = false,
                                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"))
                            Text(ch.channel.name, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionMedium))
                        }
                    }
                    // The label line over the lane: logo, name, number; it stays at the left, a margin inside the sticking edge (iOS `LiveGuideChannelLayer`).
                    if (portrait && ch != null) Row(Modifier.height(spec.label.dp).pressTextMenu(channelMenu(store, ch, tune, info, program, edit)) { program(g.channelId) }.padding(start = (pad.value + edgeIn + spec.margin).dp, end = SwiftlyTokens.Spacing.xs.dp)
                            .semantics { contentDescription = ch.label },
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                        LogoTile(ch.channel, 36.dp, 20.dp)
                        Text(ch.channel.name, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis,
                             style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.labelTile), modifier = Modifier.weight(1f, fill = false))
                        Text(ch.channel.number, color = SwiftlyTokens.Colors.textTertiary.color, maxLines = 1,
                             style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"))
                    }
                }
            }
        }
    }
    }
    NowButton(!nowVisible, Modifier.align(Alignment.BottomEnd)) { leap ->
        scope.launch { scroll.animateScrollTo(rest, leap) }
        store.jumpToNow()
    }
    }
}

/** "Jetzt" over the guide's bottom right corner, a sibling of the scrolled content: it does not move with a pull (iOS LiveGuideGrid.swift, the button in the `ZStack`). */
@Composable
private fun NowButton(shown: Boolean, modifier: Modifier, perform: (androidx.compose.animation.core.FiniteAnimationSpec<Float>) -> Unit) {
    val quick = de.paulherter.swiftly.design.motion<Float>(SwiftlyMotion.Role.Quick)
    val leap = de.paulherter.swiftly.design.motion<Float>(SwiftlyMotion.Role.Leap)
    val small = SwiftlyTokens.Motion.menu.scale ?: 1f
    val corner = androidx.compose.ui.graphics.TransformOrigin(1f, 1f)
    de.paulherter.swiftly.design.SwiftlyVisibility(shown, modifier.navigationBarsPadding(),
        enter = androidx.compose.animation.fadeIn(quick) + androidx.compose.animation.scaleIn(quick, small, corner),
        exit = androidx.compose.animation.fadeOut(quick) + androidx.compose.animation.scaleOut(quick, small, corner)) {
        val source = remember { MutableInteractionSource() }
        val hint = translated("Springt zur aktuellen Zeit")
        // The capsule keeps its own height; the tap area is the control's.
        Box(Modifier.padding(SwiftlyTokens.Spacing.md.dp).heightIn(min = SwiftlyTokens.Size.controlHeight.dp).swiftlyPressFeedback(source)
                .clickable(source, null, onClickLabel = hint, role = androidx.compose.ui.semantics.Role.Button) { perform(leap) },
            contentAlignment = Alignment.Center) {
            Text(translated("Jetzt"), color = Theme.font, maxLines = 1, softWrap = false,
                style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.labelActionSmall),
                modifier = Modifier.background(Theme.raised, CircleShape)
                    .padding(horizontal = SwiftlyTokens.Spacing.md.dp, vertical = SwiftlyTokens.Spacing.sm.dp))
        }
    }
}

/** A programme cell shrinks a little when pressed (iOS `LiveTapButton`, `SwiftlyPressStyle(.mini)`). */
private fun Modifier.pressCell(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    swiftlyPressFeedback(source, SwiftlyTokens.State.pressedMini).clickable(source, null, onClick = perform)
}

/** One programme tile of the portrait guide (iOS LiveGuideGrid.swift:377 `tile`). */
@Composable
private fun GuideTile(store: LiveStore, row: Int, cellIndex: Int, cell: de.paulherter.swiftly.rustcore.LiveGuideCell, from: Int, to: Int, first: Boolean,
                      nowX: Float, scrolled: () -> Float, remaining: String?, clock: (Long) -> String, tune: (String) -> Unit, info: (LiveCellDetail) -> Unit,
                      portrait: Boolean = true) {
    val spec = PortraitGuideSpec
    val x = from * spec.perMinute
    val width = maxOf(0f, (to - from) * spec.perMinute - spec.gap)
    val gap = cell.kind is LiveCellKind.Gap
    // The now line crosses the running cell: its words start right of the line, unless that leaves too little room.
    val lineClear = if (cell.airing && x <= nowX && x + width - nowX > 60f) nowX - x + spec.nowLine + 6f else 0f
    val lead = maxOf(8f, lineClear)
    val shape = smoothRoundedShape(Theme.corner)
    // One contrast ladder: what runs now in primary, later titles one step down, "Keine Daten" on the tertiary step.
    val titleColor = if (gap) SwiftlyTokens.Colors.textTertiary.color else if (cell.airing) Theme.font else SwiftlyTokens.Colors.textSecondary.color
    val fill = if (gap) SwiftlyTokens.State.guideGapFillAlpha else if (cell.airing) 1f else SwiftlyTokens.State.guideLaterFillAlpha
    // The running tile says the time left, but only from a row that shows this very programme (`LiveGuideCell.remainingTextOf`); the others their time range.
    val sub = if (gap || !portrait) null else remaining ?: "${cell.startText}\u2013${clock(cell.end)}"
    Box(Modifier.offset(x = x.dp).width(width.dp).fillMaxHeight()
        .pressCell {
            store.activate(row, cellIndex) { a ->
                when (a) {
                    is LiveActivation.Tune -> tune(a.channelId)
                    is LiveActivation.Detail -> info(a.detail)
                    LiveActivation.Nothing -> {}
                }
            }
        }.clip(shape).background(Theme.area.copy(alpha = fill)).semantics { contentDescription = cell.label }) {
        // A running tile with little of it left right of the visible edge keeps one short title that floats from the visible
        // edge, cut with an ellipsis (iOS `runningShort`); the full title would end under the column. A tile too narrow for
        // words of any use shows the title alone, cut the same way (iOS `narrow`).
        val room = width - lead - 6f
        val restVisible = x + width - (nowX - (if (portrait) 56f else spec.nowLeadWide))
        val runningShort = cell.airing && !gap && restVisible < spec.minText + 8f + lead
        if (runningShort || room < spec.minText) {
            // The running tile's box is taken from what shows of it now (F-343): scrolled back to its start, a programme with a few minutes
            // left has room for its name that it lacks at rest.
            fun box() = if (runningShort) guideShortBox(width, restVisible, x + width - scrolled()) else width - 10f
            if ((first || gap) && (runningShort || box() >= 12f)) Text(if (gap) "\u2026" else cell.title, color = titleColor, maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionDefault),
                modifier = Modifier.layout { measurable, constraints ->
                    val box = box()
                    val placed = measurable.measure(Constraints.fixed(box.dp.roundToPx(), constraints.maxHeight))
                    layout(placed.width, placed.height) {
                        val most = maxOf(0f, width - 4f - box - 4f).dp.toPx()
                        if (box > 0f) placed.place(if (!runningShort) 5.dp.roundToPx() else (4.dp.toPx() + ((scrolled() + 4f - x).dp.toPx()).coerceIn(0f, most)).toInt(), 0)
                    }
                }.wrapContentHeight(Alignment.CenterVertically))
            return@Box
        }
        if (!(first || gap)) return@Box
        // The words slide with the visible left edge while the tile reaches past it, and stop at the tile's own end.
        androidx.compose.ui.layout.Layout(modifier = Modifier.fillMaxHeight().padding(start = lead.dp, end = 6.dp), content = {
            Text(if (gap) translated("Keine Daten") else cell.title, color = titleColor,
                 maxLines = if (!portrait && room >= 140f) 2 else 1, overflow = TextOverflow.Ellipsis,
                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionDefault))
            if (sub != null) Text(sub, color = SwiftlyTokens.Colors.textTertiary.color, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"))
        }) { parts, constraints ->
            // A running tile that reaches past the left edge: no wider than what shows of it, or its words are faded out at rest.
            val fits = if (cell.airing) minOf(constraints.maxWidth, maxOf(0f, restVisible - 8f).dp.roundToPx()) else constraints.maxWidth
            val fit = guideWordsFit(parts[0].maxIntrinsicWidth(constraints.maxHeight), parts.getOrNull(1)?.maxIntrinsicWidth(constraints.maxHeight),
                                    fits, spec.minCutText.dp.roundToPx(), spec.cutText.dp.roundToPx(), cell.airing)
            val lines = if (fit == null) emptyList() else parts.take(if (fit.second) 2 else 1).map { it.measure(constraints.copy(minWidth = 0, maxWidth = fit.width, minHeight = 0)) }
            val wide = lines.maxOfOrNull { it.width } ?: 0
            layout(wide, constraints.maxHeight) {
                // The words slide until their own right edge meets the tile's (iOS `slide = room - words width`), so a running tile
                // cut by the channel column or the screen's edge still shows its whole title at its right end.
                val slide = maxOf(0f, room.dp.toPx() - wide)
                // Only a sliver of the tile is left right of the channel column: the words fade with it instead of standing cut
                // (iOS `visible`, `guideFadeSpan`: they go once less is left than they need).
                val visible = x + width - scrolled()
                val fade = ((visible - wide / density - 8f) / SwiftlyTokens.Size.guideFadeSpan + 1f).coerceIn(0f, 1f)
                val left = (scrolled() + 8f - x - lead).dp.toPx().coerceIn(0f, slide).toInt()
                var top = (constraints.maxHeight - lines.sumOf { it.height }) / 2
                lines.forEach { line -> line.placeWithLayer(left, top) { alpha = fade }; top += line.height }
            }
        }
    }
}

/** How wide the name of a running tile with little left may be: what shows of the tile at rest or [visible] now, the larger; 0 where too little for words. */
internal fun guideShortBox(width: Float, restVisible: Float, visible: Float): Float =
    minOf(width - 8f, maxOf(restVisible, visible) - 12f).let { if (it >= 40f) it else 0f }

/** What of a tile's words shows, and how wide they may be. */
internal data class GuideWords(val width: Int, val second: Boolean)

/**
 * The words of a guide tile (iOS `ViewThatFits` in LiveGuideGrid.swift), all in pixels: whole; cut where enough stays readable; then
 * the [second] line goes first and the [title] stays whole; the running tile ([airing]) keeps its title even cut. `null`: no words.
 */
internal fun guideWordsFit(title: Int, second: Int?, room: Int, minCut: Int, cut: Int, airing: Boolean): GuideWords? = when {
    maxOf(title, second ?: 0) <= room -> GuideWords(room, second != null)
    room >= minCut -> GuideWords(minOf(room, cut), second != null)
    second != null && title <= room -> GuideWords(room, false)
    airing -> GuideWords(room, false)
    else -> null
}

/** The now line of the landscape guide, centred on its minute. An offset, not a padding: in the window's first minute it starts left of the edge. */
@Composable
internal fun NowLine(nowMin: Int) = Box(Modifier.offset(x = (nowMin * DP_PER_MIN - 1).dp).width(2.dp).fillMaxHeight().background(Theme.accent))

/** The tag on the ruler at the now line (design `gnowtag`, a "live" badge). The clock text comes from the core (`nowLabel`); "Live" only until it arrives. */
@Composable
private fun NowTag(label: String, modifier: Modifier) {
    Row(modifier.height(18.dp).clip(smoothRoundedShape(5.dp)).background(Theme.accentQuiet).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.size(5.dp).clip(CircleShape).background(Theme.accent))
        Text(label.ifEmpty { translated("Live") }, color = Theme.accent, maxLines = 1, softWrap = false,
            style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelTab.size.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"))
    }
}

// ---- sheets ------------------------------------------------------------------------------------------------------

/**
 * A programme in the app's sheet (iOS `LiveDetailBody`): title, the time range with the core's meta line, the bar while it airs,
 * the text; the one button "Einschalten" only while it is on air. A later programme has no button.
 */
@Composable
fun DetailSheet(detail: LiveCellDetail, progress: Float?, tune: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.sm.dp), horizontalAlignment = Alignment.Start) {
        // One name everywhere: "Serie · Folgentitel", as the list row says it (iOS LiveTVView.swift:686-687).
        Text(liveProgrammeName(detail.title, detail.episodeTitle), color = Theme.font, style = Theme.rail)
        // The time range, then the core's ready line (genre, length, time until it starts or left); `liveDetailMeta` joins them.
        val meta = de.paulherter.swiftly.rustcore.liveDetailMeta(detail)
        if (meta.isNotEmpty()) Text(meta, color = Theme.fontVeryQuiet, style = Theme.small.copy(fontFeatureSettings = "tnum"),
                                    modifier = Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp))
        if (progress != null) ProgressBar(progress.toDouble().coerceIn(0.0, 1.0), Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp), round = true)
        detail.overview?.let { Text(it, color = Theme.font, style = Theme.body, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.md.dp)) }
        if (detail.airing) Box(Modifier.padding(top = SwiftlyTokens.Spacing.page.dp)) { PrimaryButton(translated("Einschalten"), action = tune) }
    }
}

@Composable
private fun EditLine(store: LiveStore, channel: LiveChannelCard, visible: Boolean) {
    ChoiceRow(if (channel.favourite) Glyph.HeartFilled else Glyph.Tv, channel.name, channel.number, visible) { store.hide(channel.id, !it) }
}

/**
 * The channel page ("Programm von <Sender>", iOS `LiveChannelPage`): logo and number, the heart, "Einschalten", then the programme
 * from the core's guide row, one line between the entries. A tap does what the core says (tune the airing one, the sheet for a later one).
 */
@Composable
private fun ChannelPage(store: LiveStore, channelId: String, top: androidx.compose.ui.unit.Dp, list: LazyListState, tune: (String) -> Unit, showDetail: (LiveCellDetail) -> Unit) {
    val index = store.guideRows.indexOfFirst { it.channelId == channelId }
    val channel = store.row(channelId)
    val margin = Theme.margin(LocalWide.current)
    val cells = if (index >= 0) store.guideRows[index].cells.withIndex().filter { it.value.kind !is LiveCellKind.Gap } else emptyList()
    LazyColumn(Modifier.fillMaxSize(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list, contentPadding = androidx.compose.foundation.layout.PaddingValues(
        top = top + SwiftlyTokens.Spacing.sm.dp, bottom = Theme.stripHeight + 12.dp + LocalHeaderRestRoom.current)) {
        channel?.let { c ->
            item(key = "kopf") {
                Column(Modifier.fillMaxWidth().padding(horizontal = margin)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                        LogoTile(c.channel, 64.dp, 40.dp)
                        Text(translated("Sender %@", c.channel.number), style = Theme.small, color = Theme.fontQuiet, modifier = Modifier.weight(1f))
                        // iOS `headerSlot`: the heart stands in a 44 target.
                        Box(Modifier.size(44.dp).tapOn { store.toggleFavourite(channelId) }, contentAlignment = Alignment.Center) {
                            Symbol(if (c.channel.favourite) Glyph.HeartFilled else Glyph.Heart, Theme.actionSymbol, color = Theme.font,
                                   description = translated(if (c.channel.favourite) "Aus Favoriten" else "Zu Favoriten"))
                        }
                    }
                    Box(Modifier.padding(top = SwiftlyTokens.Spacing.lg.dp)) { PrimaryButton(translated("Einschalten")) { tune(channelId) } }
                }
            }
        }
        if (index >= 0 && cells.isEmpty()) item(key = "leer") {
            Text(translated("Keine Programmdaten"), style = Theme.body, color = Theme.fontQuiet,
                 modifier = Modifier.padding(horizontal = margin).padding(top = SwiftlyTokens.Spacing.md.dp + SwiftlyTokens.Spacing.sm.dp))
        }
        items(cells.size, key = { "sendung" + cells[it].index }) { i ->
            val (c, cell) = cells[i]
            Column(Modifier.fillMaxWidth().padding(top = if (i == 0) SwiftlyTokens.Spacing.md.dp else 0.dp)) {
                if (i > 0) SeparatorLine()
                Column(Modifier.fillMaxWidth().pressRow {
                    store.activate(index, c) { a ->
                        when (a) {
                            is LiveActivation.Tune -> tune(a.channelId)
                            is LiveActivation.Detail -> showDetail(a.detail)
                            LiveActivation.Nothing -> {}
                        }
                    }
                }.padding(vertical = SwiftlyTokens.Spacing.md.dp, horizontal = margin), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                    Text(cell.title, style = Theme.listTitle, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(cell.label, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 1)
                }
            }
        }
    }
}

/** "Sender" in the Search tab: channels and what airs now that match, no bars, "läuft" and the time left as text. */
fun LazyGridScope.liveSearchBlock(store: LiveStore, tune: (String) -> Unit) {
    val hits = store.hits
    val channels = store.searchRows
    if (channels.isEmpty() && hits.airing.isEmpty()) return
    item(key = "live-titel", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
        Text(translated("Sender"), style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize), color = Theme.font, modifier = Modifier.padding(vertical = SwiftlyTokens.Spacing.md.dp))
    }
    items(channels.size + hits.airing.size, key = { "live-$it" }, span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) { i ->
        if (i < channels.size) Box(Modifier.pressRow { tune(channels[i].channel.id) }) { ChannelRowView(channels[i]) }
        else {
            val hit = hits.airing[i - channels.size]
            val row = store.row(hit.channelId)
            Column(Modifier.fillMaxWidth().pressRow { tune(hit.channelId) }.padding(vertical = SwiftlyTokens.Spacing.sm.dp)) {
                Text(hit.title, color = Theme.font, style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.labelRowTitle.size.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(hit.metaText, color = Theme.fontQuiet,
                    style = Theme.listTitle.copy(fontSize = SwiftlyTokens.TypeScale.captionDefault.size.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
