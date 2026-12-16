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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.produceState
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.wrapContentHeight
import de.paulherter.swiftly.shared.Motion
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.offset
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyChip
import de.paulherter.swiftly.design.parts.SwiftlySegmented
import de.paulherter.swiftly.design.parts.SwiftlySegmentedItem
import de.paulherter.swiftly.rustcore.liveUpdatedText
import de.paulherter.swiftly.rustcore.LiveActivation
import de.paulherter.swiftly.rustcore.LivePageState
import de.paulherter.swiftly.rustcore.LiveCellDetail
import de.paulherter.swiftly.rustcore.LiveCellKind
import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveListView
import de.paulherter.swiftly.rustcore.LiveProgramHit
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

/**
 * **The Live TV tab (phone)**, twin of `Sources/Shared/LiveTVView.swift` (iPhone): the core decides every state, row, group
 * title and word; this draws the channel list (portrait) or the guide grid (landscape) and forwards intents. No bars, no
 * LIVE badge: the time left is the core's text.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LiveTvPage(app: SwiftlyApplication, open: (Destination) -> Unit = {}, onTune: () -> Unit) {
    // A narrow window of a wide device gets the list, not the guide grid (iOS `tightGuide`: the page's own width, not the device's).
    BoxWithConstraints(Modifier.fillMaxSize()) {
        LiveTvPageBody(app, open, onTune, tight = LocalWide.current && maxWidth < SwiftlyTokens.Size.guideGridMinWidth.dp)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LiveTvPageBody(app: SwiftlyApplication, open: (Destination) -> Unit, onTune: () -> Unit, tight: Boolean) {
    // Built off the composition: its state objects must not be born inside a composition snapshot that can be discarded (crash on rotation).
    var storeOrNull by remember { mutableStateOf<LiveStore?>(null) }
    LaunchedEffect(app.accountId()) { storeOrNull = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
    val store = storeOrNull
    if (store == null) { Box(Modifier.fillMaxSize().background(Theme.reason)); return }
    var detail by remember { mutableStateOf<LiveCellDetail?>(null) }
    var channelPage by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf(false) }
    var gridOpen by remember { mutableStateOf(false) }
    DisposableEffect(store) { store.startObserving(); store.open(); onDispose { store.close() } }
    // Tuning a channel opens the player screen (its own activity, so the system can shrink it into the small window).
    val tune: (String) -> Unit = { id -> store.select(id); onTune() }
    val margin = Theme.margin(false)
    val landscape = LocalConfiguration.current.let { it.screenWidthDp > it.screenHeightDp }
    val guideScroll = rememberScrollState()
    var showDays by remember { mutableStateOf(false) }
    /** The time chip on screen in the portrait list (`null` = "Jetzt"); the tick's UTC ms from the core's ruler. */
    var slot by remember { mutableStateOf<Long?>(null) }

    val wide = LocalWide.current && !tight
    if (wide) {
        // **The wide window's guide is a root page** (iOS `gridPage`): the top row (field and picture) is its header, the group chips and the
        // day under it, the grid as its content.
        val glow = store.channelRows.firstOrNull()?.channel?.logo?.url ?: StartGlow.image
        TabPage(app, translated("Live TV"), { 0f }, open, glowImage = glow, titleless = true,
            below = { _ ->
                Column {
                    Row(Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).bleed(Theme.margin(true)).horizontalScroll(rememberScrollState())
                            .padding(horizontal = Theme.margin(true)).heightIn(min = SwiftlyTokens.Size.chipHeight.dp),
                        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
                        store.groups.forEach { g -> SwiftlyChip(g.title, { store.group(g.id) }, selected = g.id == store.activeGroup) }
                        val day = store.window?.let { store.days.getOrNull(dayIndex(store, it.window.origin))?.title }
                        // iOS `dayChip`: the day chip stands only when there is more than one day to choose.
                        if (day != null && store.days.size > 1) SwiftlyChip(day, { showDays = true }, icon = {
                            androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(R.drawable.lucide_calendar), null, Modifier.size(15.dp), tint = LocalContentColor.current)
                        })
                    }
                    Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { Banner(store, 0.dp) }
                }
            }) { headerDp ->
            Column(Modifier.fillMaxSize().padding(top = headerDp)) {
                when (store.listView) {
                    LiveListView.Idle, LiveListView.Loading -> Skeleton(Theme.margin(true))
                    LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed -> Notice(store, Theme.margin(true), { editing = true })
                    else -> PortraitGuide(store, guideScroll, tune, { detail = it }, { channelPage = it }, portrait = false)
                }
            }
            DaysSheet(store, showDays) { showDays = it }
        }
    } else if (landscape && !LocalWide.current) {
        // The guide grid: its own full-screen layout with one slim top bar (iOS shows the grid as a pushed subpage, the phone never turns for it).
        Column(Modifier.fillMaxSize().background(Theme.reason).statusBarsPadding()) {
            LandscapeTopBar(store, guideScroll) { showDays = true }
            Banner(store, margin)
            when (store.listView) {
                LiveListView.Idle, LiveListView.Loading -> Skeleton(margin)
                LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed -> Notice(store, margin, { editing = true })
                else -> GuideGrid(store, guideScroll, showDays, { showDays = it }, tune, { detail = it }, { channelPage = it })
            }
        }
    } else {
        // **The portrait list is a `TabPage`** like Start and Search (iOS `listPage`): the title row and the page's fixed rows (group
        // chips, time rail, status line) in the frame's header, the channels as its content.
        val list = androidx.compose.foundation.lazy.rememberLazyListState()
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
                        Row(Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).bleed(margin).horizontalScroll(rememberScrollState())
                                .padding(horizontal = margin).heightIn(min = SwiftlyTokens.Size.chipHeight.dp),
                            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
                            // The first chip opens the full guide grid as a subpage (iOS `chips(gridChip: true)`, `square.grid.2x2`).
                            // iOS AppParts.swift:19 draws the chip icon in the chip's font (`partFont(labelChip)`, 15 pt), so the glyph
                            // measures about 14 pt (iPhone shot), not the 11 of its stroke class.
                            SwiftlyChip(translated("Programm"), { gridOpen = true },
                                icon = { Symbol(Glyph.Grid, 14.dp, color = LocalContentColor.current) })
                            store.groups.forEach { g ->
                                SwiftlyChip(g.title, { store.group(g.id) }, selected = g.id == store.activeGroup,
                                    icon = if (g.id == "favourites") ({ Symbol(Glyph.Star, 14.dp, color = LocalContentColor.current) }) else null)
                            }
                        }
                    }
                    if (store.listView.let { it !is LiveListView.Idle && it !is LiveListView.Loading } && !store.noChannelsToChoose) {
                        TimeRail(store, slot, Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { slot = it }
                    }
                    Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { Banner(store, 0.dp) }
                }
            }) { headerDp ->
            when (val v = store.listView) {
                LiveListView.Idle, LiveListView.Loading -> Box(Modifier.padding(top = headerDp)) { Skeleton(margin) }
                LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed ->
                    Box(Modifier.padding(top = headerDp)) { Notice(store, margin, { editing = true }) }
                else -> {
                    // Pull to refresh: the core's own guide + channel refresh (`refreshAll`), the same as the "Aktualisieren" text.
                    var pulled by remember { mutableStateOf(false) }
                    LaunchedEffect(pulled) { if (pulled) { store.refreshAll(); kotlinx.coroutines.delay(800); pulled = false } }
                    androidx.compose.material3.pulltorefresh.PullToRefreshBox(pulled, onRefresh = { pulled = true }, modifier = Modifier.fillMaxSize()) {
                        ChannelList(store, slot, headerDp, list, tune, { detail = it }, { channelPage = it }, { editing = true })
                    }
                }
            }
        }
        }
    }

    // "Programm": the guide pushed as a page of its own over the list (iOS LiveTVView.swift:44 `navigationDestination` +
    // `Subpage(title: "Programm")`): it covers the tab bar like every pushed page, slides in from the right and runs on the window's
    // black (the iPhone shot measures 0,0,0 under the guide). The phone never turns for it.
    val push = remember { androidx.compose.animation.core.Animatable(1f) }
    LaunchedEffect(gridOpen) { push.animateTo(if (gridOpen) 0f else 1f, Motion.page()) }
    val guidePushed = (gridOpen || push.value < 1f) && (!landscape || LocalWide.current)
    // **The channel page is pushed** (iOS `LiveChannelPage` through `navigationDestination(item:)`): the app's back arrow and the
    // channel's name, over the list or the guide, on the phone and beside the iPad's sidebar alike. It keeps its channel while it slides out.
    val channelPush = remember { androidx.compose.animation.core.Animatable(1f) }
    var channelShown by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(channelPage) {
        val id = channelPage
        if (id != null) { channelShown = id; channelPush.animateTo(0f, Motion.page()) }
        else { channelPush.animateTo(1f, Motion.page()); channelShown = null }
    }
    // Each pushed page takes Back while it shows; the handler joins when the page does, so the page on top answers first.
    if (guidePushed) androidx.activity.compose.BackHandler(gridOpen && channelPage == null) { gridOpen = false }
    if (channelShown != null) androidx.activity.compose.BackHandler(channelPage != null) { channelPage = null }
    if (guidePushed || channelShown != null) {
        FloatingAboveBar {
            if (guidePushed) Box(Modifier.fillMaxSize().graphicsLayer { translationX = push.value * size.width }.background(Color.Black)) {
                Subpage(PushedTitle(translated("Programm"), { gridOpen = false }), { 0f }) { headerDp ->
                    Column(Modifier.fillMaxSize().padding(top = headerDp)) {
                        PortraitGuide(store, guideScroll, tune, { detail = it }, { channelPage = it })
                    }
                }
            }
            channelShown?.let { id ->
                Box(Modifier.fillMaxSize().graphicsLayer { translationX = channelPush.value * size.width }.background(Theme.reason)) {
                    Subpage(PushedTitle(store.row(id)?.channel?.name.orEmpty(), { channelPage = null }), { 0f }) { headerDp ->
                        ChannelPage(store, id, headerDp, { tune(it); channelPage = null }) { detail = it }
                    }
                }
            }
        }
    }

    // The programme sheet is the app's own sheet (strong dim, handle, card), the same one every other page opens.
    LaunchedEffect(detail) {
        val d = detail ?: return@LaunchedEffect
        detail = null
        val progress = if (d.airing) store.row(d.channelId)?.progress else null
        app.sheet.value = SheetRequest("", emptyList(), null, heading = false, content = { close -> DetailSheet(d, progress) { tune(d.channelId); close() } }, select = {})
    }
    if (editing) ModalBottomSheet(onDismissRequest = { editing = false }, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Theme.reason) { EditChannels(store) { editing = false } }
}

/**
 * The guide's state in one quiet line under the time row: the core's `LivePageRows.status` (text and the refresh label), as iOS
 * `statusLine` reads it. Nothing of its own here: the line says only what the core's rule says.
 */
@Composable
private fun Banner(store: LiveStore, margin: androidx.compose.ui.unit.Dp) {
    val quiet = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal)
    val status = (store.page as? LivePageState.Rows)?.page?.status
    Row(Modifier.padding(horizontal = margin), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        // The line's height is reserved while there is no text yet, so the rows below do not jump when it arrives (iOS `statusLine`:
        // a hidden " " in the small font).
        Text(" ", style = quiet, modifier = Modifier.width(0.dp))
        if (status != null) {
            Text(status.text, color = Theme.fontQuiet, style = quiet)
            status.refreshLabel?.let { Text(it, color = Theme.accent, style = quiet, modifier = Modifier.clickable { store.refreshAll() }) }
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

/** "Aktualisiert vor 2 Min." from the core, never formatted here. */
private fun ago(fetchedMs: Long): String =
    liveUpdatedText(java.util.Locale.getDefault().toLanguageTag(), System.currentTimeMillis(), fetchedMs)

@Composable
private fun Skeleton(margin: androidx.compose.ui.unit.Dp) {
    Column(Modifier.padding(horizontal = 16.dp).semantics { contentDescription = translated("Wird aktualisiert") }, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        repeat(6) { Box(Modifier.fillMaxWidth().height(56.dp).clip(smoothRoundedShape(Theme.corner)).background(Theme.area)) }
    }
}

@Composable
private fun Notice(store: LiveStore, margin: androidx.compose.ui.unit.Dp, edit: () -> Unit) {
    val v = store.listView
    val text = when (v) {
        LiveListView.EmptyGroup -> translated("In „%@“ läuft gerade kein Sender.", store.groups.firstOrNull { it.id == store.activeGroup }?.title.orEmpty())
        LiveListView.AllHidden -> translated("Alle Sender sind ausgeblendet.")
        is LiveListView.Failed -> store.listFailureText(v.failure)
        else -> translated("Dieser Server hat kein Live TV.")
    }
    // The core's words (iOS `wholePage`): "Keine Sender" with its text and the quiet "Aktualisieren"; the other states keep their sentence.
    val notice = when (val p = store.page) { is LivePageState.Empty -> p.notice; is LivePageState.AllHidden -> p.notice; else -> null }
    if (notice != null && (v == LiveListView.NoChannels || v == LiveListView.AllHidden || v == LiveListView.EmptyGroup)) {
        val glyph = if (v == LiveListView.AllHidden) Glyph.EyeSlash else Glyph.Tv
        val act = {
            when (v) {
                LiveListView.EmptyGroup -> store.group("all")
                LiveListView.AllHidden -> edit()
                else -> store.refreshAll()
            }
        }
        EmptyState(glyph, notice.title, notice.text,
            primaryButton = if (notice.actionQuiet) null else notice.actionLabel to act,
            secondQuietButton = if (notice.actionQuiet) notice.actionLabel to act else null)
        return
    }
    Column(Modifier.fillMaxSize().padding(margin), verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text, color = Theme.fontQuiet, textAlign = TextAlign.Center, style = Theme.listTitle.copy(fontWeight = FontWeight.Normal))
        when (v) {
            is LiveListView.Failed -> PrimaryButton(translated("Nochmal versuchen"), stretches = false) { store.refreshAll() }
            else -> {}
        }
    }
}

// ---- list (portrait) ---------------------------------------------------------------------------------------------

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChannelList(store: LiveStore, slot: Long?, top: androidx.compose.ui.unit.Dp, listState: androidx.compose.foundation.lazy.LazyListState,
                        tune: (String) -> Unit, info: (LiveCellDetail) -> Unit, program: (String) -> Unit, edit: () -> Unit = {}) {
    LaunchedEffect(listState) {
        snapshotFlow { listState.firstVisibleItemIndex to listState.layoutInfo.visibleItemsInfo.size }.collect { (first, n) -> store.channelWindow(first, n + 4) }
    }
    val rows = store.channelRows
    val favourites = rows.filter { it.channel.favourite }
    // Design: "Favoriten" / "Alle Sender" only on the all-channels list at "Jetzt" when there are favourites.
    val sectioned = store.activeGroup == "all" && favourites.isNotEmpty() && slot == null
    val others = if (sectioned) rows.filter { !it.channel.favourite } else rows
    val lastId = store.lastChannel?.id
    @Composable fun one(row: LiveChannelRow) {
        var menu by remember { mutableStateOf(false) }
        Box {
            Box(Modifier.combinedClickable(onLongClick = { menu = true }, onClick = { tune(row.channel.id) })) { PortraitRow(store, row, slot, row.channel.id == lastId) }
            DropdownMenu(menu, { menu = false }, containerColor = Theme.raised, shape = smoothRoundedShape(Theme.cornerCard)) {
                DropdownMenuItem(text = { MenuText(translated("Einschalten")) }, onClick = { menu = false; tune(row.channel.id) })
                DropdownMenuItem(text = { MenuText(if (row.channel.favourite) translated("Aus Favoriten") else translated("Zu Favoriten")) },
                    onClick = { menu = false; store.toggleFavourite(row.channel.id) })
                row.now?.let { now ->
                    DropdownMenuItem(text = { MenuText(translated("Infos zur Sendung")) }, onClick = {
                        menu = false
                        store.nowDetail(row.channel.id) { d -> info(d ?: LiveCellDetail(row.channel.id, now.title, now.episodeTitle, row.label, row.label, null, null, null, true, row.label, translated("Einschalten"))) }
                    })
                }
                DropdownMenuItem(text = { MenuText(translated("Programm von %@", row.channel.name)) }, onClick = { menu = false; program(row.channel.id) })
                DropdownMenuItem(text = { MenuText(translated("Sender ausblenden")) }, onClick = { menu = false; store.hide(row.channel.id) })
                DropdownMenuItem(text = { MenuText(translated("Sender bearbeiten")) }, onClick = { menu = false; edit() })
            }
        }
    }
    LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = androidx.compose.foundation.layout.PaddingValues(top = top, bottom = LocalTabRoom.current + 12.dp)) {
        if (sectioned) item(key = "h-fav") { ListHeader(translated("Favoriten")) }
        if (sectioned) items(favourites, key = { it.channel.id }) { one(it) }
        if (sectioned) item(key = "h-all") { ListHeader(translated("Alle Sender")) }
        items(others, key = { if (sectioned) "a" + it.channel.id else it.channel.id }) { one(it) }
    }
}

/** The small caps section title of the portrait list ("Favoriten", "Alle Sender"). */
@Composable
private fun ListHeader(text: String) {
    Text(text.uppercase(), color = Theme.fontVeryQuiet, style = Theme.listTitle.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 1.54.sp),
        modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 8.dp).semantics { heading() })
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

/** One channel of the portrait list as designed: number, logo tile, title with the time left, progress bar, "Danach". */
@Composable
private fun PortraitRow(store: LiveStore, row: LiveChannelRow, slot: Long?, current: Boolean) {
    Row(Modifier.fillMaxWidth().height(76.dp).background(if (current) Theme.selected else Color.Transparent).semantics { contentDescription = row.label },
        verticalAlignment = Alignment.CenterVertically) {
        Text(row.channel.number, color = if (current) Theme.font else Theme.fontVeryQuiet, textAlign = TextAlign.End, maxLines = 1,
            style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal, fontFeatureSettings = "tnum"),
            modifier = Modifier.width(44.dp))
        Spacer(Modifier.width(10.dp))
        LogoTile(row.channel, 64.dp, 40.dp)
        Column(Modifier.weight(1f).padding(start = 12.dp, end = 20.dp), verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically)) {
            val small = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
            val title = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
            if (slot != null) {
                val cell = store.airingAt(row.channel.id, slot)
                val texts by produceState<de.paulherter.swiftly.rustcore.LiveRowTexts?>(null, slot, row.channel.id, store.guideRows.size) { value = store.rowTextsOf(row.channel.id, slot) }
                if (cell != null) {
                    Text(cell.title, color = Theme.font, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    texts?.rangeText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1) }
                    texts?.afterText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                } else NoData(title, small)
            } else {
                val now = row.now
                if (now != null) {
                    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(liveProgrammeName(now.title, now.episodeTitle), color = Theme.font, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        row.remainingText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1, softWrap = false) }
                    }
                    Box(Modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(Color(DesignTokens.Palette.RING_TRACK))) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth((row.progress ?: 0f).coerceIn(0f, 1f)).background(Theme.accent))
                    }
                    row.afterText?.let { Text(it, color = Theme.fontVeryQuiet, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                } else NoData(title, small)
            }
        }
    }
    Box(Modifier.padding(start = 130.dp).fillMaxWidth().height(1.dp).background(Theme.line))
}

@Composable
private fun NoData(title: androidx.compose.ui.text.TextStyle, small: androidx.compose.ui.text.TextStyle) {
    Text(translated("Keine Programmdaten"), color = Theme.fontVeryQuiet, style = title.copy(fontWeight = FontWeight.Medium), maxLines = 1)
    Text(translated("Umschalten geht trotzdem"), color = Theme.fontVeryQuiet, style = small, maxLines = 1)
}

/** One channel: logo (or initials on a hue tile), number, name, what runs now, the time left as text. No bar. */
@Composable
fun ChannelRowView(row: LiveChannelRow) {
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp).semantics { contentDescription = row.label }, verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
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
        AsyncImage(logo.url, null, Modifier.size(width, height), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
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
private val EASE_OUT = androidx.compose.animation.core.CubicBezierEasing(0.23f, 1f, 0.32f, 1f)

private fun dayIndex(store: LiveStore, origin: Long) = store.days.indexOfLast { it.dayStartUtcMs <= origin }.coerceAtLeast(0)

/** Landscape top bar of the design (`lg-top`): title, group chips, the "Jetzt" button while now is out of view, the day button. */
@Composable
private fun LandscapeTopBar(store: LiveStore, scroll: androidx.compose.foundation.ScrollState, openDays: () -> Unit) {
    val window = store.window
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val vwDp = LocalConfiguration.current.screenWidthDp - SIDE_INSET - CHANNEL_COL - SIDE_INSET
    val today = window == null || store.days.getOrNull(dayIndex(store, window.window.origin))?.isToday != false
    val nowMin = window?.let { ((it.window.now - it.window.origin) / 60_000L).toInt() } ?: 0
    // Shown when now is scrolled out of the visible part, or when another day is open (design `onScroll`).
    val showNow by remember(window, today) { derivedStateOf {
        if (window == null) false else if (!today) true else {
            val x = with(density) { scroll.value.toDp().value }; val nx = (nowMin * DP_PER_MIN).toFloat()
            !(nx >= x && nx <= x + vwDp)
        }
    } }
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = SIDE_INSET.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(translated("Live TV"), color = Theme.font, style = Theme.listTitle.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.22).sp), maxLines = 1, softWrap = false)
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            store.groups.forEach { g -> SwiftlyChip(g.title, { store.group(g.id) }, selected = g.id == store.activeGroup) }
        }
        androidx.compose.animation.AnimatedVisibility(showNow, enter = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), androidx.compose.animation.fadeIn(tween(200, easing = EASE_OUT)) + androidx.compose.animation.scaleIn(tween(200, easing = EASE_OUT), 0.96f)),
            exit = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), androidx.compose.animation.fadeOut(tween(120, easing = EASE_OUT)) + androidx.compose.animation.scaleOut(tween(120, easing = EASE_OUT), 0.96f))) {
            Row(Modifier.height(32.dp).clip(CircleShape).background(Theme.font).clickable {
                if (!today || window == null) store.jumpToNow()
                else scope.launch { scroll.animateScrollTo(with(density) { ((nowMin - 18).coerceAtLeast(0) * DP_PER_MIN).dp.roundToPx() }, tween(400, easing = androidx.compose.animation.core.CubicBezierEasing(0.77f, 0f, 0.175f, 1f))) }
            }.padding(horizontal = 12.dp).semantics { contentDescription = translated("Jetzt") }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Symbol(Glyph.Clock, 15.dp, color = Theme.reason)
                Text(translated("Jetzt"), color = Theme.reason, style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold), maxLines = 1)
            }
        }
        // The day button (design `dayb`): Lucide calendar plus the core's name of the open day; a tap opens the day sheet.
        if (store.days.isNotEmpty() && window != null) Row(Modifier.height(32.dp).clip(CircleShape).background(Theme.area).clickable(onClick = openDays).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(R.drawable.lucide_calendar), null, Modifier.size(15.dp), tint = Theme.font)
            Text(store.days.getOrNull(dayIndex(store, window.window.origin))?.title.orEmpty(), color = Theme.font,
                style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold), maxLines = 1, softWrap = false)
        }
    }
}

/** The sheet that picks the guide's day (the day chip of the page or of the landscape bar opens it). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DaysSheet(store: LiveStore, showDays: Boolean, setShowDays: (Boolean) -> Unit) {
    val window = store.window ?: return
    val activeDay = dayIndex(store, window.window.origin)
    if (showDays) ModalBottomSheet(onDismissRequest = { setShowDays(false) }, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Theme.reason) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 24.dp)) {
            Text(store.daySheetTitle, color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp), modifier = Modifier.padding(top = 4.dp, bottom = 16.dp))
            // Design `.group` / `.grow2`: one grouped card, 60 dp rows, a hairline between rows that starts 92 dp from the left.
            Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea)) {
                store.days.forEachIndexed { i, chip ->
                    Row(Modifier.fillMaxWidth().height(60.dp).clickable { store.day(chip); setShowDays(false) }.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(chip.title, color = Theme.font, style = Theme.listTitle.copy(fontWeight = if (i == activeDay) FontWeight.SemiBold else FontWeight.Medium), modifier = Modifier.weight(1f))
                        if (i == activeDay) Symbol(Glyph.Checkmark, 18.dp)
                    }
                    if (i < store.days.lastIndex) Box(Modifier.padding(start = 92.dp).fillMaxWidth().height(1.dp).background(Theme.line))
                }
            }
            Text(store.daySheetFootnote, color = Theme.fontVeryQuiet, style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), modifier = Modifier.padding(top = 10.dp, start = 4.dp, bottom = 0.dp))
        }
    }
}

/** Landscape: channel column left (sticky, 59 dp inset), ruler on top, programmes 5 dp per minute, the now line and tag; a tap does what the core says. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GuideGrid(store: LiveStore, scroll: androidx.compose.foundation.ScrollState, showDays: Boolean, setShowDays: (Boolean) -> Unit,
                      tune: (String) -> Unit, info: (LiveCellDetail) -> Unit, program: (String) -> Unit) {
    val window = store.window ?: return
    val minutes = ((window.window.end - window.window.origin) / 60_000L).toInt().coerceAtLeast(60)
    val density = LocalDensity.current
    val nowMin = ((window.window.now - window.window.origin) / 60_000L).toInt()
    val activeDay = dayIndex(store, window.window.origin)
    val today = store.days.getOrNull(activeDay)?.isToday != false
    LaunchedEffect(window.window.origin) { scroll.scrollTo(with(density) { ((nowMin - 18).coerceAtLeast(0) * DP_PER_MIN).dp.roundToPx() }.takeIf { today } ?: 0) }
    DaysSheet(store, showDays, setShowDays)
    val colWidth = (SIDE_INSET + CHANNEL_COL).dp
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().height(28.dp)) {
            Box(Modifier.width(colWidth).fillMaxHeight().padding(start = SIDE_INSET.dp, end = 8.dp), contentAlignment = Alignment.CenterStart) {
                Text(store.days.getOrNull(activeDay)?.title.orEmpty(), color = Theme.fontQuiet, maxLines = 1, softWrap = false,
                    style = Theme.listTitle.copy(fontSize = 11.sp, fontWeight = FontWeight.Normal))
            }
            Box(Modifier.weight(1f).horizontalScroll(scroll)) {
                Box(Modifier.width((minutes * DP_PER_MIN + SIDE_INSET).dp).height(28.dp)) {
                    store.ruler.forEach { t ->
                        Text(t.label, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal), maxLines = 1,
                            modifier = Modifier.padding(start = (t.minute.toInt() * DP_PER_MIN).dp, top = 6.dp))
                    }
                    if (today) NowTag(store.nowLabel, Modifier.offset(x = (nowMin * DP_PER_MIN - 20).dp, y = 5.dp))
                }
            }
        }
        LazyColumn(Modifier.fillMaxSize()) {
            items(store.guideRows.size, key = { store.guideRows[it].channelId }) { r ->
                val g = store.guideRows[r]
                val ch = store.row(g.channelId)
                Row(Modifier.fillMaxWidth().height(56.dp)) {
                    Box(Modifier.width(colWidth).fillMaxSize().clickable { program(g.channelId) }.padding(start = SIDE_INSET.dp, end = 8.dp), contentAlignment = Alignment.CenterStart) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            ch?.let { LogoTile(it.channel, 40.dp, 28.dp) }
                            Text(ch?.channel?.number.orEmpty(), color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal), maxLines = 1, softWrap = false)
                        }
                    }
                    Box(Modifier.weight(1f).horizontalScroll(scroll)) {
                        Box(Modifier.width((minutes * DP_PER_MIN + SIDE_INSET).dp).fillMaxSize()) {
                            g.cells.forEachIndexed { c, cell ->
                                val gap = cell.kind is LiveCellKind.Gap
                                val w = ((cell.endMin.toInt() - cell.startMin.toInt()) * DP_PER_MIN).coerceAtLeast(8)
                                val left = cell.startMin.toInt() * DP_PER_MIN + 1
                                val shape = smoothRoundedShape(Theme.cornerSmall)
                                Box(Modifier.padding(start = left.dp, top = 3.dp, bottom = 3.dp).width((w - 2).dp).fillMaxHeight()
                                    .clip(shape)
                                    .then(if (gap) Modifier.border(1.dp, Theme.margin, shape) else Modifier.background(if (cell.airing) Theme.raised else Theme.area))
                                    .clickable {
                                        store.activate(r, c) { a ->
                                            when (a) {
                                                is LiveActivation.Tune -> tune(a.channelId)
                                                is LiveActivation.Detail -> info(a.detail)
                                                LiveActivation.Nothing -> {}
                                            }
                                        }
                                    }.semantics { contentDescription = cell.label }) {
                                    // Title and the core's time range, as designed; the bar shows how far an airing programme is.
                                    // The core's label is "<title>, <time range>"; the time range is its tail, as the core wrote it.
                                    val time = if (gap) "" else cell.label.removePrefix(cell.title).removePrefix(", ")
                                    // Sticky title (design LT-05): the label rides the left edge of the viewport until 140 dp before the cell's end.
                                    val maxShift = (w - 2 - STICKY_KEEP_DP).coerceAtLeast(0)
                                    Column(Modifier.fillMaxHeight().padding(horizontal = 10.dp)
                                        .graphicsLayer { translationX = (scroll.value - left.dp.toPx()).coerceIn(0f, maxShift.dp.toPx()) },
                                        verticalArrangement = Arrangement.Center) {
                                        Text(if (gap) translated("Keine Programmdaten") else cell.title, color = if (gap) Theme.fontQuiet else Theme.font,
                                            style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = if (gap) FontWeight.Medium else FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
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
                            if (today) Box(Modifier.padding(start = (nowMin * DP_PER_MIN - 1).dp).width(2.dp).fillMaxSize().background(Theme.accent))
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
 */
@Composable
private fun PortraitGuide(store: LiveStore, scroll: androidx.compose.foundation.ScrollState, tune: (String) -> Unit,
                          info: (LiveCellDetail) -> Unit, program: (String) -> Unit, portrait: Boolean = true) {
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
    LaunchedEffect(w.origin) { scroll.scrollTo(with(density) { (nowX - nowLead).coerceAtLeast(0f).dp.roundToPx() }) }
    val scrolled = { scroll.value / density.density }
    // In portrait the side margin is a content margin of the scrolled rows (start and end of the scrolled content), not padding around them, so
    // cells slide out under the screen's edge instead of being cut at a line inside it.
    val pad = if (portrait) spec.margin.dp else 0.dp
    // What sticks to the visible left edge (ruler labels, channel labels, running titles) stands this much further in: in portrait the
    // iOS guide measures the edge inside its content margin, so the sticking parts keep one margin more than the tiles.
    val edgeIn = if (portrait) spec.margin else 0f
    Column(Modifier.fillMaxSize().then(if (portrait) Modifier else Modifier.padding(start = Theme.margin(true)))) {
        // The ruler: ticks in the tertiary tone, the now line's head and the teal pill with the clock (LiveGuideGrid.swift:213).
        Box(Modifier.fillMaxWidth().height(spec.ruler.dp)) {
        Row(Modifier.fillMaxSize()) {
        if (!portrait) Spacer(Modifier.width(col.dp))
        Box(Modifier.weight(1f).fillMaxHeight().clipToBounds().horizontalScroll(scroll)) {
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
        LazyColumn(Modifier.fillMaxSize().clipToBounds()) {
            items(store.guideRows.size, key = { store.guideRows[it].channelId }) { r ->
                val g = store.guideRows[r]
                val ch = store.row(g.channelId)
                Box(Modifier.fillMaxWidth().height((labelH + tileH + rowGap).dp)) {
                    Row(Modifier.fillMaxSize()) {
                    if (!portrait) Spacer(Modifier.width(col.dp))
                    // The lane: round tiles, a long stretch cut into 2-hour cells (LiveGuideGrid.swift:296); the now line crosses the
                    // whole row, the label line and the gap included, quieter than its head (`guideNowLineRowAlpha`).
                    Box(Modifier.weight(1f).fillMaxHeight().horizontalScroll(scroll)) {
                        Box(Modifier.width(content + pad * 2).fillMaxHeight().padding(horizontal = pad)) {
                            Box(Modifier.padding(top = labelH.dp).height(tileH.dp).fillMaxWidth()) {
                                g.cells.forEachIndexed { c, cell ->
                                    val start = cell.startMin.toInt(); val end = cell.endMin.toInt()
                                    val pieces = if (end <= start) listOf(start to end) else (start until end step spec.segmentMinutes).map { it to minOf(it + spec.segmentMinutes, end) }
                                    pieces.forEachIndexed { n, (from, to) ->
                                        GuideTile(store, r, c, cell, from, to, first = n == 0, nowX = nowX, scrolled = { scrolled() + edgeIn },
                                                  remaining = ch?.remainingText, clock = ::clock, tune = tune, info = info, portrait = portrait)
                                    }
                                }
                            }
                            Box(Modifier.offset(x = nowX.dp).width(spec.nowLine.dp).fillMaxHeight()
                                .background(Theme.accent.copy(alpha = SwiftlyTokens.State.guideNowLineRowAlpha)))
                        }
                    }
                    }
                    // The channel column (iOS `LiveGuideChannelLine`, landscape): logo, the number over the name, on the page's ground, standing at the left.
                    if (!portrait && ch != null) Row(Modifier.width(col.dp).height(tileH.dp).background(Theme.reason).clickable { program(g.channelId) }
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
                    if (portrait && ch != null) Row(Modifier.height(spec.label.dp).clickable { program(g.channelId) }.padding(start = (pad.value + edgeIn + spec.margin).dp, end = SwiftlyTokens.Spacing.xs.dp)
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
    // The running tile says the time left (the core's `remainingText`), later ones their time range.
    val sub = if (gap || !portrait) null else if (cell.airing) remaining else "${cell.startText}\u2013${clock(cell.end)}"
    Box(Modifier.offset(x = x.dp).width(width.dp).fillMaxHeight().clip(shape).background(Theme.area.copy(alpha = fill))
        .clickable {
            store.activate(row, cellIndex) { a ->
                when (a) {
                    is LiveActivation.Tune -> tune(a.channelId)
                    is LiveActivation.Detail -> info(a.detail)
                    LiveActivation.Nothing -> {}
                }
            }
        }.semantics { contentDescription = cell.label }) {
        // A running tile with little of it left right of the visible edge keeps one short title that floats from the visible
        // edge, cut with an ellipsis (iOS `runningShort`); the full title would end under the column.
        val restVisible = x + width - (nowX - (if (portrait) 56f else spec.nowLeadWide))
        if (cell.airing && !gap && restVisible < spec.minText + 8f + lead) {
            val box = maxOf(18f, minOf(width - 8f, restVisible - 12f))
            if (first && box >= 40f) Text(cell.title, color = titleColor, maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionDefault),
                modifier = Modifier.width(box.dp).fillMaxHeight().wrapContentHeight(Alignment.CenterVertically).layout { measurable, constraints ->
                    val placed = measurable.measure(constraints)
                    layout(placed.width, placed.height) {
                        val most = maxOf(0f, width - 4f - box - 4f).dp.toPx()
                        placed.place((4.dp.toPx() + ((scrolled() + 4f - x).dp.toPx()).coerceIn(0f, most)).toInt(), 0)
                    }
                })
            return@Box
        }
        if (!(first || gap) || width - lead - 6f < 12f) return@Box
        // The words slide with the visible left edge while the tile reaches past it, and stop at the tile's own end.
        Column(Modifier.fillMaxHeight().padding(start = lead.dp, end = 6.dp)
            // The words slide until their own right edge meets the tile's (iOS `slide = room - words width`), so a running tile
            // cut by the channel column or the screen's edge still shows its whole title at its right end.
            .then(Modifier.layout { measurable, constraints ->
                val placed = measurable.measure(constraints)
                layout(placed.width, placed.height) {
                    val slide = maxOf(0f, (width - lead - 6f).dp.toPx() - placed.width)
                    // Only a sliver of the tile is left right of the channel column: the words fade with it instead of standing cut
                    // (iOS `visible`, `guideFadeSpan`: they go once less is left than they need).
                    val visible = x + width - scrolled()
                    val fade = ((visible - placed.width / density - 8f) / SwiftlyTokens.Size.guideFadeSpan + 1f).coerceIn(0f, 1f)
                    placed.placeWithLayer((scrolled() + 8f - x - lead).dp.toPx().coerceIn(0f, slide).toInt(), 0) { alpha = fade }
                }
            }),
            verticalArrangement = Arrangement.Center) {
            Text(if (gap) translated("Keine Daten") else cell.title, color = titleColor,
                 maxLines = if (!portrait && width - lead - 6f >= 140f) 2 else 1, overflow = TextOverflow.Ellipsis,
                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionDefault))
            if (sub != null) Text(sub, color = SwiftlyTokens.Colors.textTertiary.color, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 style = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.captionSmall).copy(fontFeatureSettings = "tnum"))
        }
    }
}

/** The tag on the ruler at the now line (design `gnowtag`, a "live" badge). The clock text comes from the core (`nowLabel`); "Live" only until it arrives. */
@Composable
private fun NowTag(label: String, modifier: Modifier) {
    Row(modifier.height(18.dp).clip(smoothRoundedShape(5.dp)).background(Theme.accentQuiet).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.size(5.dp).clip(CircleShape).background(Theme.accent))
        Text(label.ifEmpty { translated("Live") }, color = Theme.accent, maxLines = 1, softWrap = false,
            style = Theme.listTitle.copy(fontSize = 10.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"))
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

/** "Sender bearbeiten": a star (favourite) and a switch (visible) in every row. */
@Composable
private fun EditChannels(store: LiveStore, done: () -> Unit) {
    // iOS `LiveEditChannels`: one switch per channel in the app's settings rows, the number under the name.
    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 560.dp)) {
        item { Text(translated("Sender bearbeiten"), color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp), modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) }
        item {
            CardView {
                store.channelRows.forEach { EditLine(store, it.channel, true) }
                store.hidden.forEach { EditLine(store, it, false) }
            }
        }
        item { Spacer(Modifier.height(24.dp)) }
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
private fun ChannelPage(store: LiveStore, channelId: String, top: androidx.compose.ui.unit.Dp, tune: (String) -> Unit, showDetail: (LiveCellDetail) -> Unit) {
    val index = store.guideRows.indexOfFirst { it.channelId == channelId }
    val channel = store.row(channelId)
    val margin = Theme.margin(LocalWide.current)
    val cells = if (index >= 0) store.guideRows[index].cells.withIndex().filter { it.value.kind !is LiveCellKind.Gap } else emptyList()
    LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(top = top + SwiftlyTokens.Spacing.sm.dp, bottom = LocalTabRoom.current)) {
        channel?.let { c ->
            item(key = "kopf") {
                Column(Modifier.fillMaxWidth().padding(horizontal = margin)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                        LogoTile(c.channel, 64.dp, 40.dp)
                        Text(translated("Sender %@", c.channel.number), style = Theme.small, color = Theme.fontQuiet, modifier = Modifier.weight(1f))
                        Symbol(if (c.channel.favourite) Glyph.HeartFilled else Glyph.Heart, 22.dp,
                               Modifier.clickable { store.toggleFavourite(channelId) }, color = Theme.font)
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
                Column(Modifier.fillMaxWidth().clickable {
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

@Composable
private fun SectionTitle(text: String) =
    Text(text, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 13.sp), modifier = Modifier.padding(top = 8.dp, bottom = 4.dp))

@Composable
private fun HitRow(store: LiveStore, hit: LiveProgramHit, airing: Boolean, tune: (String) -> Unit, open: (LiveCellDetail) -> Unit) {
    val row = store.row(hit.channelId)
    val name = row?.channel?.name.orEmpty()
    Column(Modifier.fillMaxWidth().clickable {
        if (airing) tune(hit.channelId) else open(LiveCellDetail(hit.channelId, hit.title, hit.episodeTitle, name, name, null, null, null, false, hit.metaText, translated("Einschalten")))
    }.padding(vertical = 6.dp)) {
        Text(hit.title, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(hit.metaText, color = Theme.fontQuiet,
            style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A line of the long-press menu in the app's look (`Theme.listTitle` on the raised area, like the download menu). */
@Composable
private fun MenuText(text: String) = Text(text, style = Theme.listTitle, color = Theme.font)

/** "Läuft im Live TV" in the Search tab: channels and what airs now that match, no bars, "läuft" and the time left as text. */
fun LazyGridScope.liveSearchBlock(store: LiveStore, tune: (String) -> Unit) {
    val hits = store.hits
    val channels = store.channelRows.filterIndexed { i, _ -> hits.channels.contains(i.toUInt()) }
    if (channels.isEmpty() && hits.airing.isEmpty()) return
    item(key = "live-titel", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
        Text(translated("Läuft im Live TV"), style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize), color = Theme.font, modifier = Modifier.padding(top = 4.dp, bottom = 4.dp))
    }
    items(channels.size + hits.airing.size, key = { "live-$it" }, span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) { i ->
        if (i < channels.size) Box(Modifier.clickable { tune(channels[i].channel.id) }) { ChannelRowView(channels[i]) }
        else {
            val hit = hits.airing[i - channels.size]
            val row = store.row(hit.channelId)
            Column(Modifier.fillMaxWidth().clickable { tune(hit.channelId) }.padding(vertical = 8.dp)) {
                Text(hit.title, color = Theme.font, style = Theme.listTitle.copy(fontSize = 15.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(hit.metaText, color = Theme.fontQuiet,
                    style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
