package de.paulherter.swiftly.tv

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.tween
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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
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
import de.paulherter.swiftly.design.smoothRoundedShape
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
    /** The account this model was built for (its rights, channels and favourites belong to that profile). */
    val accountKey: String get() = suffix

    private val channels = vm.channels()
    private val guide = vm.guide()
    private val prefs = app.getSharedPreferences("live-tv", 0)

    var guideState by mutableStateOf<LiveGuideState>(LiveGuideState.Idle); private set
    var body by mutableStateOf<LiveGuideBody>(LiveGuideBody.Grid); private set
    var window by mutableStateOf<LiveGuideWindowPart?>(null); private set
    var ruler by mutableStateOf<List<LiveRulerTick>>(emptyList()); private set
    var days by mutableStateOf<List<LiveDayChip>>(emptyList()); private set
    /** The day box's title ("Tag") and footnote ("Dein Server hat Programm für 7 Tage."), the core's words. */
    var daySheetTitle by mutableStateOf(""); private set
    var daySheetFootnote by mutableStateOf(""); private set
    /** The now tag's text over the line (core `nowLabel`, "06:36"). */
    var nowLabel by mutableStateOf(""); private set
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
        daySheetTitle = guide.daySheetTitle()
        daySheetFootnote = guide.daySheetFootnote()
        nowLabel = runCatching { guide.nowLabel() }.getOrDefault("")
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
    /** The channel watched before the one now on (the core's), for the list's "Zurück zu …" row. */
    fun previousChannel(): LiveChannelCard? = channels.previousChannel()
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
        /** The key of the account `make` would build for (`null` account: empty). */
        fun accountKeyOf(app: SwiftlyApplication): String = (app.rk.account() ?: "").hashCode().toString()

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
/** The logo in the channel column: half a row high, 4:3, so number and name keep the rest of the column (tvOS `TVLiveSpec`). */
private val logoHeight = tvDp(kotlin.math.round(DesignTokens.Tv.SIZE_GUIDE_ROW / 2))
private val logoWidth = tvDp(kotlin.math.round(kotlin.math.round(DesignTokens.Tv.SIZE_GUIDE_ROW / 2) * 4 / 3))

/** Minutes that fit next to the channel column (tvOS points). */
private const val guideViewportMinutes = (1920 - 2 * 160 - 360) / 4

/** The narrowest cell, so the focus block of a very short programme never vanishes (`guideCellMinTv`). */
private val cellMinWidth = tvDp(48f)

/** The cell's second line (tvOS `meta`): remaining time of what airs, start time of a later programme. */
private fun cellMeta(live: TvLiveModel, cell: LiveGuideCell, channelId: String): String? = when (cell.kind) {
    is LiveCellKind.Gap -> null
    is LiveCellKind.Block -> cell.startText
    else -> if (cell.airing) live.channelRows.firstOrNull { it.channel.id == channelId }?.remainingText else cell.startText
}

@Composable
fun TvLivePage(live: TvLiveModel, onTune: () -> Unit) {
    var focus by remember { mutableStateOf<LiveFocus?>(null) }
    var scrollMin by remember { mutableIntStateOf(0) }
    var detail by remember { mutableStateOf<LiveCellDetail?>(null) }
    var searching by remember { mutableStateOf(false) }
    val gridFocus = remember { FocusRequester() }
    val chipFocus = remember { FocusRequester() }
    var dayOpen by remember { mutableStateOf(false) }
    val dayButton = remember { FocusRequester() }
    var dayAnchor by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val currentDay = live.days.lastOrNull { it.dayStartUtcMs <= (live.window?.window?.origin ?: 0L) } ?: live.days.firstOrNull()
    val manager = LocalFocusManager.current
    DisposableEffect(live) { live.startObserving(); live.open(); onDispose { live.close(); live.stopObserving() } }
    val viewport = guideViewportMinutes
    val now = live.window?.let { ((it.window.now - it.window.origin) / 60_000).toInt() } ?: 0
    // The bar's Down goes straight to the grid cell (the chips are reached with Up from the first row): see `TvMain`.
    DisposableEffect(gridFocus) { TvLiveHolder.grid = gridFocus; onDispose { if (TvLiveHolder.grid === gridFocus) TvLiveHolder.grid = null } }
    fun cellOf(f: LiveFocus): LiveGuideCell? = live.guideRows.getOrNull(f.row.toInt())?.cells?.getOrNull(f.cell.toInt())
    fun visible(c: LiveGuideCell) = c.endMin.toInt() > scrollMin && c.startMin.toInt() < scrollMin + viewport
    // tvOS `revealFocus`: a programme already partly in view stays where it is (its title is drawn at the left edge); only one
    // wholly left of the view brings its start back. Before, every cell that began left of the view pulled the view back to
    // its start: a row without guide data (one cell for the whole window) jumped the guide to 00:00.
    fun reveal(f: LiveFocus) {
        val cell = cellOf(f) ?: return
        var t = scrollMin
        while (cell.endMin.toInt() <= t) t -= 30
        while (cell.startMin.toInt() >= t + viewport) t += 30
        scrollMin = maxOf(0, t)
    }
    /** One screen of time (less one step, so a bit of the last stretch stays in sight). */
    fun page(sign: Int) {
        val step = maxOf(30, (viewport / 30 - 1) * 30)
        scrollMin = maxOf(0, scrollMin + sign * step)
    }
    LaunchedEffect(live.window?.version, live.guideRows.size) {
        // The first focus is the core's (`initialFocus`); the time window follows it, so the focused cell is on screen.
        if (focus == null && live.guideRows.isNotEmpty()) focus = live.initialFocus()?.also { f -> reveal(f) }
    }
    DisposableEffect(Unit) { onDispose { TvLiveHolder.pageHasFocus = false } }
    // Back from the player: the focus stands on the channel just watched, airing now (the core's start rule, tvOS `onChange(of: playing)`).
    val wasPlaying = remember { booleanArrayOf(false) }
    LaunchedEffect(TvLiveHolder.playing) {
        if (TvLiveHolder.playing) { wasPlaying[0] = true; return@LaunchedEffect }
        if (!wasPlaying[0]) return@LaunchedEffect
        wasPlaying[0] = false
        if (live.guideRows.isNotEmpty()) live.initialFocus()?.let { f -> focus = f; reveal(f) }
        TvFocus.soon(gridFocus)
    }
    val glowApp = LocalContext.current.applicationContext as SwiftlyApplication
    Box(Modifier.fillMaxSize()) {
    // The glow every page carries: Live TV has no picture of its own, so the start page's, as on Search and Merkliste.
    TvGlow(glowApp, image = tvStartGlowImage(glowApp))
    // No programme header above the grid (tvOS `TVLiveGuideView`): the chips sit right under the tab bar and the grid takes
    // the rest of the screen, running to its right and bottom edges so later programmes and the next channels peek in.
    Column(Modifier.fillMaxSize().onFocusChanged { TvLiveHolder.pageHasFocus = it.hasFocus }
            .padding(start = TvTheme.edgePage).padding(top = TvTheme.edgeTop + TvTheme.stripHeight)) {
        // The chips scroll in the room left of the day button, which stands at the right end of the row.
        Row(Modifier.fillMaxWidth().padding(end = TvTheme.edgePage).height(TvTheme.chipHeight + 12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
          Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp),
              verticalAlignment = Alignment.CenterVertically) {
            TvChip(translated("Suchen"), searching, modifier = if (live.groups.none { live.activeGroup == it.id }) Modifier.focusRequester(chipFocus) else Modifier) { searching = true }
            live.groups.forEach { g -> TvChip(g.title, live.activeGroup == g.id, modifier = if (live.activeGroup == g.id) Modifier.focusRequester(chipFocus) else Modifier) { live.group(g.id) } }
            if (now < scrollMin || now > scrollMin + viewport) TvChip(translated("‹ Jetzt"), false) { live.jumpToNow(); scrollMin = maxOf(0, now - 10) }
          }
            // **The single day button** (tvOS `dayMenu`): the day on screen, and under it the box of the days.
            TvChip(currentDay?.title ?: translated("Heute"), dayOpen, leading = de.paulherter.swiftly.shared.Glyph.Calendar,
                   trailing = de.paulherter.swiftly.shared.Glyph.AngleDown,
                   modifier = Modifier.focusRequester(dayButton).onGloballyPositioned { dayAnchor = it.boundsInRoot() }) { dayOpen = !dayOpen }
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
                    Grid(live, focus, scrollMin, now, gridFocus, onMove = move@{ dir ->
                        val cur = focus ?: return@move
                        val here = cellOf(cur)
                        // **A programme longer than the screen pages the view, not the programme** (tvOS `move`): Right on a cell
                        // that runs past the right edge shows its next stretch; only once its end is on screen does Right step on.
                        if (here != null) {
                            if (dir == LiveDir.RIGHT && here.endMin.toInt() > scrollMin + viewport) { page(1); return@move }
                            if (dir == LiveDir.LEFT && here.startMin.toInt() < scrollMin && scrollMin > 0) { page(-1); return@move }
                        }
                        when (val n = live.neighbour(cur.row, cur.cell, dir)) {
                            is LiveNeighbour.Cell -> {
                                var next = n.focus
                                // Up/down keep the time on screen: when the core's cell lies outside the view (it holds the time where
                                // a long programme began), take the cell under the view's left edge on that row instead.
                                val target = cellOf(next)
                                if ((dir == LiveDir.UP || dir == LiveDir.DOWN) && here != null && target != null && !visible(target)) {
                                    val origin = here.start - here.startMin.toLong() * 60_000
                                    live.cellAt(next.row, origin + scrollMin.toLong() * 60_000)?.let { next = LiveFocus(next.row, it) }
                                }
                                focus = next; if (dir == LiveDir.UP || dir == LiveDir.DOWN) live.focused(next.row); reveal(next)
                            }
                            is LiveNeighbour.Paged -> live.cellAt(n.row, n.at)?.let { c -> focus = LiveFocus(n.row, c); reveal(focus!!) }
                            is LiveNeighbour.Edge -> if (dir == LiveDir.UP) { if (runCatching { chipFocus.requestFocus() }.isFailure) manager.moveFocus(FocusDirection.Up) }
                        }
                    }, onOk = {
                        val cur = focus
                        if (cur != null) when (val a = live.activate(cur.row, cur.cell)) {
                            is LiveActivation.Tune -> { live.select(a.channelId); onTune() }
                            is LiveActivation.Detail -> detail = a.detail
                            // A channel without guide data still plays: Select tunes it at once (tvOS `activate`).
                            else -> live.channelRows.getOrNull(cur.row.toInt())?.let { live.select(it.channel.id); onTune() }
                        }
                    })
                }
            }
        }
    }
    }
    BackHandler(enabled = detail != null) { detail = null }
    // Back in the day box closes it and hands the focus back to the day button.
    BackHandler(enabled = dayOpen && detail == null) { dayOpen = false; TvFocus.soon(dayButton) }
    if (dayOpen) DayBox(live, currentDay, dayAnchor, choose = { d -> live.day(d); dayOpen = false; TvFocus.soon(gridFocus) })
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

/** Asks a focus target until the frame that makes it reachable again has passed. */
private object TvFocus {
    fun soon(target: FocusRequester) {
        @OptIn(DelicateCoroutinesApi::class)
        GlobalScope.launch(Dispatchers.Main) { repeat(5) { delay(if (it == 0) 16 else 60); if (runCatching { target.requestFocus() }.isSuccess) return@launch } }
    }
}

/**
 * **The day box under the day button** (tvOS `dayMenu`): the core's title, the days (the day on screen ticked), the core's
 * footnote. Opens with the focus on the day on screen; focus stays inside until a day is chosen (focus to the grid) or Back.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun DayBox(live: TvLiveModel, current: LiveDayChip?, anchor: androidx.compose.ui.geometry.Rect?, choose: (LiveDayChip) -> Unit) {
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) { TvFocus.soon(first) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    var origin by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    Box(Modifier.fillMaxSize().onGloballyPositioned { origin = it.boundsInRoot().topLeft }) {
        val a = anchor ?: return@Box
        val width = 210.dp
        val x = with(density) { (a.right - origin.x).toDp() } - width
        val y = with(density) { (a.bottom - origin.y).toDp() } + 6.dp
        Column(Modifier.offset(x = maxOf(0.dp, x), y = y).width(width)
                .shadow(15.dp, smoothRoundedShape(TvTheme.cornerArea), ambientColor = Color.Black.copy(alpha = 0.5f), spotColor = Color.Black.copy(alpha = 0.5f))
                .clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.area).padding(4.dp)
                .focusProperties { exit = { FocusRequester.Cancel } }.focusGroup(),
            verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(live.daySheetTitle, style = TvTheme.small, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
            Column(Modifier.heightIn(max = 215.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                live.days.forEach { d ->
                    val chosen = d.dayStartUtcMs == current?.dayStartUtcMs
                    FocusArea(if (chosen || (current == null && d === live.days.first())) Modifier.focusRequester(first) else Modifier,
                              magnifier = 1f, perform = { choose(d) }) { focus ->
                        // tvOS `DayRowStyle`: quiet at rest, the day on screen in primary text, the focused row white with dark text.
                        Row(Modifier.fillMaxWidth().height(36.dp).clip(smoothRoundedShape(TvTheme.corner))
                                .background(if (focus) Color.White else Color.Transparent).padding(horizontal = 12.dp),
                            verticalAlignment = Alignment.CenterVertically) {
                            Text(d.title, style = TvTheme.button.copy(fontSize = 15.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                                 color = if (focus) Color.Black else if (chosen) Theme.font else Theme.fontQuiet, maxLines = 1, modifier = Modifier.weight(1f))
                            if (chosen) Symbol(Glyph.Checkmark, 12.dp, color = if (focus) Color.Black else Theme.font, strength = Strength.Semibold)
                        }
                    }
                }
            }
            if (live.daySheetFootnote.isNotEmpty())
                Text(live.daySheetFootnote, style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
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
        // Rows that touch the bottom edge count too: the next channel peeks in under the last whole row (tvOS `grid`).
        val fit = maxOf(1, kotlin.math.ceil((maxHeight - rulerHeight) / (cellHeight + cellGap)).toInt())
        val focusRow = focus?.row?.toInt() ?: 0
        // At the end the last channel stands whole, above the edge (the peek row is not a place to rest).
        val first = maxOf(0, minOf(focusRow - 2, maxOf(0, live.guideRows.size - maxOf(1, fit - 1))))
        // Focus rule 6: a row change glides with the system's scroll curve; the focused cell itself switches at once.
        val glide by androidx.compose.animation.core.animateFloatAsState(first.toFloat(),
            tvTween(TvSpec.focusMs * 2, androidx.compose.animation.core.FastOutSlowInEasing), label = "guideRows")
        val drawFrom = maxOf(0, kotlin.math.floor(glide).toInt())
        val last = minOf(live.guideRows.size, kotlin.math.ceil(glide).toInt() + fit)
        val nowShown = now >= scrollMin && now <= scrollMin + guideViewportMinutes
        val nowX = channelColumn.value + (now - scrollMin) * perMinute.value
        Box(Modifier.fillMaxWidth().height(rulerHeight).clip(androidx.compose.ui.graphics.RectangleShape)) {
            live.ruler.forEach { t ->
                val x = (t.minute.toInt() - scrollMin) * perMinute.value
                // The now tag (centred on the line) wins over a tick label it would cover.
                val covered = nowShown && live.nowLabel.isNotEmpty() && channelColumn.value + x < nowX + 35f && channelColumn.value + x + 40f > nowX - 35f
                if (x >= 0 && !covered) Text(t.label, style = TvTheme.small, color = Theme.fontQuiet, modifier = Modifier.offset(x = channelColumn + x.dp))
            }
            // The now tag above the line (design `.nowtag`: accent capsule centred on the line, text from the core).
            if (nowShown && live.nowLabel.isNotEmpty()) Text(live.nowLabel,
                style = Theme.group.copy(fontFeatureSettings = "tnum"), color = Theme.onAccent, maxLines = 1,
                modifier = Modifier.layout { m, c ->
                        val p = m.measure(c.copy(minWidth = 0, maxWidth = androidx.compose.ui.unit.Constraints.Infinity))
                        layout(c.maxWidth, p.height) { p.place((nowX.dp.toPx() - p.width / 2f).toInt(), 0) }
                    }.height(18.dp).background(Theme.accent, androidx.compose.foundation.shape.CircleShape)
                    .padding(horizontal = 4.dp).wrapContentHeight(Alignment.CenterVertically))
        }
        Box(Modifier.padding(top = rulerHeight).fillMaxSize().clip(androidx.compose.ui.graphics.RectangleShape)) {
            for (index in drawFrom until last) {
                val row = live.guideRows[index]
                val channel = live.channelRows.getOrNull(index)
                Row(Modifier.offset(y = (cellHeight + cellGap) * (index - glide)).height(cellHeight)) {
                    // The channel column: logo (half a row high, 4:3), then number over name, on the page without a plate.
                    Row(Modifier.width(channelColumn).padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        channel?.channel?.let { de.paulherter.swiftly.LogoTile(it, width = logoWidth, height = logoHeight) }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                            Text(channel?.channel?.number.orEmpty(), style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet, maxLines = 1)
                            // tvOS `minimumScaleFactor(0.7)`: a long name gets smaller before it is cut.
                            ShrinkingText(channel?.channel?.name.orEmpty(), TvTheme.tile, Theme.font, minScale = 0.7f)
                        }
                    }
                    Box(Modifier.fillMaxWidth().clip(androidx.compose.ui.graphics.RectangleShape)) {
                        row.cells.forEachIndexed { ci, cell ->
                            val on = hasFocus && focus?.row?.toInt() == index && focus.cell.toInt() == ci
                            val gap = cell.kind is LiveCellKind.Gap
                            val rawX = (cell.startMin.toInt() - scrollMin) * perMinute.value
                            val rawW = (cell.endMin - cell.startMin).toInt() * perMinute.value - cellGap.value
                            // A programme that began left of the edge keeps only its visible part, its title at the edge (tvOS
                            // `cellView`). Drawn at its true start it was wider than the row: `width` is capped at the row's
                            // width, so after paging a long programme its box ended left of the edge and the focused cell vanished.
                            if (rawX + rawW <= 0f) return@forEachIndexed
                            val x = maxOf(rawX, 0f)
                            val w = maxOf(cellMinWidth.value, rawW - (x - rawX))
                            // A cell too narrow for its text keeps its block but hides the words (tvOS `showsText`).
                            val showsText = w >= 16f + cellMinWidth.value
                            Column(Modifier.offset(x = x.dp).width(w.dp).height(cellHeight).clip(smoothRoundedShape(TvTheme.corner))
                                    .background(if (on) Theme.font else Theme.area).padding(horizontal = 8.dp),
                                verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically)) {
                                if (showsText) Text(if (gap) translated("Keine Programmdaten") else cell.title, style = TvTheme.tile,
                                    color = if (on) Theme.reason else if (gap) Theme.fontVeryQuiet else Theme.font, maxLines = 1,
                                    overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                                // The second line: remaining time of what airs, start time of a later programme.
                                cellMeta(live, cell, row.channelId)?.takeIf { showsText }?.let { m ->
                                    Text(m, style = TvTheme.small.copy(fontFeatureSettings = "tnum"), maxLines = 1,
                                         color = if (on) Theme.reason.copy(alpha = 0.7f) else Theme.fontQuiet)
                                }
                            }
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
private fun Panel(onBack: () -> Unit, first: FocusRequester? = null, content: @Composable ColumnScope.() -> Unit) {
    val r = remember { FocusRequester() }
    // The focus lands on a row (the running channel), not on the dark backdrop, so OK and Down work at once.
    LaunchedEffect(Unit) {
        delay(TvTheme.focusDeadline)
        if (first == null || runCatching { first.requestFocus() }.isFailure) runCatching { r.requestFocus() }
    }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.75f)).focusRequester(r).focusable()
        .onPreviewKeyEvent { if (it.key == Key.Back && it.type == KeyEventType.KeyUp) { onBack(); true } else false },
        contentAlignment = Alignment.Center) {
        Column(Modifier.width(560.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.reason).padding(32.dp), content = content)
    }
}

// ---- the player: the film player's frame (tvOS `TVLivePlayerView`): picture, controls with the live row and the pill row ----

@Composable
fun TvLivePlayer(live: TvLiveModel, onClose: () -> Unit) {
    val app = LocalContext.current.applicationContext as SwiftlyApplication
    val menu = remember { de.paulherter.swiftly.PlayerMenuSession() }
    var listOpen by remember { mutableStateOf(false) }
    val picture = remember { FocusRequester() }
    val pillChannels = remember { FocusRequester() }
    val pillTracks = remember { FocusRequester() }
    val pillSettings = remember { FocusRequester() }
    var opener by remember { mutableStateOf<FocusRequester?>(null) }
    val phase = live.phase
    val failed = phase is LivePhase.Failed
    val sheetOpen = menu.isOpen || listOpen
    DisposableEffect(live) { live.vm.sendSession(LiveSessionIntent.Visible(true)); onDispose { live.vm.sendSession(LiveSessionIntent.Visible(false)) } }
    // **The controls**: shown on arrival and by a click; they go after the film player's wait (8 s), and while a sheet is open
    // they yield. Up/Down on the picture zap whether they show or not.
    var controls by remember { mutableStateOf(true) }
    var controlsTick by remember { mutableIntStateOf(0) }
    val controlsShown = controls && !sheetOpen && !failed
    LaunchedEffect(controlsTick, controls, sheetOpen) { if (controls && !sheetOpen) { delay(8000); controls = false } }
    var focusTarget by remember { mutableStateOf(pillChannels) }
    fun show(at: FocusRequester = pillChannels) { focusTarget = at; controls = true; controlsTick++; TvFocus.soon(at) }
    fun hide() { controls = false; TvFocus.soon(picture) }
    fun openMenu(kind: de.paulherter.swiftly.MenuKind, from: FocusRequester) {
        opener = from
        val t = runCatching { live.tracks() }.getOrNull()
        menu.audioSelected = t?.audio?.firstOrNull { it.selected }?.index?.toInt() ?: -1
        menu.subtitleSelected = if (t?.subtitlesOff == true) -1 else t?.subtitles?.firstOrNull { it.selected }?.index?.toInt() ?: -1
        menu.tracksArrived = { true }
        menu.open(kind)
    }
    // A sheet closed: back to the pill that opened it, with the controls up.
    LaunchedEffect(sheetOpen) { if (!sheetOpen && opener != null) { delay(TvTheme.focusDeadline); show(opener!!) } }
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); show() }
    // Back, as tvOS `back()`: a sheet closes (the menu layer and the channel sheet answer first), then the controls go, then the
    // player leaves (which ends the stream).
    BackHandler { when { controlsShown -> hide(); else -> { live.stop(); onClose() } } }
    val playingId = (phase as? LivePhase.Playing)?.channelId
    val row = live.channelRows.firstOrNull { it.channel.id == playingId }
    // The pills exist only once the channel plays: the focus goes to them as soon as they are there, to the picture when they go.
    LaunchedEffect(controlsShown, row != null) {
        if (controlsShown && row != null) TvFocus.soon(focusTarget) else if (!controlsShown && !sheetOpen) TvFocus.soon(picture)
    }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        AndroidView(factory = { live.engine.surface.also { (it.parent as? android.view.ViewGroup)?.removeView(it) } }, modifier = Modifier.fillMaxSize())
        val scrim by androidx.compose.animation.core.animateFloatAsState(if (controlsShown || sheetOpen) 1f else 0f, tween(200), label = "liveScrim")
        if (scrim > 0.01f) Box(Modifier.fillMaxSize().graphicsLayer { alpha = scrim }.background(PlayerScrim))
        // The picture holds the focus while the controls are away: Up/Down zap, a click or a side step fetches them.
        Box(Modifier.fillMaxSize().focusRequester(picture).focusProperties { canFocus = !controlsShown && !sheetOpen }.focusable()
            .onPreviewKeyEvent { e -> liveKeys(live, e, failed) { show() } })
        if (row != null) Column(Modifier.fillMaxSize().graphicsLayer { alpha = if (controlsShown) 1f else 0f }
                .padding(start = TvTheme.edgePage, end = TvTheme.edgePage, top = TvTheme.edgeTop, bottom = TvPlayerPillMetric.bottom)) {
            // The film player's head: the channel where the title stands, the programme where the meta line stands.
            Text("${row.channel.number}  ${row.channel.name}", style = TvTheme.titleLarge, color = Theme.font, maxLines = 1)
            Text(row.now?.title ?: row.remainingText.orEmpty(), style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1,
                 modifier = Modifier.padding(top = 4.dp))
            Spacer(Modifier.weight(1f))
            // The programme's range, how far it is and when it ends (the shared live row, `.live` mode on the TV).
            row.now?.let { now ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(clockText(now.start), style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.font)
                    Box(Modifier.weight(1f).height(4.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Color.White.copy(alpha = 0.25f))) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth((row.progress ?: 0f).coerceIn(0f, 1f)).background(Theme.font))
                    }
                    Text(translated("Endet um %s", clockText(now.end)), style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.font)
                }
            }
            // The film player's pill row: Sender in Folgen's place, then Untertitel & Ton and Einstellungen.
            TvPlayerPills(listOf(
                    TvPill(Glyph.Pile, de.paulherter.swiftly.rustcore.playerListLabel(true, false), pillChannels) { opener = pillChannels; listOpen = true },
                    TvPill(Glyph.Subtitle, translated("Untertitel & Ton"), pillTracks) { openMenu(de.paulherter.swiftly.MenuKind.Tracks, pillTracks) },
                    TvPill(Glyph.SliderControl, translated("Einstellungen"), pillSettings) { openMenu(de.paulherter.swiftly.MenuKind.Settings, pillSettings) }),
                Modifier.padding(top = TvPlayerPillMetric.top).focusProperties { canFocus = controlsShown }
                    .onPreviewKeyEvent { e ->
                        if (e.type == KeyEventType.KeyDown) controlsTick++
                        // Up/Down stay in the row; the channel keys still zap.
                        when (e.nativeKeyEvent.keyCode) {
                            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN -> true
                            KeyEvent.KEYCODE_CHANNEL_UP -> { if (e.type == KeyEventType.KeyDown) live.zapUp(); true }
                            KeyEvent.KEYCODE_CHANNEL_DOWN -> { if (e.type == KeyEventType.KeyDown) live.zapDown(); true }
                            else -> false
                        }
                    })
        }
        when (phase) {
            is LivePhase.Failed -> FailureCard(live, phase.failure)
            is LivePhase.Opening, is LivePhase.Selecting, is LivePhase.Retuning -> Box(Modifier.fillMaxSize(), Alignment.Center) { TvLiveLoader() }
            else -> if (live.waitingForPicture) Box(Modifier.fillMaxSize(), Alignment.Center) { TvLiveLoader() }
        }
        if (live.entry.digits.isNotEmpty()) Text(listOfNotNull(live.entry.digits, live.entry.candidate?.name).joinToString("  "),
            style = TvTheme.titleLarge, color = Theme.font, modifier = Modifier.align(Alignment.TopEnd).padding(TvTheme.edgePage)
                .clip(smoothRoundedShape(TvTheme.corner)).background(Theme.reason.copy(alpha = 0.8f)).padding(horizontal = 20.dp, vertical = 10.dp))
        // Untertitel & Ton and Einstellungen: the film player's full-screen sheets, built by the core from the live session.
        TvPlayerMenuLayer(menu, { liveMenus(app, live) }, press = { a -> livePress(app, live, a) },
            snapshot = { de.paulherter.swiftly.surfaceSnapshot(live.engine.surface, it) })
        if (listOpen) TvLiveChannelSheet(live, playingId, close = { listOpen = false }) { id -> if (id != playingId) live.select(id); listOpen = false }
    }
}

/** The picture's keys: Up/Down and the channel keys zap, digits pick a channel, a click or a side step fetches the controls. */
private fun liveKeys(live: TvLiveModel, e: androidx.compose.ui.input.key.KeyEvent, failed: Boolean, show: () -> Unit): Boolean {
    val nk = e.nativeKeyEvent
    val down = e.type == KeyEventType.KeyDown
    return when (nk.keyCode) {
        KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_CHANNEL_UP -> { if (down && nk.repeatCount == 0) live.zapUp(); true }
        KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_CHANNEL_DOWN -> { if (down && nk.repeatCount == 0) live.zapDown(); true }
        KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> {
            if (failed) return false
            if (!down) show()
            true
        }
        in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> { if (down && nk.repeatCount == 0) live.digit(nk.keyCode - KeyEvent.KEYCODE_0); true }
        KeyEvent.KEYCODE_PERIOD, KeyEvent.KEYCODE_NUMPAD_DOT, KeyEvent.KEYCODE_COMMA -> { if (down) live.separator(); true }
        KeyEvent.KEYCODE_LAST_CHANNEL -> { if (down) live.previous(); true }
        else -> false
    }
}

/** One line that shrinks down to [minScale] of its size to fit its width (SwiftUI `minimumScaleFactor`), then ends with "…". */
@Composable
private fun ShrinkingText(text: String, style: androidx.compose.ui.text.TextStyle, color: Color, minScale: Float) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val measurer = androidx.compose.ui.text.rememberTextMeasurer()
        val room = constraints.maxWidth
        val scale = remember(text, style, room) {
            val full = measurer.measure(text, style, maxLines = 1, softWrap = false).size.width
            if (full <= room || full == 0) 1f else (room.toFloat() / full).coerceAtLeast(minScale)
        }
        Text(text, style = style.copy(fontSize = style.fontSize * scale), color = color, maxLines = 1, softWrap = false,
             overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
    }
}

@Composable
private fun TvLiveLoader() = androidx.compose.material3.CircularProgressIndicator(color = Theme.font, strokeWidth = 3.dp, modifier = Modifier.size(48.dp))

/** Every menu of the live player, built by the core from the open session (the phone's `liveMenus`). */
private fun liveMenus(app: SwiftlyApplication, live: TvLiveModel): de.paulherter.swiftly.rustcore.PlayerMenus =
    live.vm.player().menus(de.paulherter.swiftly.rustcore.PlayerMenusInputs(
        language = de.paulherter.swiftly.shared.Texts.language, techBadge = app.settings.techBadge, group = null,
        look = de.paulherter.swiftly.lookInfo(app), seasons = emptyList(), shownSeason = null,
        handoff = live.vm.handoffMenuInput(emptyList()), airplay = false))

/** A press of the live menus: the core runs the player's intents, what comes back is the shell's (the phone's `livePress`). */
private fun livePress(app: SwiftlyApplication, live: TvLiveModel, action: de.paulherter.swiftly.rustcore.PlayerMenuAction) {
    when (val rest = live.vm.player().pressMenu(action)) {
        is de.paulherter.swiftly.rustcore.PlayerMenuAction.TechBadge -> app.settings.techBadge = rest.on
        is de.paulherter.swiftly.rustcore.PlayerMenuAction.Look -> app.settings.subtitleLook = String(de.paulherter.swiftly.rustcore.subtitleLookWrite(rest.look))
        else -> {}
    }
}

/**
 * **The channel list as the player's sheet** (tvOS `TVLiveChannelPane(sheet: true)`): the title, the group chips, then one row per
 * channel with its logo, "101 · Swiftly One" and what runs ("Siehst du gerade · Titel · 07:00–07:30 · noch 27 Min." on the one you
 * watch). Opens on the running channel; Back closes it and the player stays.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun TvLiveChannelSheet(live: TvLiveModel, playing: String?, close: () -> Unit, pick: (String) -> Unit) {
    BackHandler(onBack = close)
    val channels = live.menuChannels(live.activeGroup)
    val rows = live.channelRows
    val at = channels.indexOfFirst { it.id == playing }.coerceAtLeast(0)
    val current = remember { FocusRequester() }
    val list = androidx.compose.foundation.lazy.rememberLazyListState(maxOf(0, at - 2))
    LaunchedEffect(Unit) { TvFocus.soon(current) }
    fun detail(c: LiveChannelCard, now: Boolean): String {
        val index = rows.indexOfFirst { it.channel.id == c.id }
        val r = rows.getOrNull(index)
        val title = r?.now?.title ?: return translated("Keine Programmdaten")
        val at = live.window?.window?.now
        val d = if (index >= 0 && at != null) live.cellAt(index.toUInt(), at)?.let { live.detail(index.toUInt(), it) } else null
        val time = if (d != null) listOfNotNull(d.timeRange, d.remainingInline) else listOfNotNull(r.remainingText)
        return (listOfNotNull(if (now) translated("Siehst du gerade") else null, title) + time).joinToString(" · ")
    }
    // The channel watched before: "Zurück zu …" as the first row (tvOS `backRow`), not when it is the one on now.
    val previous = remember(playing) { live.previousChannel()?.takeIf { it.id != playing } }
    // The sheets' full-screen glass over a still copy of the picture (tvOS `SwiftlyPlayerFullMenu` around the pane).
    var picture by remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    LaunchedEffect(Unit) { de.paulherter.swiftly.surfaceSnapshot(live.engine.surface) { b -> picture = b?.asImageBitmap() } }
    Box(Modifier.fillMaxSize().focusProperties { exit = { FocusRequester.Cancel } }.focusGroup()) {
        picture?.let { de.paulherter.swiftly.design.parts.SwiftlyPlayerGlassBackdrop(it, wide = true) }
            ?: Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.82f)))
        // The head of the other player sheets: the small title on the title-safe margin; the pane below, 860 pt wide (halved).
        Column(Modifier.padding(start = 40.dp, top = 30.dp).width(430.dp).fillMaxHeight()) {
            Box(Modifier.height(40.dp), contentAlignment = Alignment.CenterStart) {
                Text(de.paulherter.swiftly.rustcore.playerListLabel(true, false),
                     style = de.paulherter.swiftly.design.parts.partFont(de.paulherter.swiftly.design.SwiftlyPending.playerSheetTitle),
                     color = Theme.font, maxLines = 1)
            }
            Spacer(Modifier.height(16.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    live.groups.forEach { g -> TvChip(g.title, live.activeGroup == g.id) { live.group(g.id) } }
                }
                LazyColumn(Modifier.weight(1f), state = list, verticalArrangement = Arrangement.spacedBy(4.dp),
                           contentPadding = PaddingValues(start = 2.dp, end = 2.dp, top = 4.dp, bottom = 34.dp)) {
                    previous?.let { p ->
                        item(key = "__previous__") {
                            FocusArea(Modifier, magnifier = 1f, perform = { pick(p.id) }) { focus ->
                                Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) Color.White else Color.Transparent)
                                        .padding(start = 4.dp, end = 12.dp, top = 4.dp, bottom = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Box(Modifier.size(60.dp, 34.dp), contentAlignment = Alignment.Center) {
                                        Symbol(Glyph.History, 15.dp, color = if (focus) Color.Black.copy(alpha = 0.6f) else Theme.fontQuiet)
                                    }
                                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Text(translated("Zurück zu %@", p.name), style = TvTheme.tile.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                                             color = if (focus) Color.Black else Theme.font, maxLines = 1)
                                        Text(detail(p, false), style = TvTheme.small, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                                             color = if (focus) Color.Black.copy(alpha = 0.6f) else Theme.fontVeryQuiet)
                                    }
                                }
                            }
                        }
                    }
                    itemsIndexed(channels, key = { _, c -> c.id }) { i, c ->
                        val now = c.id == playing
                        FocusArea(if (i == at) Modifier.focusRequester(current) else Modifier, magnifier = 1f, perform = { pick(c.id) }) { focus ->
                            Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) Color.White else Color.Transparent)
                                    .padding(start = 4.dp, end = 12.dp, top = 4.dp, bottom = 4.dp),
                                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Box(Modifier.size(60.dp, 34.dp).clip(smoothRoundedShape(TvTheme.cornerSmall))
                                        .background(Color.hsv(c.hue.toFloat(), 0.35f, 0.35f)), contentAlignment = Alignment.Center) {
                                    c.logo?.let { AsyncImage(it.url, null, Modifier.fillMaxSize().padding(4.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit) }
                                        ?: Text(c.initials, style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1)
                                }
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    Text("${c.number} · ${c.name}", style = TvTheme.tile.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                                         color = if (focus) Color.Black else Theme.font, maxLines = 1)
                                    Text(detail(c, now), style = TvTheme.small, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                                         color = if (focus) Color.Black.copy(alpha = if (now) 0.8f else 0.6f) else if (now) Theme.accent else Theme.fontVeryQuiet)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TvRow(text: String, on: Boolean, modifier: Modifier = Modifier, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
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
    /** Whether the focus is inside the Live TV page (grid, chips, search); then Back sends it up to the tab (`TvMain`). */
    var pageHasFocus = false
    /** The core's tab list decides whether the "Live TV" tab exists. */
    val tabOn: Boolean get() = model?.tabs?.tabs?.contains(AppTab.LIVE_TV) == true
}

@Composable
fun TvLiveSetup(app: SwiftlyApplication) {
    val scope = rememberCoroutineScope()
    // **One model per profile**: its rights (the server's Live TV answer is per user), channels and favourites belong to the account it was
    // built for. The holder outlives a profile switch (the start's "Wer schaut?" runs after the first model exists), so a model
    // of another account is dropped and built anew: otherwise the tab shows the previous profile's state.
    LaunchedEffect(app.rk, app.accountSwitch.intValue) {
        val wanted = TvLiveModel.accountKeyOf(app)
        val old = TvLiveHolder.model
        if (old != null && old.accountKey == wanted) return@LaunchedEffect
        TvLiveHolder.playing = false
        TvLiveHolder.model = null
        old?.release()
        TvLiveHolder.model = withContext(Dispatchers.IO) { TvLiveModel.make(app, scope) }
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
