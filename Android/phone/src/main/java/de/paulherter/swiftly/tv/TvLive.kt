package de.paulherter.swiftly.tv

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import coil3.compose.AsyncImage
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.clockText
import de.paulherter.swiftly.rustcore.*
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.*
import java.util.UUID

/**
 * **Live TV on Android TV: the screen's one model over the core's `LiveTvVm`** (twin of `TVLiveModel` on tvOS).
 * Nothing is decided here: the core owns the channel list, the guide, the session and the player; this class mirrors their
 * parts into Compose state (re-read when a part's version moved) and forwards intents. Texts (failures, remaining
 * time, titles) come from the core.
 */
class TvLiveModel private constructor(
    private val app: SwiftlyApplication, private val scope: CoroutineScope, val engine: TvLiveEngine,
    private val live: LiveTv, val vm: LiveTvVm, private val suffix: String,
) {
    private val channels = vm.channels()
    private val guide = vm.guide()
    private val prefs = app.getSharedPreferences("live-tv", 0)

    var guideState by mutableStateOf<LiveGuideState>(LiveGuideState.Idle); private set
    var body by mutableStateOf<LiveGuideBody>(LiveGuideBody.Grid); private set
    var window by mutableStateOf<LiveGuideWindowPart?>(null); private set
    var ruler by mutableStateOf<List<LiveRulerTick>>(emptyList()); private set
    var days by mutableStateOf<List<LiveDayChip>>(emptyList()); private set
    var groups by mutableStateOf<List<LiveChannelGroup>>(emptyList()); private set
    var activeGroup by mutableStateOf(""); private set
    var channelRows by mutableStateOf<List<LiveChannelRow>>(emptyList()); private set
    var guideRows by mutableStateOf<List<LiveGuideRow>>(emptyList()); private set
    var phase by mutableStateOf<LivePhase>(LivePhase.Idle); private set
    var waitingForPicture by mutableStateOf(false); private set
    var entry by mutableStateOf(LiveEntryPart("", null)); private set
    var busy by mutableStateOf<LiveBusy?>(null); private set
    var tabs by mutableStateOf(vm.state().tabs); private set
    var onNow by mutableStateOf<List<LiveOnNowCard>>(emptyList()); private set
    var lastChannel by mutableStateOf<LiveChannelCard?>(null); private set
    var hits by mutableStateOf(LiveSearchHits(emptyList(), emptyList(), emptyList())); private set
    var searchText by mutableStateOf(""); private set
    /** Whether the server offers Live TV at all (the settings switch is greyed without it). */
    var available by mutableStateOf(false); private set
    var hintSeen by mutableStateOf(prefs.getBoolean("hintSeen", false)); private set
    private val jobs = mutableListOf<Job>()

    fun startObserving() {
        stopObserving()
        val g = guide; val c = channels; val v = vm
        val sg = g.version(); val sc = c.version(); val ss = v.sessionVersion(); val sf = v.version()
        jobs += scope.launch { follow(sg) { g.changed(it) } }
        jobs += scope.launch { follow(sc) { c.changed(it) } }
        jobs += scope.launch { follow(ss) { v.sessionChanged(it) } }
        jobs += scope.launch { follow(sf) { v.changed(it) } }
        // The typing pause of the number entry is the core's; the host only moves its clock.
        jobs += scope.launch { while (isActive) { delay(250); c.tick(); persist(c.takeEffects()) } }
    }

    fun stopObserving() { jobs.forEach { it.cancel() }; jobs.clear() }

    private suspend fun follow(from: ULong, changed: suspend (ULong) -> Change) {
        var seen = from
        while (currentCoroutineContext().isActive) {
            val change = try { changed(seen) } catch (e: CancellationException) { throw e } catch (e: Exception) { return }
            seen = change.version
            refresh()
        }
    }

    fun refresh() {
        guideState = guide.state().state
        body = guide.body()
        window = guide.window()
        ruler = guide.ruler()
        days = guide.days()
        groups = channels.groups()
        activeGroup = channels.activeGroup()
        val count = window?.channels ?: 0u
        channelRows = channels.rows(0u, count)
        guideRows = guide.rows(0u, count)
        tabs = vm.state().tabs
        busy = vm.state().busy
        val s = vm.session()
        phase = s.phase
        waitingForPicture = s.waitingForPicture
        entry = channels.entry()
        onNow = channels.onNow()
        lastChannel = channels.lastChannel()
        hits = channels.search()
        persist(channels.takeEffects())
    }

    /** The settings the core hands back (`liveFavoritenLokal`, `liveVersteckt`, `liveSortierung`), kept per account. */
    private fun persist(effects: List<LiveChannelsEffect>) {
        for (e in effects) when (e) {
            is LiveChannelsEffect.SaveLocalFavourites -> prefs.edit().putString("fav$suffix", e.channelIds.joinToString("\n")).apply()
            is LiveChannelsEffect.SaveHidden -> prefs.edit().putString("hidden$suffix", e.channelIds.joinToString("\n")).apply()
            is LiveChannelsEffect.SaveSort -> prefs.edit().putString("sort$suffix", e.key).apply()
            is LiveChannelsEffect.Tune -> select(e.channelId)
            else -> {}
        }
    }

    private fun send(i: LiveChannelsIntent) = persist(channels.send(i))
    fun open() {
        send(LiveChannelsIntent.Open); guide.send(LiveGuideIntent.Open)
        send(LiveChannelsIntent.Visible(true)); guide.send(LiveGuideIntent.Visible(true)); refresh()
    }
    fun close() { send(LiveChannelsIntent.Visible(false)); guide.send(LiveGuideIntent.Visible(false)) }
    fun group(id: String) { send(LiveChannelsIntent.Group(id)); guide.send(LiveGuideIntent.Group(id)) }
    fun day(d: LiveDayChip) = guide.send(LiveGuideIntent.Day(d.dayStartUtcMs))
    fun search(text: String) { searchText = text; send(LiveChannelsIntent.Search(text)); guide.send(LiveGuideIntent.Search(text)); refresh() }
    /** The setting `liveAktiv` (default on): the core decides the tab from it and the server's Live TV. */
    fun setEnabled(on: Boolean) { runCatching { vm.sendTabs(AppTabsIntent.LiveEnabled(on)) }; refresh() }
    fun jumpToNow() = guide.send(LiveGuideIntent.JumpToNow)
    fun refreshGuide() { guide.send(LiveGuideIntent.Refresh); send(LiveChannelsIntent.Refresh) }
    fun focused(row: UInt) = guide.send(LiveGuideIntent.Focused(row))
    fun select(id: String) { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] select"); vm.select(id) }
    fun zapUp() { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] zap up"); vm.sendSession(LiveSessionIntent.ZapUp) }
    fun zapDown() { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] zap down"); vm.sendSession(LiveSessionIntent.ZapDown) }
    fun retry() = vm.sendSession(LiveSessionIntent.Retry)
    fun stop() = vm.sendSession(LiveSessionIntent.Stop)
    fun digit(d: Int) = send(LiveChannelsIntent.Digit(d.toUByte(), System.currentTimeMillis()))
    fun separator() = send(LiveChannelsIntent.Separator(System.currentTimeMillis()))
    fun previous() = send(LiveChannelsIntent.PreviousChannel)
    fun toggleFavourite(id: String) = send(LiveChannelsIntent.ToggleFavourite(id))
    fun hide(id: String) = send(LiveChannelsIntent.Hide(id, true))
    fun failureText(f: LiveTuneFailure): LiveTuneFailureText = vm.tuneFailureText(f)
    fun menuChannels(group: String): List<LiveChannelCard> = channels.miniList(group)
    fun tracks(): PlayerTracks = vm.player().tracks()
    fun changeTracks(audio: Long?, subtitle: Long?) = vm.changeTracks(audio, subtitle)
    fun endOther(id: String) = vm.endSession(id)
    fun markHintSeen() { hintSeen = true; prefs.edit().putBoolean("hintSeen", true).apply() }
    fun neighbour(row: UInt, cell: UInt, dir: LiveDir) = guide.neighbour(row, cell, dir)
    fun cellAt(row: UInt, at: Long) = guide.cellAt(row, at)
    fun initialFocus() = guide.initialFocus()
    fun activate(row: UInt, cell: UInt) = guide.activate(row, cell)
    fun detail(row: UInt, cell: UInt) = guide.cellDetail(row, cell)

    fun release() { stopObserving(); engine.release() }

    companion object {
        /** `null` without a session the core can serve. */
        fun make(app: SwiftlyApplication, scope: CoroutineScope): TvLiveModel? {
            val account = app.rk.account() ?: return null
            val core = app.rk.core()
            // The zone is asked at every use: DST changes are followed without a new call.
            core.setTimeZone(object : TimeZoneSource {
                override fun offsetMinutes(utcMs: Long): Int =
                    java.time.ZoneId.systemDefault().rules.getOffset(java.time.Instant.ofEpochMilli(utcMs)).totalSeconds / 60
            })
            val language = if (java.util.Locale.getDefault().language == "de") "de" else "en"
            val suffix = account.hashCode().toString()
            val sp = app.getSharedPreferences("live-tv", 0)
            fun saved(key: String) = sp.getString(key + suffix, "").orEmpty().split("\n").filter { it.isNotEmpty() }
            return try {
                val engine = TvLiveEngine(app)
                val live = core.liveTv(account, language, 1_000_000_000L)
                val vm = live.liveTvVm(
                    engine, PlayerPrefs(10, 10, false, false, false, false, 0, false), UUID.randomUUID().toString(),
                    AppTabInputs(false, app.store.rememberValue("liveAktiv") != "0", true, true, false, emptyList(), 0u), saved("fav"), saved("hidden"))
                // The engine's events reach the live player's core model (first frame, load failure); strong reference on purpose.
                val player = vm.player()
                engine.events = { e ->
                    player.engineEvent(e)
                    if (e is PlayerEngineEvent.FirstFrame) vm.sendSession(LiveSessionIntent.FirstFrame)
                }
                TvLiveModel(app, scope, engine, live, vm, suffix).also { m ->
                    scope.launch {
                        val on = runCatching { live.availability().enabled }.getOrDefault(false)
                        vm.sendTabs(AppTabsIntent.LiveAvailability(on))
                        m.available = on
                        m.refresh()
                    }
                }
            } catch (e: Exception) { null }
        }
    }
}

// ---- the page: header with the focused programme, chips, ruler, grid ----------------------------------------

private val cellHeight = tvDp(DesignTokens.Tv.SIZE_GUIDE_ROW)
private val cellGap = tvDp(DesignTokens.Tv.SPACE_GUIDE_CELL_GAP)
private val perMinute = tvDp(DesignTokens.Tv.SIZE_GUIDE_POINTS_PER_MINUTE)
private val channelColumn = tvDp(DesignTokens.Tv.SIZE_GUIDE_CHANNEL_COLUMN)
private val rulerHeight = tvDp(DesignTokens.Tv.SIZE_GUIDE_RULER)

@Composable
fun TvLivePage(live: TvLiveModel, onTune: () -> Unit) {
    var focus by remember { mutableStateOf<LiveFocus?>(null) }
    var scrollMin by remember { mutableIntStateOf(0) }
    var detail by remember { mutableStateOf<LiveCellDetail?>(null) }
    var searching by remember { mutableStateOf(false) }
    val gridFocus = remember { FocusRequester() }
    val chipFocus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    DisposableEffect(live) { live.startObserving(); live.open(); onDispose { live.close(); live.stopObserving() } }
    val viewport = ((1920 - 2 * 160 - 360) / 4)  // minutes that fit next to the channel column (tvOS points)
    val now = live.window?.let { ((it.window.now - it.window.origin) / 60_000).toInt() } ?: 0
    LaunchedEffect(live.window?.version, live.guideRows.size) {
        if (focus == null && live.guideRows.isNotEmpty()) focus = live.initialFocus()
    }
    // The bar's Down goes straight to the grid cell (the chips are reached with Up from the first row): see `TvMain`.
    DisposableEffect(gridFocus) { TvLiveHolder.grid = gridFocus; onDispose { if (TvLiveHolder.grid === gridFocus) TvLiveHolder.grid = null } }
    fun reveal(f: LiveFocus) {
        val row = live.guideRows.getOrNull(f.row.toInt()) ?: return
        val cell = row.cells.getOrNull(f.cell.toInt()) ?: return
        var t = scrollMin
        while (cell.startMin.toInt() < t) t -= 30
        while (cell.startMin.toInt() >= t + viewport) t += 30
        scrollMin = maxOf(0, t)
    }
    Column(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.edgeTop + TvTheme.stripHeight + 8.dp, bottom = TvTheme.edgeTop)) {
        Column(Modifier.height(96.dp), verticalArrangement = Arrangement.Bottom) {
            val d = focus?.let { live.detail(it.row, it.cell) }
            if (d != null) {
                Text(d.title, style = TvTheme.titleLarge, color = Theme.font, maxLines = 1)
                d.episodeTitle?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 1) }
                Text((if (d.airing) listOfNotNull(d.timeRange, d.remainingInline, d.genre) else listOfNotNull(d.timeText, d.genre)).joinToString(" · "), style = TvTheme.small, color = Theme.fontVeryQuiet, maxLines = 1)
            } else Text(translated("Live TV"), style = TvTheme.titleLarge, color = Theme.font)
        }
        Row(Modifier.height(TvTheme.chipHeight + 12.dp).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically) {
            TvChip(translated("Suchen"), searching, modifier = if (live.groups.none { live.activeGroup == it.id }) Modifier.focusRequester(chipFocus) else Modifier) { searching = true }
            live.groups.forEach { g -> TvChip(g.title, live.activeGroup == g.id, modifier = if (live.activeGroup == g.id) Modifier.focusRequester(chipFocus) else Modifier) { live.group(g.id) } }
            Spacer(Modifier.width(14.dp))
            live.days.forEach { d ->
                TvChip(when (val l = d.label) { is LiveDayLabel.Today -> translated("Heute"); is LiveDayLabel.Tomorrow -> translated("Morgen")
                    is LiveDayLabel.Weekday -> java.time.DayOfWeek.of(l.index.toInt() + 1).getDisplayName(java.time.format.TextStyle.SHORT, java.util.Locale.getDefault()) }, d.isToday) { live.day(d) }
            }
            if (now < scrollMin || now > scrollMin + viewport) TvChip(translated("‹ Jetzt"), false) { live.jumpToNow(); scrollMin = maxOf(0, now - 10) }
        }
        if (searching) {
            TvLiveSearch(live, onTune = { id -> live.select(id); searching = false; live.search(""); onTune() },
                onLater = { hit ->
                    val row = live.channelRows.indexOfFirst { it.channel.id == hit.channelId }
                    if (row >= 0) live.cellAt(row.toUInt(), hit.start)?.let { c -> detail = live.detail(row.toUInt(), c) }
                    searching = false; live.search("")
                }, close = { searching = false; live.search("") })
        } else when (val s = live.guideState) {
            is LiveGuideState.Idle, is LiveGuideState.Loading -> Notice(translated("Lädt …"))
            is LiveGuideState.Empty -> Notice(translated("Keine Programmdaten"))
            is LiveGuideState.NoLiveTv -> Notice(translated("Auf diesem Server gibts kein Live TV."))
            else -> when (val b = live.body) {
                is LiveGuideBody.EmptyGroup -> Column { Notice(b.text); TvButton(translated("Alle Sender zeigen")) { live.group("all") } }
                is LiveGuideBody.Grid -> {
                    val fetched = when (s) { is LiveGuideState.Stale -> s.fetched; is LiveGuideState.Offline -> s.fetched; is LiveGuideState.Cached -> s.fetched; else -> null }
                    if (s is LiveGuideState.Stale || s is LiveGuideState.Offline) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        if (fetched != null && fetched > 0) {
                            val lang = if (java.util.Locale.getDefault().language == "de") "de" else "en"
                            Text(liveUpdatedText(lang, System.currentTimeMillis(), fetched), style = TvTheme.small, color = Theme.fontQuiet)
                        }
                        TvButton(translated("Aktualisieren"), height = TvTheme.chipHeight) { live.refreshGuide() }
                    }
                    Grid(live, focus, scrollMin, now, gridFocus, onMove = { dir ->
                        val cur = focus
                        if (cur != null) when (val n = live.neighbour(cur.row, cur.cell, dir)) {
                            is LiveNeighbour.Cell -> { focus = n.focus; if (dir == LiveDir.UP || dir == LiveDir.DOWN) live.focused(n.focus.row); reveal(n.focus) }
                            is LiveNeighbour.Paged -> live.cellAt(n.row, n.at)?.let { c -> focus = LiveFocus(n.row, c); reveal(focus!!) }
                            is LiveNeighbour.Edge -> if (dir == LiveDir.UP) { if (runCatching { chipFocus.requestFocus() }.isFailure) manager.moveFocus(FocusDirection.Up) }
                        }
                    }, onOk = {
                        val cur = focus
                        if (cur != null) when (val a = live.activate(cur.row, cur.cell)) {
                            is LiveActivation.Tune -> { live.select(a.channelId); onTune() }
                            is LiveActivation.Detail -> detail = a.detail
                            else -> {}
                        }
                    })
                }
            }
        }
    }
    BackHandler(enabled = detail != null) { detail = null }
    BackHandler(enabled = searching && detail == null) { searching = false; live.search("") }
    detail?.let { d ->
        Panel(onBack = { detail = null }) {
            Text(d.title, style = TvTheme.titleLarge, color = Theme.font)
            Text((if (d.airing) listOfNotNull(d.timeRange, d.remainingInline, d.genre) else listOfNotNull(d.timeText, d.genre)).joinToString(" · "), style = TvTheme.small, color = Theme.fontQuiet)
            d.overview?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = 12.dp)) }
            if (d.airing) Box(Modifier.padding(top = 20.dp)) { TvButton(translated("Einschalten")) { live.select(d.channelId); detail = null; onTune() } }
        }
    }
}

@Composable
private fun Notice(text: String) = Box(Modifier.fillMaxWidth().padding(top = 40.dp)) { Text(text, style = TvTheme.body, color = Theme.fontQuiet) }

@Composable
private fun Grid(live: TvLiveModel, focus: LiveFocus?, scrollMin: Int, now: Int, requester: FocusRequester, onMove: (LiveDir) -> Unit, onOk: () -> Unit) {
    var hasFocus by remember { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize().focusRequester(requester).onFocusChanged { hasFocus = it.hasFocus }.focusable().onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent e.key in setOf(Key.DirectionCenter, Key.Enter, Key.DirectionUp, Key.DirectionDown, Key.DirectionLeft, Key.DirectionRight)
        when (e.key) {
            Key.DirectionUp -> { onMove(LiveDir.UP); true }
            Key.DirectionDown -> { onMove(LiveDir.DOWN); true }
            Key.DirectionLeft -> { onMove(LiveDir.LEFT); true }
            Key.DirectionRight -> { onMove(LiveDir.RIGHT); true }
            Key.DirectionCenter, Key.Enter -> { onOk(); true }
            else -> false
        }
    }) {
        val fit = maxOf(1, ((maxHeight - rulerHeight) / (cellHeight + cellGap)).toInt())
        val focusRow = focus?.row?.toInt() ?: 0
        val first = maxOf(0, minOf(focusRow - 2, maxOf(0, live.guideRows.size - fit)))
        val last = minOf(live.guideRows.size, first + fit)
        Box(Modifier.fillMaxWidth().height(rulerHeight)) {
            live.ruler.forEach { t ->
                val x = (t.minute.toInt() - scrollMin) * perMinute.value
                if (x >= 0) Text(t.label, style = TvTheme.small, color = Theme.fontQuiet, modifier = Modifier.offset(x = channelColumn + x.dp))
            }
        }
        Box(Modifier.padding(top = rulerHeight).fillMaxSize().clip(androidx.compose.ui.graphics.RectangleShape)) {
            for (index in first until last) {
                val row = live.guideRows[index]
                val channel = live.channelRows.getOrNull(index)
                Row(Modifier.offset(y = (cellHeight + cellGap) * (index - first)).height(cellHeight)) {
                    Column(Modifier.width(channelColumn), verticalArrangement = Arrangement.Center) {
                        Text(channel?.channel?.number.orEmpty(), style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1)
                        Text(channel?.channel?.name.orEmpty(), style = TvTheme.tile, color = Theme.font, maxLines = 1)
                        channel?.remainingText?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, maxLines = 1) }
                    }
                    Box(Modifier.fillMaxWidth().clip(androidx.compose.ui.graphics.RectangleShape)) {
                        row.cells.forEachIndexed { ci, cell ->
                            val on = hasFocus && focus?.row?.toInt() == index && focus.cell.toInt() == ci
                            val gap = cell.kind is LiveCellKind.Gap
                            val x = (cell.startMin.toInt() - scrollMin) * perMinute.value
                            val w = maxOf(0f, (cell.endMin - cell.startMin).toInt() * perMinute.value - cellGap.value)
                            Text(if (gap) translated("Keine Programmdaten") else cell.title, style = TvTheme.tile,
                                color = if (on) Theme.reason else if (gap) Theme.fontVeryQuiet else Theme.font, maxLines = 2,
                                modifier = Modifier.offset(x = x.dp).width(w.dp).height(cellHeight).clip(smoothRoundedShape(TvTheme.corner))
                                    .background(if (on) Theme.font else Theme.area).padding(horizontal = 9.dp, vertical = 6.dp))
                        }
                    }
                }
            }
            val nx = (now - scrollMin) * perMinute.value
            if (nx >= 0) Box(Modifier.offset(x = channelColumn + nx.dp).width(1.dp).fillMaxHeight().background(Color.White.copy(alpha = 0.28f)))
        }
    }
}

@Composable
private fun Panel(onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val r = remember { FocusRequester() }
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); runCatching { r.requestFocus() } }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.75f)).focusRequester(r).focusable()
        .onPreviewKeyEvent { if (it.key == Key.Back && it.type == KeyEventType.KeyUp) { onBack(); true } else false },
        contentAlignment = Alignment.Center) {
        Column(Modifier.width(560.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.reason).padding(32.dp), content = content)
    }
}

// ---- the player: only the picture; Up/Down and CH+/CH- zap, OK opens the list, Menu or long OK "Ton und Untertitel" ----

@Composable
fun TvLivePlayer(live: TvLiveModel, onClose: () -> Unit) {
    var listOpen by remember { mutableStateOf(false) }
    var tracksOpen by remember { mutableStateOf(false) }
    var hint by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val phase = live.phase
    val failed = phase is LivePhase.Failed
    DisposableEffect(live) { live.vm.sendSession(LiveSessionIntent.Visible(true)); onDispose { live.vm.sendSession(LiveSessionIntent.Visible(false)) } }
    LaunchedEffect(Unit) {
        runCatching { focus.requestFocus() }
        if (!live.hintSeen) { live.markHintSeen(); hint = true; delay(6000); hint = false }
    }
    LaunchedEffect(listOpen, tracksOpen, failed) { if (!listOpen && !tracksOpen && !failed) { delay(TvTheme.focusDeadline); runCatching { focus.requestFocus() } } }
    var okDownAt by remember { mutableLongStateOf(0L) }
    // Back is the system's (not a key event on TV): a panel closes first, then the player (which ends the stream).
    BackHandler { when { tracksOpen -> tracksOpen = false; listOpen -> listOpen = false; else -> { live.stop(); onClose() } } }
    Box(Modifier.fillMaxSize().background(Color.Black).focusRequester(focus).focusable().onPreviewKeyEvent { e ->
        val nk = e.nativeKeyEvent
        val down = e.type == KeyEventType.KeyDown
        if (listOpen || tracksOpen) return@onPreviewKeyEvent false
        when (nk.keyCode) {
            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_CHANNEL_UP -> { if (down && nk.repeatCount == 0) live.zapUp(); true }
            KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_CHANNEL_DOWN -> { if (down && nk.repeatCount == 0) live.zapDown(); true }
            KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> {
                // A long OK is "Ton und Untertitel" (the D-pad twin of the swipe down on Apple TV); a short OK opens the list.
                if (failed) return@onPreviewKeyEvent false
                if (down && nk.repeatCount == 0) okDownAt = System.currentTimeMillis()
                if (down && nk.repeatCount > 0 && System.currentTimeMillis() - okDownAt > 500 && !tracksOpen) { tracksOpen = true; okDownAt = 0 }
                if (!down && okDownAt != 0L) { listOpen = true; okDownAt = 0 }
                true
            }
            KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_INFO -> { if (down) tracksOpen = true; true }
            KeyEvent.KEYCODE_BACK -> { if (!down) { live.stop(); onClose() }; true }
            in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> { if (down && nk.repeatCount == 0) live.digit(nk.keyCode - KeyEvent.KEYCODE_0); true }
            KeyEvent.KEYCODE_PERIOD, KeyEvent.KEYCODE_NUMPAD_DOT, KeyEvent.KEYCODE_COMMA -> { if (down) live.separator(); true }
            KeyEvent.KEYCODE_LAST_CHANNEL -> { if (down) live.previous(); true }
            else -> false
        }
    }) {
        AndroidView(factory = { live.engine.surface.also { (it.parent as? android.view.ViewGroup)?.removeView(it) } }, modifier = Modifier.fillMaxSize())
        when (phase) {
            is LivePhase.Failed -> FailureCard(live, phase.failure)
            is LivePhase.Opening, is LivePhase.Selecting, is LivePhase.Retuning -> Box(Modifier.fillMaxSize(), Alignment.Center) { Text("…", style = TvTheme.titleLarge, color = Theme.font) }
            else -> {
                if (live.waitingForPicture) Box(Modifier.fillMaxSize(), Alignment.Center) { Text("…", style = TvTheme.titleLarge, color = Theme.font) }
                val id = (phase as? LivePhase.Playing)?.channelId
                val row = live.channelRows.firstOrNull { it.channel.id == id }
                if (row != null) Column(Modifier.align(Alignment.BottomStart).padding(TvTheme.edgePage)) {
                    Text("${row.channel.number}  ${row.channel.name}", style = TvTheme.titleLarge, color = Theme.font)
                    Text(listOfNotNull(row.now?.title, row.remainingText).joinToString(" · "), style = TvTheme.body, color = Theme.fontQuiet)
                }
            }
        }
        if (live.entry.digits.isNotEmpty()) Text(listOfNotNull(live.entry.digits, live.entry.candidate?.name).joinToString("  "),
            style = TvTheme.titleLarge, color = Theme.font, modifier = Modifier.align(Alignment.TopEnd).padding(TvTheme.edgePage)
                .clip(smoothRoundedShape(TvTheme.corner)).background(Theme.reason.copy(alpha = 0.8f)).padding(horizontal = 20.dp, vertical = 10.dp))
        if (hint) Text(translated("↑ ↓ Sender wechseln · OK Senderliste · Menü: Ton und Untertitel"), style = TvTheme.small, color = Theme.font,
            modifier = Modifier.align(Alignment.TopCenter).padding(top = TvTheme.edgeTop).clip(smoothRoundedShape(TvTheme.cornerArea))
                .background(Theme.reason.copy(alpha = 0.7f)).padding(horizontal = 24.dp, vertical = 10.dp))
        if (listOpen) Panel(onBack = { listOpen = false }) {
            val items = remember { live.menuChannels(live.activeGroup) }
            LazyColumn(Modifier.height(480.dp)) {
                items(items, key = { it.id }) { c -> TvRow("${c.number}  ${c.name}", false) { live.select(c.id); listOpen = false } }
            }
        }
        if (tracksOpen) Panel(onBack = { tracksOpen = false }) {
            val t = remember { live.tracks() }
            LazyColumn(Modifier.height(480.dp)) {
                item { Text(translated("Ton"), style = TvTheme.titleLarge, color = Theme.font) }
                items(t.audio, key = { "a${it.index}" }) { r -> TvRow(r.label, r.selected) { live.changeTracks(r.index, null); tracksOpen = false } }
                item { Text(translated("Untertitel"), style = TvTheme.titleLarge, color = Theme.font, modifier = Modifier.padding(top = 20.dp)) }
                item { TvRow(translated("Aus"), t.subtitlesOff) { live.changeTracks(null, -1); tracksOpen = false } }
                items(t.subtitles, key = { "s${it.index}" }) { r -> TvRow(r.label, r.selected) { live.changeTracks(null, r.index); tracksOpen = false } }
            }
        }
    }
}

@Composable
private fun TvRow(text: String, on: Boolean, perform: () -> Unit) {
    FocusArea(Modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
        Text((if (on) "✓  " else "") + text, style = TvTheme.tile, color = if (focus) Theme.reason else Theme.font, maxLines = 1,
            modifier = Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) Theme.font else Color.Transparent).padding(14.dp))
    }
}

@Composable
private fun BoxScope.FailureCard(live: TvLiveModel, failure: LiveTuneFailure) {
    val text = live.failureText(failure)
    val r = remember { FocusRequester() }
    LaunchedEffect(failure) { delay(TvTheme.focusDeadline); runCatching { r.requestFocus() } }
    Column(Modifier.align(Alignment.Center).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.reason.copy(alpha = 0.85f)).padding(40.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Text(text.text, style = TvTheme.titleLarge, color = Theme.font)
        text.detail?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            TvButton(translated("Erneut versuchen"), modifier = Modifier.focusRequester(r)) { live.retry() }
            val other = live.busy?.candidates?.firstOrNull()
            if (failure is LiveTuneFailure.TunerBusy && failure.canEnd && other != null)
                TvButton(translated("Anderen Stream beenden")) { live.endOther(other.sessionId) }
        }
    }
}

// ---- wiring into the main screen (one model for the page and the player) -------------------------------------

/** The one Live TV model of the running TV app and whether its player is on screen. */
object TvLiveHolder {
    var model by mutableStateOf<TvLiveModel?>(null)
    var playing by mutableStateOf(false)
    /** The guide grid's focus target while the page is on screen; the top bar hands Down to it. */
    var grid: FocusRequester? = null
    /** The core's tab list decides whether the "Live TV" tab exists. */
    val tabOn: Boolean get() = model?.tabs?.tabs?.contains(AppTab.LIVE_TV) == true
}

@Composable
fun TvLiveSetup(app: SwiftlyApplication) {
    val scope = rememberCoroutineScope()
    LaunchedEffect(app.rk) {
        if (TvLiveHolder.model == null) TvLiveHolder.model = withContext(Dispatchers.IO) { TvLiveModel.make(app, scope) }
    }
}

@Composable
fun TvLiveHost() {
    val m = TvLiveHolder.model ?: return
    TvLivePage(m) { TvLiveHolder.playing = true }
}

@Composable
fun TvLiveOverlay() {
    val m = TvLiveHolder.model ?: return
    if (TvLiveHolder.playing) TvLivePlayer(m) { TvLiveHolder.playing = false }
}

// ---- search in the guide: the TV keyboard on the left, channels and programmes as rows on the right -------------

@Composable
private fun TvLiveSearch(live: TvLiveModel, onTune: (String) -> Unit, onLater: (LiveProgramHit) -> Unit, close: () -> Unit) {
    val focus = remember { SearchFocus(de.paulherter.swiftly.SearchState()) }
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); focus.toKeys() }
    val term = live.searchText
    fun name(id: String) = live.channelRows.firstOrNull { it.channel.id == id }?.channel?.name.orEmpty()
    fun left(id: String) = live.channelRows.firstOrNull { it.channel.id == id }?.remainingText?.let { translated("läuft · %s", it) }
    fun clock(ms: Long) = clockText(ms)
    Row(Modifier.fillMaxSize().padding(top = 20.dp), horizontalArrangement = Arrangement.spacedBy(40.dp)) {
        TvSearchKeyboard(term, { live.search(it) }, focus, speaking = false, speak = null, modifier = Modifier.fitHeight())
        LazyColumn(Modifier.fillMaxHeight().weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (term.isNotEmpty()) {
                val h = live.hits
                if (h.channels.isEmpty() && h.airing.isEmpty() && h.later.isEmpty()) {
                    item { Text(translated("Nichts gefunden für „%s“.", term), style = TvTheme.titleLarge, color = Theme.font) }
                    item { TvButton(translated("Suche löschen")) { live.search("") } }
                } else {
                    items(h.channels, key = { "c$it" }) { index ->
                        live.channelRows.getOrNull(index.toInt())?.let { r ->
                            TvResultRow("${r.channel.number}  ${r.channel.name}", r.remainingText?.let { translated("läuft · %s", it) } ?: r.now?.title) { onTune(r.channel.id) }
                        }
                    }
                    items(h.airing, key = { "a${it.channelId}${it.start}" }) { hit ->
                        TvResultRow(hit.title, "${name(hit.channelId)} · " + (left(hit.channelId) ?: translated("läuft"))) { onTune(hit.channelId) }
                    }
                    items(h.later, key = { "l${it.channelId}${it.start}" }) { hit ->
                        TvResultRow(hit.title, "${name(hit.channelId)} · " + clock(hit.start)) { onLater(hit) }
                    }
                }
            }
        }
    }
}

@Composable
private fun TvResultRow(title: String, meta: String?, perform: () -> Unit) {
    FocusArea(Modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
        Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) Theme.font else Color.Transparent).padding(14.dp)) {
            Text(title, style = TvTheme.tile, color = if (focus) Theme.reason else Theme.font, maxLines = 1)
            if (meta != null) Text(meta, style = TvTheme.small, color = if (focus) Theme.reason else Theme.fontQuiet, maxLines = 1)
        }
    }
}

// ---- Home: "Läuft gerade", "Weiter auf <last channel>" first ----------------------------------------------------

@Composable
fun TvLiveOnNowRail() {
    val live = TvLiveHolder.model ?: return
    LaunchedEffect(live) { live.startObserving(); live.open() }
    if (!TvLiveHolder.tabOn) return
    val last = live.lastChannel
    if (live.onNow.isEmpty() && last == null) return
    Column {
        TvRailsTitle(translated("Läuft gerade"))
        LazyRow(contentPadding = PaddingValues(horizontal = TvTheme.edgePage, vertical = TvTheme.railsPadding),
                horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
            if (last != null) item(key = "last") {
                TvTile(last.logo?.url, translated("Weiter auf %s", last.name), last.number, true) { live.select(last.id); TvLiveHolder.playing = true }
            }
            items(live.onNow, key = { it.channel.id }) { c ->
                TvTile(c.channel.logo?.url, c.program.title, "${c.channel.number}  ${c.channel.name}", true, c.progress.toDouble()) {
                    live.select(c.channel.id); TvLiveHolder.playing = true
                }
            }
        }
    }
}

/** Shrinks its content (never enlarges) so it fits the height it is given: the keyboard card is taller than the guide's area on a 1080p TV. */
private fun Modifier.fitHeight(): Modifier = this.layout { measurable, constraints ->
    val p = measurable.measure(constraints.copy(minHeight = 0, maxHeight = androidx.compose.ui.unit.Constraints.Infinity))
    val avail = if (constraints.hasBoundedHeight) constraints.maxHeight else p.height
    val k = if (p.height > avail && p.height > 0) avail.toFloat() / p.height else 1f
    layout((p.width * k).toInt(), (p.height * k).toInt()) {
        p.placeWithLayer(0, 0) { scaleX = k; scaleY = k; transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0f, 0f) }
    }
}
