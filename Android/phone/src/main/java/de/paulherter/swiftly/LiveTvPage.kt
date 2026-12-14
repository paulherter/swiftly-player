package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import de.paulherter.swiftly.rustcore.liveUpdatedText
import de.paulherter.swiftly.rustcore.LiveActivation
import de.paulherter.swiftly.rustcore.LiveCellDetail
import de.paulherter.swiftly.rustcore.LiveCellKind
import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveGuideState
import de.paulherter.swiftly.rustcore.LiveListView
import de.paulherter.swiftly.rustcore.LiveProgramHit
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

/**
 * **The Live TV tab (phone)**, twin of `Sources/Shared/LiveTVView.swift` (iPhone): the core decides every state, row, group
 * title and word; this draws the channel list (portrait) or the guide grid (landscape) and forwards intents. No bars, no
 * LIVE badge: the time left is the core's text.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LiveTvPage(app: SwiftlyApplication, onTune: () -> Unit) {
    // Built off the composition: its state objects must not be born inside a composition snapshot that can be discarded (crash on rotation).
    var storeOrNull by remember { mutableStateOf<LiveStore?>(null) }
    LaunchedEffect(app.accountId()) { storeOrNull = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
    val store = storeOrNull
    if (store == null) { Box(Modifier.fillMaxSize().background(Theme.reason)); return }
    var searching by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var detail by remember { mutableStateOf<LiveCellDetail?>(null) }
    var channelPage by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf(false) }
    DisposableEffect(store) { store.startObserving(); store.open(); onDispose { store.close() } }
    // Tuning a channel opens the player screen (its own activity, so the system can shrink it into the small window).
    val tune: (String) -> Unit = { id -> store.select(id); onTune() }
    val margin = Theme.margin(false)
    val landscape = LocalConfiguration.current.let { it.screenWidthDp > it.screenHeightDp }
    val guideScroll = rememberScrollState()
    var showDays by remember { mutableStateOf(false) }
    /** The time chip on screen in the portrait list (`null` = "Jetzt"); the tick's UTC ms from the core's ruler. */
    var slot by remember { mutableStateOf<Long?>(null) }

    Column(Modifier.fillMaxSize().background(Theme.reason).statusBarsPadding().padding(top = if (landscape) 0.dp else 8.dp), verticalArrangement = Arrangement.spacedBy(if (landscape) 0.dp else 10.dp)) {
        if (landscape) LandscapeTopBar(store, guideScroll) { showDays = true } else
        Row(Modifier.fillMaxWidth().padding(horizontal = margin), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Text(translated("Live TV"), style = Theme.titleLarge, color = Theme.font, modifier = Modifier.weight(1f))
            Symbol(Glyph.SliderControl, 22.dp, Modifier.clickable { editing = true }.semantics { contentDescription = translated("Sender bearbeiten") })
            Symbol(Glyph.Magnifier, 22.dp, Modifier.clickable {
                searching = !searching
                if (!searching) { query = ""; store.search("") }
            }.semantics { contentDescription = translated("Suche") })
        }
        if (searching && !landscape) SearchField(query, { query = it; store.search(it) }, margin)
        if (store.groups.isNotEmpty() && !searching && !landscape) {
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = margin), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                store.groups.forEach { g -> GroupChip(g.title, g.id == store.activeGroup, star = g.id == "favourites") { store.group(g.id) } }
            }
        }
        if (!landscape && !searching && store.listView.let { it !is LiveListView.Idle && it !is LiveListView.Loading }) TimeRail(store, slot) { slot = it }
        Banner(store, margin)
        if (searching && !landscape && query.isNotEmpty()) {
            SearchResults(store, query, tune) { detail = it }
        } else when (val v = store.listView) {
            LiveListView.Idle, LiveListView.Loading -> Skeleton(margin)
            LiveListView.EmptyGroup, LiveListView.NoChannels, LiveListView.AllHidden, is LiveListView.Failed -> Notice(store, margin, { editing = true })
            else -> if (landscape) GuideGrid(store, guideScroll, showDays, { showDays = it }, tune, { detail = it }, { channelPage = it })
                    else {
                        // Pull to refresh: the core's own guide + channel refresh (`refreshAll`), the same as the "Aktualisieren" text.
                        var pulled by remember { mutableStateOf(false) }
                        LaunchedEffect(pulled) { if (pulled) { store.refreshAll(); kotlinx.coroutines.delay(800); pulled = false } }
                        androidx.compose.material3.pulltorefresh.PullToRefreshBox(pulled, onRefresh = { pulled = true }, modifier = Modifier.fillMaxSize()) {
                            ChannelList(store, slot, tune, { detail = it }, { channelPage = it })
                        }
                    }
        }
    }

    detail?.let { d ->
        ModalBottomSheet(onDismissRequest = { detail = null }, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Theme.reason) {
            DetailSheet(d) { tune(d.channelId); detail = null }
        }
    }
    if (editing) ModalBottomSheet(onDismissRequest = { editing = false }, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Theme.reason) { EditChannels(store) { editing = false } }
    channelPage?.let { id ->
        ModalBottomSheet(onDismissRequest = { channelPage = null }, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Theme.reason) {
            ChannelPage(store, id, { tune(it); channelPage = null }) { detail = it }
        }
    }
}

@Composable
private fun GroupChip(label: String, on: Boolean, star: Boolean = false, perform: () -> Unit) {
    // The app's chip style (`CapsuleChip`): selected = white capsule, otherwise the control area.
    Box(Modifier.height(32.dp).clip(CircleShape).background(if (on) Theme.font else Theme.area).clickable(onClick = perform).padding(horizontal = 12.dp)
        .semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
      Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (star) Symbol(Glyph.Star, 14.dp, color = if (on) Theme.reason else Theme.fontQuiet)
        Text(label, color = if (on) Theme.reason else Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold), maxLines = 1)
      }
    }
}

@Composable
private fun SearchField(query: String, change: (String) -> Unit, margin: androidx.compose.ui.unit.Dp) {
    Row(Modifier.padding(horizontal = margin).fillMaxWidth().heightIn(min = 40.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(Theme.cornerField))
        .background(Theme.area).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Symbol(Glyph.Magnifier, 16.dp, color = Theme.fontQuiet)
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text(translated("Sender oder Sendung"), color = Theme.fontQuiet, style = Theme.listTitle.copy(fontWeight = FontWeight.Normal))
            BasicTextField(query, change, singleLine = true, textStyle = Theme.listTitle.copy(color = Theme.font, fontWeight = FontWeight.Normal),
                cursorBrush = SolidColor(Theme.font), keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                modifier = Modifier.fillMaxWidth().focusRequester(focus))
        }
        if (query.isNotEmpty()) Symbol(Glyph.CrossCircleFilled, 18.dp, Modifier.clickable { change("") }.semantics { contentDescription = translated("Suche löschen") }, color = Theme.fontQuiet)
    }
}

/** The state banners of the core's guide state: updating, stale (with the way out), offline, back online. */
@Composable
private fun Banner(store: LiveStore, margin: androidx.compose.ui.unit.Dp) {
    val s = store.guideState
    val quiet = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal)
    Row(Modifier.padding(horizontal = margin), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        when {
            store.updatedText != null && (store.listView is LiveListView.Stale || store.listView is LiveListView.Offline) -> {
                // The channel list is the stored copy: the core's "Aktualisiert vor …" instead of the failure card.
                Text(store.updatedText.orEmpty(), color = Theme.fontQuiet, style = quiet)
                Text(translated("Aktualisieren"), color = Theme.accent, style = quiet, modifier = Modifier.clickable { store.refreshAll() })
            }
            s is LiveGuideState.Stale -> {
                Text(ago(s.fetched), color = Theme.fontQuiet, style = quiet)
                Text(translated("Aktualisieren"), color = Theme.accent, style = quiet, modifier = Modifier.clickable { store.refreshAll() })
            }
            s is LiveGuideState.NeverUpdated -> {
                Text(translated("Noch nicht aktualisiert"), color = Theme.fontQuiet, style = quiet)
                Text(translated("Aktualisieren"), color = Theme.accent, style = quiet, modifier = Modifier.clickable { store.refreshAll() })
            }
            store.listView is LiveListView.BackOnline -> Text(translated("Wieder online"), color = Theme.fontQuiet, style = quiet)
            s is LiveGuideState.Cached && s.refreshing -> Text(translated("Wird aktualisiert"), color = Theme.fontQuiet, style = quiet)
            s is LiveGuideState.Offline -> Text(translated("Kein Netz"), color = Theme.fontQuiet, style = quiet)
        }
    }
}

/** "Aktualisiert vor 2 Min." from the core, never formatted here. */
private fun ago(fetchedMs: Long): String =
    liveUpdatedText(java.util.Locale.getDefault().toLanguageTag(), System.currentTimeMillis(), fetchedMs)

@Composable
private fun Skeleton(margin: androidx.compose.ui.unit.Dp) {
    Column(Modifier.padding(horizontal = 16.dp).semantics { contentDescription = translated("Wird aktualisiert") }, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        repeat(6) { Box(Modifier.fillMaxWidth().height(56.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(Theme.corner)).background(Theme.area)) }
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
    Column(Modifier.fillMaxSize().padding(margin), verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text, color = Theme.fontQuiet, textAlign = TextAlign.Center, style = Theme.listTitle.copy(fontWeight = FontWeight.Normal))
        when (v) {
            is LiveListView.Failed -> PrimaryButton(translated("Nochmal versuchen"), stretches = false) { store.refreshAll() }
            LiveListView.EmptyGroup -> PrimaryButton(translated("Alle Sender zeigen"), stretches = false) { store.group("all") }
            LiveListView.AllHidden -> PrimaryButton(translated("Sender bearbeiten"), stretches = false, action = edit)
            else -> {}
        }
    }
}

// ---- list (portrait) ---------------------------------------------------------------------------------------------

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChannelList(store: LiveStore, slot: Long?, tune: (String) -> Unit, info: (LiveCellDetail) -> Unit, program: (String) -> Unit) {
    val listState = androidx.compose.foundation.lazy.rememberLazyListState()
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
            }
        }
    }
    LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 24.dp)) {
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

/** The time rail under the group chips: "Jetzt" and the next full hours (the core's ruler ticks, ready text). */
@Composable
private fun TimeRail(store: LiveStore, slot: Long?, pick: (Long?) -> Unit) {
    val now = store.window?.window?.now ?: 0L
    val ticks = store.ruler.filter { it.at > now && it.localMinute.toInt() == 0 }.take(5)
    Row(Modifier.padding(horizontal = 20.dp).fillMaxWidth().height(32.dp).clip(CircleShape).background(Theme.area).padding(2.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        @Composable fun segment(text: String, on: Boolean, perform: () -> Unit) {
            Box(Modifier.weight(1f).fillMaxHeight().clip(CircleShape).background(if (on) Theme.raised else Color.Transparent).clickable(onClick = perform)
                .semantics { contentDescription = text; selected = on }, contentAlignment = Alignment.Center) {
                Text(text, color = if (on) Theme.font else Theme.fontQuiet, maxLines = 1,
                    style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"))
            }
        }
        segment(translated("Jetzt"), slot == null) { pick(null) }
        ticks.forEach { t -> segment(t.label, slot == t.at) { pick(t.at) } }
    }
}

/** One channel of the portrait list as designed: number, logo tile, title with the time left, progress bar, "Danach". */
@Composable
private fun PortraitRow(store: LiveStore, row: LiveChannelRow, slot: Long?, current: Boolean) {
    Row(Modifier.fillMaxWidth().height(76.dp).background(if (current) Theme.selected else Color.Transparent).semantics { contentDescription = row.label },
        verticalAlignment = Alignment.CenterVertically) {
        Text(row.channel.number, color = if (current) Theme.accent else Theme.fontVeryQuiet, textAlign = TextAlign.End, maxLines = 1,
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
                        Text(now.title, color = Theme.font, style = title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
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
    Box(Modifier.size(width, height).clip(androidx.compose.foundation.shape.RoundedCornerShape(Theme.corner))
        .background(Color.hsv(channel.hue.toFloat(), 0.35f, 0.35f)), contentAlignment = Alignment.Center) {
        val logo = channel.logo
        if (logo != null) AsyncImage(logo.url, null, Modifier.fillMaxSize().padding(4.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
        else Text(channel.initials, color = Theme.font, style = Theme.listTitle.copy(fontSize = 13.sp))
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
            store.groups.forEach { g -> GroupChip(g.title, g.id == store.activeGroup) { store.group(g.id) } }
        }
        androidx.compose.animation.AnimatedVisibility(showNow, enter = androidx.compose.animation.fadeIn(tween(200, easing = EASE_OUT)) + androidx.compose.animation.scaleIn(tween(200, easing = EASE_OUT), 0.96f),
            exit = androidx.compose.animation.fadeOut(tween(120, easing = EASE_OUT)) + androidx.compose.animation.scaleOut(tween(120, easing = EASE_OUT), 0.96f)) {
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
                                val shape = androidx.compose.foundation.shape.RoundedCornerShape(Theme.cornerSmall)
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

/** The tag on the ruler at the now line (design `gnowtag`, a "live" badge). The clock text comes from the core (`nowLabel`); "Live" only until it arrives. */
@Composable
private fun NowTag(label: String, modifier: Modifier) {
    Row(modifier.height(18.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(5.dp)).background(Theme.accentQuiet).padding(horizontal = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.size(5.dp).clip(CircleShape).background(Theme.accent))
        Text(label.ifEmpty { translated("Live") }, color = Theme.accent, maxLines = 1, softWrap = false,
            style = Theme.listTitle.copy(fontSize = 10.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"))
    }
}

// ---- sheets ------------------------------------------------------------------------------------------------------

/** A programme: title, time, genre, text, the main button "Einschalten" (no LIVE badge, no badge wall). */
@Composable
fun DetailSheet(detail: LiveCellDetail, tune: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(detail.title, color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp))
        detail.episodeTitle?.let { Text(it, color = Theme.fontQuiet) }
        // The core's ready line (genre, length, time until it starts or left); no time is put together here.
        if (detail.metaText.isNotEmpty()) Text(detail.metaText, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 14.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum"))
        detail.overview?.let { Text(it, color = Theme.font, style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.Normal)) }
        PrimaryButton(detail.tuneLabel.ifEmpty { translated("Einschalten") }, action = tune)
        Spacer(Modifier.height(16.dp))
    }
}

/** "Sender bearbeiten": a star (favourite) and a switch (visible) in every row. */
@Composable
private fun EditChannels(store: LiveStore, done: () -> Unit) {
    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 560.dp).padding(horizontal = 20.dp)) {
        item { Text(translated("Sender bearbeiten"), color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp), modifier = Modifier.padding(vertical = 8.dp)) }
        items(store.channelRows, key = { "v" + it.channel.id }) { EditLine(store, it.channel, true) }
        items(store.hidden, key = { "h" + it.id }) { EditLine(store, it, false) }
        item { Spacer(Modifier.height(24.dp)) }
    }
}

@Composable
private fun EditLine(store: LiveStore, channel: LiveChannelCard, visible: Boolean) {
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Symbol(if (channel.favourite) Glyph.StarFilled else Glyph.Star, 20.dp, Modifier.clickable { store.toggleFavourite(channel.id) }
            .semantics { contentDescription = if (channel.favourite) translated("Aus Favoriten") else translated("Zu Favoriten") })
        Text(channel.number, color = Theme.fontQuiet)
        Text(channel.name, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Box(Modifier.semantics { contentDescription = translated("Sichtbar") }) { ToggleSwitch(visible) { store.hide(channel.id, !it) } }
    }
}

/** The channel page ("Senderseite" / "Programm von <Sender>"): what runs now and what follows, from the guide row the core serves. */
@Composable
private fun ChannelPage(store: LiveStore, channelId: String, tune: (String) -> Unit, showDetail: (LiveCellDetail) -> Unit) {
    val index = store.guideRows.indexOfFirst { it.channelId == channelId }
    val channel = store.row(channelId)
    Column(Modifier.fillMaxWidth().heightIn(max = 620.dp).padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        channel?.let { c ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                LogoTile(c.channel)
                Column(Modifier.weight(1f)) {
                    Text(c.channel.name, color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(c.channel.number, color = Theme.fontQuiet)
                }
                Symbol(if (c.channel.favourite) Glyph.HeartFilled else Glyph.Heart, 22.dp, Modifier.clickable { store.toggleFavourite(channelId) })
            }
            PrimaryButton(translated("Einschalten")) { tune(channelId) }
        }
        LazyColumn {
            if (index >= 0) {
                val cells = store.guideRows[index].cells.withIndex().filter { it.value.kind !is LiveCellKind.Gap }
                if (cells.isEmpty()) item { Text(translated("Keine Programmdaten"), color = Theme.fontQuiet, modifier = Modifier.padding(top = 8.dp)) }
                items(cells.size) { i ->
                    val (c, cell) = cells[i]
                    Column(Modifier.fillMaxWidth().clickable {
                        store.activate(index, c) { a ->
                            when (a) {
                                is LiveActivation.Tune -> tune(a.channelId)
                                is LiveActivation.Detail -> showDetail(a.detail)
                                LiveActivation.Nothing -> {}
                            }
                        }
                    }.padding(vertical = 8.dp)) {
                        Text(cell.title, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(cell.label, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), maxLines = 1)
                    }
                }
            }
        }
    }
}

/** Programme search: "Sender" and "Sendungen" (airing now: "läuft" plus the time left as text; later ones as a sheet). */
@Composable
private fun SearchResults(store: LiveStore, query: String, tune: (String) -> Unit, open: (LiveCellDetail) -> Unit) {
    val channels = store.channelRows.filterIndexed { i, _ -> store.hits.channels.contains(i.toUInt()) }
    val hits = store.hits
    if (channels.isEmpty() && hits.airing.isEmpty() && hits.later.isEmpty()) {
        Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(translated("Nichts gefunden für „%@“.", query), color = Theme.fontQuiet)
            Text(translated("Suche löschen"), color = Theme.accent, modifier = Modifier.clickable { store.search("") })
        }
        return
    }
    LazyColumn(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
        if (channels.isNotEmpty()) {
            item { SectionTitle(translated("Sender")) }
            items(channels, key = { "c" + it.channel.id }) { row -> Box(Modifier.clickable { tune(row.channel.id) }) { ChannelRowView(row) } }
        }
        if (hits.airing.isNotEmpty() || hits.later.isNotEmpty()) {
            item { SectionTitle(translated("Sendungen")) }
            items(hits.airing.size) { HitRow(store, hits.airing[it], true, tune, open) }
            items(hits.later.size) { HitRow(store, hits.later[it], false, tune, open) }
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

/**
 * Home row "Läuft gerade" (twin of `LiveNowShelf`): "Weiter auf <letzter Sender>" first, then what airs now. A tap tunes and opens the player.
 * The page loads the store; with no Live TV (the core's tabs) it draws nothing.
 */
@Composable
fun LiveNowShelf(store: LiveStore?, tune: (String) -> Unit) {
    if (store == null || LiveTvTab !in store.tabs || (store.onNow.isEmpty() && store.lastChannel == null)) return
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(translated("Läuft gerade"), color = Theme.font, style = Theme.titleLarge.copy(fontSize = 20.sp), modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Theme.edgeSpacing), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            store.lastChannel?.let { last -> ShelfCard(translated("Weiter auf %@", last.name), last.number, last) { tune(last.id) } }
            store.onNow.forEach { card ->
                ShelfCard(card.program.title, store.row(card.channel.id)?.remainingText ?: card.channel.name, card.channel) { tune(card.channel.id) }
            }
        }
    }
}

private val LiveTvTab = de.paulherter.swiftly.rustcore.AppTab.LIVE_TV

@Composable
private fun ShelfCard(title: String, sub: String, channel: LiveChannelCard, perform: () -> Unit) {
    Column(Modifier.width(160.dp).clip(androidx.compose.foundation.shape.RoundedCornerShape(Theme.corner)).clickable(onClick = perform).semantics { contentDescription = "$title, $sub" },
        verticalArrangement = Arrangement.spacedBy(6.dp)) {
        LogoTile(channel, 96.dp, 60.dp)
        Text(title, color = Theme.font, style = Theme.listTitle.copy(fontSize = 14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(sub, color = Theme.fontQuiet, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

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
