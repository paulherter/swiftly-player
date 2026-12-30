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
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.LiveViewport
import de.paulherter.swiftly.RowKeys
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.clockText
import de.paulherter.swiftly.uniqueRowKeys
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import de.paulherter.swiftly.CaptionLayer
import de.paulherter.swiftly.Choice
import de.paulherter.swiftly.ControlsTop
import de.paulherter.swiftly.LoadField
import de.paulherter.swiftly.LiveMenuState
import de.paulherter.swiftly.followLiveMenuState
import de.paulherter.swiftly.liveCarriesOut
import de.paulherter.swiftly.liveMultichannel
import de.paulherter.swiftly.livePlayerPrefs
import de.paulherter.swiftly.SheetRequest
import de.paulherter.swiftly.SystemCaptions
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.measureControlsTop
import de.paulherter.swiftly.remainingTextOf
import de.paulherter.swiftly.SubtitleClearanceEffect
import de.paulherter.swiftly.rustcore.*
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import java.util.UUID

/**
 * **Live TV on Android TV: the screen's one model over the core's `LiveTvVm`** (twin of `TVLiveModel` on tvOS).
 * Nothing is decided here: the core owns the channel list, the guide, the session and the player; this class mirrors their
 * parts into Compose state (re-read when a part's version moved) and forwards intents. Texts (failures, remaining
 * time, titles) come from the core.
 */
class TvLiveModel private constructor(
    private val app: SwiftlyApplication, private val scope: CoroutineScope, val engine: TvLiveEngine,
    private val live: LiveTv, val vm: LiveTvVm, private val suffix: String, private val storeKey: String,
) {
    /** The account this model was built for (its rights, channels and favourites belong to that profile). */
    val accountKey: String get() = suffix

    private val channels = vm.channels()
    private val guide = vm.guide()
    private val prefs = app.getSharedPreferences("live-tv", 0)
    private val hiddenChannels = de.paulherter.swiftly.HiddenChannels(app, prefs, "hidden$storeKey")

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
    /** The row of the session's channel, also when the chosen group does not list it: what the player shows (F-444). */
    var playerRow by mutableStateOf<LiveChannelRow?>(null); private set
    var waitingForPicture by mutableStateOf(false); private set
    var entry by mutableStateOf(LiveEntryPart("", null)); private set
    var busy by mutableStateOf<LiveBusy?>(null); private set
    var tabs by mutableStateOf(vm.state().tabs); private set
    var onNow by mutableStateOf<List<LiveOnNowCard>>(emptyList()); private set
    var lastChannel by mutableStateOf<LiveChannelCard?>(null); private set
    var hits by mutableStateOf(LiveSearchHits(emptyList(), emptyList(), emptyList())); private set
    /** The channels a search finds in every group, best first (not only the group the guide shows). */
    var searchRows by mutableStateOf<List<LiveChannelRow>>(emptyList()); private set
    var searchText by mutableStateOf(""); private set
    /** Whether the server offers Live TV at all (the settings switch is greyed without it). */
    var available by mutableStateOf(false); private set
    var hintSeen by mutableStateOf(prefs.getBoolean("hintSeen", false)); private set
    /** Every channel "Sender bearbeiten" lists, by number, and which of them are hidden; read only while that page is open. */
    var editChannels by mutableStateOf<List<LiveChannelCard>>(emptyList()); private set
    /** The core's page state of the channel list, read while "Sender bearbeiten" is open: why its list is empty. */
    var editPage by mutableStateOf<LivePageState?>(null); private set
    var hiddenIds by mutableStateOf<Set<String>>(emptySet()); private set
    @Volatile private var editing = false
    /** Whether favourites live on the server or only on this device (Plex): decides the edit page's line. */
    val favouritesOnServer: Boolean get() = channels.favouritesOnServer()
    /** What the player's menus are built from; an open menu redraws when it changes. */
    internal var menuState by mutableStateOf<LiveMenuState?>(null); private set
    private val jobs = mutableListOf<Job>()

    fun startObserving() {
        stopObserving()
        val g = guide; val c = channels; val v = vm
        val sg = g.version(); val sc = c.version(); val ss = v.sessionVersion(); val sf = v.version()
        jobs += scope.launch { follow(sg) { g.changed(it) } }
        jobs += scope.launch { follow(sc) { c.changed(it) } }
        jobs += scope.launch { follow(ss) { v.sessionChanged(it) } }
        jobs += scope.launch { follow(sf) { v.changed(it) } }
        jobs += scope.launch { followLiveMenuState(v.player()) { menuState = it } }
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

    /** Everything the pages show, as the core stands at one moment. */
    private class Snapshot(
        val guideState: LiveGuideState, val body: LiveGuideBody, val window: LiveGuideWindowPart, val ruler: List<LiveRulerTick>, val days: List<LiveDayChip>,
        val daySheetTitle: String, val daySheetFootnote: String, val nowLabel: String, val groups: List<LiveChannelGroup>, val activeGroup: String,
        val channelRows: List<LiveChannelRow>, val guideRows: List<LiveGuideRow>, val tabs: LiveTabs, val busy: LiveBusy?, val phase: LivePhase,
        val waitingForPicture: Boolean, val entry: LiveEntryPart, val onNow: List<LiveOnNowCard>, val lastChannel: LiveChannelCard?, val hits: LiveSearchHits, val searchRows: List<LiveChannelRow>,
        val editChannels: List<LiveChannelCard>, val hiddenIds: Set<String>, val editPage: LivePageState?, val playerRow: LiveChannelRow?,
    )

    /** The guide rows that are read with their programmes: the ones on screen and some around them. */
    @Volatile private var near = LiveViewport(0, 40).widened(Int.MAX_VALUE)
    private var told = false
    private val asks = kotlinx.coroutines.channels.Channel<Unit>(kotlinx.coroutines.channels.Channel.CONFLATED)
    // Read off the main thread, one read at a time; asks that come meanwhile become one more. A long list read on the main thread at every
    // step held the remote's keys until the system called the app not responding.
    private val reader = scope.launch {
        for (ask in asks) {
            val now = try { withContext(Dispatchers.Default) { read() } } catch (e: CancellationException) { throw e }
                catch (e: Exception) { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] read failed: $e"); continue }
            apply(now)
        }
    }

    fun refresh() { asks.trySend(Unit) }

    private fun read(): Snapshot {
        val window = guide.window()
        val state = vm.state()
        val session = vm.session()
        val channelRows = channels.rows(0u, channels.rowCount())
        val hidden = if (editing) channels.hiddenChannels() else emptyList()
        // tvOS `allForEdit`: the visible channels and the hidden ones in one list, so a channel keeps its row when it is hidden.
        val all = if (editing) (channels.miniList("all") + hidden).sortedWith { a, b -> channelNumberOrder.compare(a.number, b.number) } else emptyList()
        return Snapshot(guide.state().state, guide.body(), window, guide.ruler(), guide.days(), guide.daySheetTitle(), guide.daySheetFootnote(),
            runCatching { guide.nowLabel() }.getOrDefault(""), channels.groups(), channels.activeGroup(), channelRows,
            guideRowsNear(near, window.channels.toInt(), channelRows.map { it.channel.id }) { first, count -> guide.rows(first.toUInt(), count.toUInt()) },
            state.tabs, state.busy, session.phase, session.waitingForPicture, channels.entry(), channels.onNow(), channels.lastChannel(), channels.search(), channels.searchRows(),
            all, hidden.mapTo(HashSet()) { it.id }, if (editing) runCatching { vm.page() }.getOrNull() else null,
            de.paulherter.swiftly.livePlayerRow(session.phase, channels))
    }

    private fun apply(n: Snapshot) {
        guideState = n.guideState; body = n.body; window = n.window; ruler = n.ruler; days = n.days
        daySheetTitle = n.daySheetTitle; daySheetFootnote = n.daySheetFootnote; nowLabel = n.nowLabel
        groups = n.groups; activeGroup = n.activeGroup; channelRows = n.channelRows; guideRows = n.guideRows
        tabs = n.tabs; busy = n.busy; phase = n.phase; waitingForPicture = n.waitingForPicture
        entry = n.entry; onNow = n.onNow; lastChannel = n.lastChannel; hits = n.hits; searchRows = n.searchRows
        editChannels = n.editChannels; hiddenIds = n.hiddenIds; editPage = n.editPage; playerRow = n.playerRow
        persist(channels.takeEffects())
    }

    /** The settings the core hands back (`liveFavoritenLokal`, `liveVersteckt`, `liveSortierung`), kept per account. */
    private fun persist(effects: List<LiveChannelsEffect>) {
        for (e in effects) when (e) {
            is LiveChannelsEffect.SaveLocalFavourites -> prefs.edit().putString("fav$storeKey", e.channelIds.joinToString("\n")).apply()
            is LiveChannelsEffect.SaveHidden -> hiddenChannels.save(e.channelIds)
            is LiveChannelsEffect.SaveSort -> prefs.edit().putString("sort$storeKey", e.key).apply()
            is LiveChannelsEffect.Tune -> select(e.channelId)
            // The server refused the favourite: the strip every refused action uses, the words are the core's.
            is LiveChannelsEffect.FavouriteRolledBack -> app.message.value = e.message
            // No `else`: a new effect of the core has to be answered here.
            is LiveChannelsEffect.NoSuchChannel -> {}
        }
    }

    /** The hidden channels came from another device. */
    fun hiddenTaken() { persist(hiddenChannels.taken(channels)); refresh() }

    /** The one way to the channel list: what the core asks to store for the intent is stored at once. */
    private fun send(i: LiveChannelsIntent) { channels.send(i); persist(channels.takeEffects()) }
    fun open() {
        send(LiveChannelsIntent.Open); guide.send(LiveGuideIntent.Open)
        send(LiveChannelsIntent.Visible(true)); guide.send(LiveGuideIntent.Visible(true)); refresh()
    }
    /** The edit page is on screen ([on]) or gone; it reads the same channels as the guide. */
    fun edit(on: Boolean) { editing = on; if (on) { startObserving(); open() } else { close(); stopObserving() } }
    fun close() { send(LiveChannelsIntent.Visible(false)); guide.send(LiveGuideIntent.Visible(false)) }
    fun group(id: String) { send(LiveChannelsIntent.Group(id)); guide.send(LiveGuideIntent.Group(id)) }
    fun day(d: LiveDayChip) = guide.send(LiveGuideIntent.Day(d.dayStartUtcMs))
    fun search(text: String) { searchText = text; send(LiveChannelsIntent.Search(text)); guide.send(LiveGuideIntent.Search(text)); refresh() }
    /** The setting `liveAktiv` (default on): the core decides the tab from it and the server's Live TV. */
    fun setEnabled(on: Boolean) { runCatching { vm.sendTabs(AppTabsIntent.LiveEnabled(on)) }; refresh() }
    fun jumpToNow() = guide.send(LiveGuideIntent.JumpToNow)
    fun refreshGuide() { guide.send(LiveGuideIntent.Refresh); send(LiveChannelsIntent.Refresh) }
    /** The channel list shows these rows: the core keeps their programmes fresh while one scrolls (tvOS `visibleChannelRows`). */
    fun visibleChannelRows(ids: List<String>) {
        val port = LiveViewport.of(ids, channelRows.map { it.channel.id }) ?: return
        send(LiveChannelsIntent.Window(port.first.toUInt(), port.count.toUInt()))
    }
    /** The guide shows these rows: the core fetches programmes only for the rows it is told. */
    fun visibleGuideRows(first: Int, count: Int) {
        val shown = LiveViewport(first, count)
        guide.send(LiveGuideIntent.ScrollTo(first.toUInt(), count.toUInt()))
        if (near.holds(shown) && told) return
        near = shown.widened(Int.MAX_VALUE); told = true
        // The time left in the running cell comes from the channel list's own programme: it needs the same rows.
        send(LiveChannelsIntent.Window(near.first.toUInt(), near.count.toUInt()))
        refresh()
    }
    /** The channel row with this id. */
    fun row(channelId: String): LiveChannelRow? = channelRows.firstOrNull { it.channel.id == channelId }
    fun focused(row: UInt) = guide.send(LiveGuideIntent.Focused(row))
    fun select(id: String) {
        // A number typed just before Home: tuned on the return, never behind the home screen.
        if (away) { held = id; return }
        de.paulherter.swiftly.AppLog.writeOut("[LiveTV] select"); vm.select(id)
    }
    /** The app is off the screen, and the channel to come back to. */
    private var away = false
    private var held: String? = null
    /** **Home**: the core never closes a stream for the background, so the sound and the tuner go here, by the same stop as leaving. */
    fun screenLeft() {
        away = true
        held = liveHeldChannel(vm.session().phase) ?: return
        de.paulherter.swiftly.AppLog.writeOut("[LiveTV] off the screen: stop")
        stop()
    }
    /** Back on the screen: the same channel again, at the live edge, while its player still stands there ([playerOpen]). `true` if it tunes. */
    fun screenBack(playerOpen: Boolean): Boolean {
        away = false
        val id = liveRejoins(held, playerOpen, vm.session().phase)
        held = null
        if (id != null) { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] on the screen: tune again"); select(id) }
        return id != null
    }
    fun zapUp() { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] zap up"); vm.sendSession(LiveSessionIntent.ZapUp) }
    fun zapDown() { de.paulherter.swiftly.AppLog.writeOut("[LiveTV] zap down"); vm.sendSession(LiveSessionIntent.ZapDown) }
    fun retry() = vm.sendSession(LiveSessionIntent.Retry)
    fun stop() = vm.sendSession(LiveSessionIntent.Stop)
    fun digit(d: Int) = send(LiveChannelsIntent.Digit(d.toUByte(), System.currentTimeMillis()))
    fun separator() = send(LiveChannelsIntent.Separator(System.currentTimeMillis()))
    fun previous() = send(LiveChannelsIntent.PreviousChannel)
    /** The channel watched before the one now on (the core's), for the list's "Zurück zu …" row. */
    fun previousChannel(): LiveChannelCard? = channels.previousChannel()
    /** The entries of a channel's menu, from the core. The programme is the focused cell's, so there always is one to tell about. */
    fun channelMenu(channel: LiveChannelCard): List<LiveChannelMenuEntry> =
        channels.channelMenu(channel.name, channel.favourite, true, PlayerMenuSystem.ANDROID_TV)
    fun toggleFavourite(id: String) { send(LiveChannelsIntent.ToggleFavourite(id)); refresh() }
    fun hide(id: String, hidden: Boolean) {
        // Another profile is in front: this page is the last one's, and nothing of it is theirs.
        if (!hiddenChannels.ownerInFront) return
        send(LiveChannelsIntent.Hide(id, hidden)); refresh()
    }
    fun listFailureText(f: LiveFailure): String = live.failureText(f)
    fun failureText(f: LiveTuneFailure): LiveTuneFailureText = vm.tuneFailureText(f)
    fun menuChannels(group: String): List<LiveChannelCard> = channels.miniList(group)
    fun tracks(): PlayerTracks = vm.player().tracks()
    fun changeTracks(audio: Long?, subtitle: Long?) = vm.changeTracks(audio, subtitle)
    fun endOther(id: String) = vm.endSession(id)
    fun markHintSeen() { hintSeen = true; prefs.edit().putBoolean("hintSeen", true).apply() }
    fun neighbour(row: UInt, cell: UInt, dir: LiveDir) = guide.neighbour(row, cell, dir)
    fun cellAt(row: UInt, at: Long) = guide.cellAt(row, at)
    fun initialFocus() = guide.initialFocus()
    /** Where the focus belongs after the rows changed (a row's programmes arrive after the row itself). */
    fun refocus(f: LiveFocus) = guide.refocus(f.row, f.cell)
    /** The person's focus goes to what a row shows at an instant; the core keeps that time from then on. */
    fun focusAt(row: UInt, at: Long) = guide.focusAt(row, at)
    fun activate(row: UInt, cell: UInt) = guide.activate(row, cell)
    fun detail(row: UInt, cell: UInt) = guide.cellDetail(row, cell)

    /** Ends the session too: a model let go while a channel plays (a profile switch) would keep the tuner. */
    fun release() { stopObserving(); reader.cancel(); stop(); engine.release() }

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
            val language = Texts.language
            val suffix = account.hashCode().toString()
            // The saved names must outlive the process, a new token and a new address; `suffix` does not (an enum's hash differs per process).
            val storeKey = "${account.serverKind.name}|${account.plexMachineId.orEmpty()}|${account.userId}"
            val sp = app.getSharedPreferences("live-tv", 0)
            fun saved(key: String) = sp.getString(key + storeKey, "").orEmpty().split("\n").filter { it.isNotEmpty() }
            return try {
                val engine = TvLiveEngine(app) { liveMultichannel(app.settings) }
                val live = core.liveTv(account, language, 1_000_000_000L)
                val vm = live.liveTvVm(
                    engine, livePlayerPrefs(app.settings), UUID.randomUUID().toString(),
                    AppTabInputs(false, app.store.rememberValue("liveAktiv") != "0", true, true, false, emptyList(), 0u), saved("fav"),
                    de.paulherter.swiftly.HiddenChannels(app, sp, "hidden$storeKey").read())
                // The engine's events reach the live player's core model (first frame, load failure); strong reference on purpose.
                val player = vm.player()
                engine.events = { e ->
                    player.engineEvent(e)
                    if (e is PlayerEngineEvent.FirstFrame) vm.sendSession(LiveSessionIntent.FirstFrame)
                }
                TvLiveModel(app, scope, engine, live, vm, suffix, storeKey).also { m ->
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

/**
 * The guide's rows for [ids], [count] of them: the ones in [near] with their programmes from the core, the others as empty rows that keep
 * their place. Reading the whole day of every channel for a page that shows seven rows took seconds on a long list.
 */
internal fun guideRowsNear(near: LiveViewport, count: Int, ids: List<String>, rows: (Int, Int) -> List<LiveGuideRow>): List<LiveGuideRow> {
    if (count <= 0) return emptyList()
    val from = near.first.coerceIn(0, count)
    val read = rows(from, minOf(near.count, count - from))
    return (0 until count).map { i -> read.getOrNull(i - from) ?: LiveGuideRow(ids.getOrElse(i) { "" }, i.toUInt(), emptyList(), false) }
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

/** The narrowest cell, so the focus block of a very short programme never vanishes (`guideCellMinTv`). */
private val cellMinWidth = tvDp(48f)

/** The cell's second line (tvOS `meta`): the time left from a row that shows this very programme (`LiveGuideCell.remainingTextOf`), else the start time. */
internal fun cellMeta(cell: LiveGuideCell, channel: LiveChannelRow?): String? = when (cell.kind) {
    is LiveCellKind.Gap -> null
    is LiveCellKind.Block -> cell.startText
    else -> cell.remainingTextOf(channel) ?: cell.startText
}

@Composable
fun TvLivePage(live: TvLiveModel, onTune: () -> Unit) {
    var focus by remember { mutableStateOf<LiveFocus?>(null) }
    var scrollMin by remember { mutableIntStateOf(0) }
    /** Where the view was put at once, without the glide (the way back to now). */
    var snapMin by remember { mutableStateOf<Int?>(null) }
    var searching by remember { mutableStateOf(false) }
    val gridFocus = remember { FocusRequester() }
    val chipFocus = remember { FocusRequester() }
    // The loading rows leave with the focus: the guide that takes their place gets it.
    var loadingHeld by remember { mutableStateOf(false) }
    val shows = liveGuideShows(live.guideState, live.guideRows.isNotEmpty())
    FocusFromLoading(shows is LiveGuideShows.Loading, { loadingHeld }) { TvFocus.soon(gridFocus) }
    // "Aktualisieren" on the failure page leaves with the page: what comes instead gets the focus.
    var retryHeld by remember { mutableStateOf(false) }
    FocusFromLoading(shows is LiveGuideShows.Failed, { retryHeld }) { TvFocus.soon(gridFocus) }
    var dayOpen by remember { mutableStateOf(false) }
    val dayButton = remember { FocusRequester() }
    var dayAnchor by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
    val currentDay = live.days.lastOrNull { it.dayStartUtcMs <= (live.window?.window?.origin ?: 0L) } ?: live.days.firstOrNull()
    val manager = LocalFocusManager.current
    DisposableEffect(live) { live.startObserving(); live.open(); onDispose { live.close(); live.stopObserving() } }
    val viewport = LiveGuideMath.viewport
    val now = live.window?.let { ((it.window.now - it.window.origin) / 60_000).toInt() } ?: 0
    // The bar's Down goes straight to the grid cell (the chips are reached with Up from the first row): see `TvMain`.
    DisposableEffect(gridFocus) { TvLiveHolder.grid = gridFocus; onDispose { if (TvLiveHolder.grid === gridFocus) TvLiveHolder.grid = null } }
    fun cellOf(f: LiveFocus): LiveGuideCell? = live.guideRows.getOrNull(f.row.toInt())?.cells?.getOrNull(f.cell.toInt())
    fun visible(c: LiveGuideCell) = LiveGuideMath.visible(c.startMin.toInt(), c.endMin.toInt(), scrollMin, viewport)
    // tvOS `revealFocus`: a programme already partly in view stays where it is (its title is drawn at the left edge); only one
    // wholly left of the view brings its start back. Before, every cell that began left of the view pulled the view back to
    // its start: a row without guide data (one cell for the whole window) jumped the guide to 00:00.
    fun reveal(f: LiveFocus) {
        val cell = cellOf(f) ?: return
        val target = LiveGuideMath.reveal(cell.startMin.toInt(), cell.endMin.toInt(), scrollMin, viewport)
        if (target != scrollMin) { snapMin = null; scrollMin = target }
    }
    /** One screen of time (less one step, so a bit of the last stretch stays in sight). */
    fun page(sign: Int) {
        val target = maxOf(0, scrollMin + sign * LiveGuideMath.pageStep(viewport))
        // Turning the page is a move too: the focus stays with the stretch now on screen when the programmes arrive.
        val at = focus
        val cell = at?.let { cellOf(it) }
        if (at != null && cell != null) {
            val minute = maxOf(cell.startMin.toInt(), target)
            focus = live.focusAt(at.row, cell.start + (minute - cell.startMin.toInt()).toLong() * 60_000) ?: at
        }
        snapMin = null; scrollMin = target
    }
    val laterScope = rememberCoroutineScope()
    LaunchedEffect(live.window?.version, live.guideRows.size) {
        // The first focus is the core's (`initialFocus`); the time window follows it, so the focused cell is on screen. The rows are
        // there before their programmes: a cell index taken then points at another programme once they arrive (`refocus`).
        if (live.guideRows.isNotEmpty()) {
            val next = focus?.takeIf { it.row.toInt() < live.guideRows.size }?.let { live.refocus(it) } ?: live.initialFocus()
            if (next != focus) { focus = next; live.focused(next.row); reveal(next) }
        }
    }
    // A row far from the last one shown gets its programmes a moment later: the time window follows its cell then.
    LaunchedEffect(focus?.row, focus?.let { cellOf(it) } != null) { focus?.let { reveal(it) } }
    DisposableEffect(Unit) { onDispose { TvLiveHolder.pageHasFocus = false } }
    // Back from the player: the focus stands on the channel just watched, airing now (the core's start rule, tvOS `onChange(of: playing)`).
    val wasPlaying = remember { booleanArrayOf(false) }
    LaunchedEffect(TvLiveHolder.playing) {
        if (TvLiveHolder.playing) { wasPlaying[0] = true; return@LaunchedEffect }
        if (!wasPlaying[0]) return@LaunchedEffect
        wasPlaying[0] = false
        if (live.guideRows.isNotEmpty()) live.initialFocus().let { f -> focus = f; live.focused(f.row); reveal(f) }
        TvFocus.soon(gridFocus)
    }
    // Whatever covered the grid (the programme's page, the search) hands the focus back to it once it is gone.
    val covered = TvLiveHolder.detail != null || searching
    val wasCovered = remember { booleanArrayOf(false) }
    LaunchedEffect(covered) {
        if (covered) wasCovered[0] = true
        else if (wasCovered[0]) { wasCovered[0] = false; if (!TvLiveHolder.playing) TvFocus.soon(gridFocus) }
    }
    DisposableEffect(Unit) { onDispose { TvLiveHolder.detail = null } }
    val glowApp = LocalContext.current.applicationContext as SwiftlyApplication
    /** The held press on a channel (tvOS `menu`): tune, favourite, the programme's page, the channel's row at now, hide. */
    fun channelMenu() {
        val at = focus ?: return
        val channel = live.guideRows.getOrNull(at.row.toInt())?.let { live.row(it.channelId) }?.channel ?: return
        FocusRemember.lastOne = gridFocus
        val menu = live.channelMenu(channel)
        glowApp.sheet.value = SheetRequest("", menu.map { Choice(it.action.name, it.label) }, selected = null,
            cautionary = setOf(LiveChannelAction.HIDE.name)) { picked ->
            when (menu.firstOrNull { it.action.name == picked }?.action) {
                // The player takes the focus: nothing to hand back to the grid under it.
                LiveChannelAction.TUNE -> { FocusRemember.lastOne = null; live.select(channel.id); onTune() }
                LiveChannelAction.FAVOURITE -> live.toggleFavourite(channel.id)
                LiveChannelAction.INFO -> live.detail(at.row, at.cell)?.let { FocusRemember.lastOne = null; TvLiveHolder.detail = it }
                LiveChannelAction.PROGRAMME -> { val next = live.focusAt(at.row, live.window?.window?.now ?: 0L) ?: LiveFocus(at.row, 0u); focus = next; reveal(next) }
                LiveChannelAction.HIDE -> live.hide(channel.id, true)
                // "Sender bearbeiten" is not offered here: it stands in the settings.
                LiveChannelAction.EDIT, null -> {}
            }
        }
    }
    Box(Modifier.fillMaxSize()) {
    // The glow every page carries: Live TV has no picture of its own, so the start page's, as on Search and Merkliste.
    TvGlow(glowApp, image = tvStartGlowImage(glowApp))
    // No programme header above the grid (tvOS `TVLiveGuideView`): the chips sit right under the tab bar and the grid takes
    // the rest of the screen, running to its right and bottom edges so later programmes and the next channels peek in.
    Column(Modifier.fillMaxSize().onFocusChanged { TvLiveHolder.pageHasFocus = it.hasFocus }
            .padding(start = TvTheme.edgePage).padding(top = TvTheme.guideSafeTop + TvTheme.edgeTop + TvTheme.stripHeight)) {
        // The chips scroll in the room left of the day button, which stands at the right end of the row.
        Row(Modifier.fillMaxWidth().padding(end = TvTheme.edgePage).height(TvTheme.chipHeight + 12.dp),
            horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md)), verticalAlignment = Alignment.CenterVertically) {
          Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm)),
              verticalAlignment = Alignment.CenterVertically) {
            TvChip(translated("Suchen"), searching, modifier = Modifier.focusRequester(chipFocus)) { searching = true }
            live.groups.forEach { g -> TvChip(g.title, live.activeGroup == g.id) { live.group(g.id) } }
            if (!LiveGuideMath.nowInView(now, scrollMin, viewport)) TvChip(translated("‹ Jetzt"), false) { live.jumpToNow(); maxOf(0, now - 10).let { snapMin = it; scrollMin = it } }
          }
            // **The single day button** (tvOS `dayMenu`): the day on screen, and under it the box of the days.
            TvChip(currentDay?.title ?: translated("Heute"), dayOpen, leading = de.paulherter.swiftly.shared.Glyph.Calendar,
                   trailing = de.paulherter.swiftly.shared.Glyph.AngleDown,
                   modifier = Modifier.focusRequester(dayButton).onGloballyPositioned { dayAnchor = it.boundsInRoot() }) { dayOpen = !dayOpen }
        }
        if (searching) {
            TvLiveSearch(live, onTune = { id -> live.select(id); searching = false; live.search(""); onTune() },
                onLater = { hit ->
                    // The search looks through every channel: one outside the chosen group has its row only in "Alle Sender",
                    // and the rows of that group are read a moment later.
                    fun rowOf() = live.guideRows.indexOfFirst { it.channelId == hit.channelId }
                    if (rowOf() < 0) live.group("all")
                    searching = false; live.search("")
                    laterScope.launch {
                        val row = withTimeoutOrNull(3_000) { snapshotFlow { rowOf() }.first { it >= 0 } } ?: return@launch
                        live.focusAt(row.toUInt(), hit.start)?.let { f ->
                            TvLiveHolder.detail = live.detail(f.row, f.cell); focus = f; live.focused(f.row); reveal(f)
                        }
                    }
                }, close = { searching = false; live.search("") })
        } else when (shows) {
            is LiveGuideShows.Loading -> LoadingRows(gridFocus) { loadingHeld = it }
            is LiveGuideShows.Empty -> Notice(translated("Keine Programmdaten"))
            is LiveGuideShows.NoLiveTv -> Notice(translated("Auf diesem Server gibts kein Live TV."))
            is LiveGuideShows.Failed -> Notice(shows.failure?.let { live.listFailureText(it) } ?: translated("Kein Netz"),
                action = translated("Aktualisieren") to { live.refreshGuide() }, focus = gridFocus, held = { retryHeld = it })
            is LiveGuideShows.Grid -> when (val b = live.body) {
                is LiveGuideBody.EmptyGroup -> Notice(b.text, action = translated("Alle Sender zeigen") to { live.group("all") }, focus = gridFocus)
                is LiveGuideBody.Grid -> {
                    val s = live.guideState
                    when {
                        s is LiveGuideState.Cached && s.refreshing -> Text(translated("Wird aktualisiert"), style = TvTheme.small, color = Theme.fontQuiet)
                        s is LiveGuideState.Stale || s is LiveGuideState.NeverUpdated -> TvChip(translated("Aktualisieren"), false) { live.refreshGuide() }
                        s is LiveGuideState.Offline -> Text(translated("Kein Netz"), style = TvTheme.small, color = Theme.fontQuiet)
                    }
                    Grid(live, focus, scrollMin, snapMin == scrollMin, now, gridFocus, onMenu = { channelMenu() }, onMove = move@{ dir, held ->
                        // **Held Up or Down runs faster** (tvOS `move`): after the third repeat each press moves three channels.
                        if (held >= 3 && (dir == LiveDir.UP || dir == LiveDir.DOWN)) repeat(2) {
                            val f = focus ?: return@repeat
                            (live.neighbour(f.row, f.cell, dir) as? LiveNeighbour.Cell)?.let { focus = it.focus }
                        }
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
                                    live.focusAt(next.row, origin + scrollMin.toLong() * 60_000)?.let { next = it }
                                }
                                focus = next; if (dir == LiveDir.UP || dir == LiveDir.DOWN) live.focused(next.row); reveal(next)
                            }
                            is LiveNeighbour.Paged -> live.focusAt(n.row, n.at)?.let { focus = it; reveal(it) }
                            is LiveNeighbour.Edge -> if (dir == LiveDir.UP) { if (!chipFocus.findsTarget()) manager.moveFocus(FocusDirection.Up) }
                        }
                    }, onOk = {
                        val cur = focus
                        if (cur != null) when (val a = live.activate(cur.row, cur.cell)) {
                            is LiveActivation.Tune -> { live.select(a.channelId); onTune() }
                            is LiveActivation.Detail -> TvLiveHolder.detail = a.detail
                            // A channel without guide data still plays: Select tunes it at once (tvOS `activate`).
                            else -> live.guideRows.getOrNull(cur.row.toInt())?.channelId?.takeIf { it.isNotEmpty() }?.let { live.select(it); onTune() }
                        }
                    })
                }
            }
        }
    }
    }
    // Back in the day box closes it and hands the focus back to the day button.
    BackHandler(enabled = dayOpen) { dayOpen = false; TvFocus.soon(dayButton) }
    if (dayOpen) DayBox(live, currentDay, dayAnchor, choose = { d -> live.day(d); dayOpen = false; TvFocus.soon(gridFocus) })
    BackHandler(enabled = searching) { searching = false; live.search("") }
}

/** Asks a focus target until the frame that makes it reachable again has passed. */
private object TvFocus {
    fun soon(target: FocusRequester) {
        @OptIn(DelicateCoroutinesApi::class)
        GlobalScope.launch(Dispatchers.Main) { repeat(5) { delay(if (it == 0) 16 else 60); if (runCatching { target.requestFocus() }.getOrDefault(false)) return@launch } }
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
        val y = with(density) { (a.bottom - origin.y).toDp() } + TvTheme.panelGap
        // The page goes dark behind the open box, as behind every menu.
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = de.paulherter.swiftly.design.parts.SwiftlyTvLook.menuVeil)))
        Column(Modifier.offset(x = maxOf(0.dp, x), y = y).width(width).tvMenuGlass(smoothRoundedShape(TvTheme.cornerCard)).padding(TvTheme.panelInset)
                .focusProperties { exit = { FocusRequester.Cancel } }.focusGroup(),
            verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
            Text(live.daySheetTitle, style = TvTheme.small, color = SwiftlyTokens.Colors.textOnGlass.color, modifier = Modifier.padding(horizontal = TvTheme.rowInner, vertical = tvDp(SwiftlyTokens.TV.Spacing.xs)))
            Column(Modifier.heightIn(max = 215.dp).verticalScroll(rememberScrollState())) {
                live.days.forEach { d ->
                    val chosen = d.dayStartUtcMs == current?.dayStartUtcMs
                    FocusArea(if (chosen || (current == null && d === live.days.first())) Modifier.focusRequester(first) else Modifier,
                              magnifier = 1f, perform = { choose(d) }) { focus ->
                        // A row of a menu (tvOS `TVMenuRowStyle`), the day on screen ticked at its end.
                        val ink = if (focus) Theme.reason else SwiftlyTokens.Colors.textOnGlass.color
                        Row(Modifier.fillMaxWidth().height(TvTheme.menuRowHeight).clip(smoothRoundedShape(TvTheme.cornerMenuRow))
                                .background(if (focus) TvTheme.focusWhite else Color.Transparent).semantics { selected = chosen }.padding(horizontal = TvTheme.rowInner),
                            verticalAlignment = Alignment.CenterVertically) {
                            Text(d.title, style = TvTheme.body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Medium), color = ink, maxLines = 1, modifier = Modifier.weight(1f))
                            if (chosen) Symbol(Glyph.Checkmark, 12.dp, color = ink, strength = Strength.Semibold)
                        }
                    }
                }
            }
            if (live.daySheetFootnote.isNotEmpty())
                Text(live.daySheetFootnote, style = TvTheme.small, color = SwiftlyTokens.Colors.textOnGlass.color, modifier = Modifier.padding(horizontal = TvTheme.rowInner, vertical = tvDp(SwiftlyTokens.TV.Spacing.xs)))
        }
    }
}

/** A full-page state (tvOS `TVLiveNotice`): the symbol on its disc, the sentence, and the way out when there is one. */
@Composable
private fun Notice(text: String, symbol: Glyph = Glyph.Tv, action: Pair<String, () -> Unit>? = null, focus: FocusRequester? = null,
                   modifier: Modifier = Modifier.fillMaxSize(), /** Whether the button holds the focus. */ held: (Boolean) -> Unit = {}) {
    Column(modifier.padding(end = TvTheme.edgePage), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        TvStatusDisc(symbol)
        Text(text, style = TvTheme.rail, color = Theme.fontText, textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.padding(top = 20.dp))
        action?.let { (title, perform) ->
            TvButton(title, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.lg)).onFocusChanged { held(it.hasFocus) }
                .then(if (focus != null) Modifier.focusRequester(focus) else Modifier), perform = perform)
        }
    }
}

/**
 * Hands the focus on when the loading rows make room. [held] is read while the new state is composed, before the rows are taken away: a
 * node that leaves reports the loss of its focus first, so in its `onDispose` nothing held the focus any more and it fell back to the
 * first tab ("Start").
 */
@Composable
internal fun FocusFromLoading(loading: Boolean, held: () -> Boolean, hand: () -> Unit) {
    val had = remember(loading) { !loading && held() }
    LaunchedEffect(loading) { if (had) hand() }
}

/** The guide on its way: four resting rows where the channels will stand. They hold the focus, so the bar's Down has a place to go. */
@Composable
private fun LoadingRows(focus: FocusRequester, held: (Boolean) -> Unit) {
    val words = translated("Wird aktualisiert")
    Column(Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { held(it.isFocused) }.focusable()
            .semantics { contentDescription = words }, verticalArrangement = Arrangement.spacedBy(cellGap)) {
        repeat(4) { LoadField(Modifier.fillMaxWidth().height(cellHeight), TvTheme.cornerCell) }
    }
}

@Composable
private fun Grid(live: TvLiveModel, focus: LiveFocus?, scrollMin: Int, snap: Boolean, now: Int, requester: FocusRequester,
                 onMove: (LiveDir, Int) -> Unit, onMenu: () -> Unit, onOk: () -> Unit) {
    val press = remember { LivePress() }
    var hasFocus by remember { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize().focusRequester(requester).onFocusChanged { hasFocus = it.hasFocus }.focusable().onPreviewKeyEvent { e ->
        val native = e.nativeKeyEvent
        if (e.key == Key.DirectionCenter || e.key == Key.Enter || e.key == Key.NumPadEnter) {
            if (e.type == KeyEventType.KeyUp) { if (press.up()) onOk() }
            else if (press.down(native.repeatCount, native.eventTime - native.downTime, native.isLongPress)) { KeysLock.afterLongPress(); onMenu() }
            return@onPreviewKeyEvent true
        }
        // The remote's menu key opens the same menu.
        if (e.key == Key.Menu) {
            if (e.type == KeyEventType.KeyDown && native.repeatCount == 0) { KeysLock.afterLongPress(); onMenu() }
            return@onPreviewKeyEvent true
        }
        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent e.key in setOf(Key.DirectionUp, Key.DirectionDown, Key.DirectionLeft, Key.DirectionRight)
        val held = native.repeatCount
        when (e.key) {
            Key.DirectionUp -> { onMove(LiveDir.UP, held); true }
            Key.DirectionDown -> { onMove(LiveDir.DOWN, held); true }
            Key.DirectionLeft -> { onMove(LiveDir.LEFT, held); true }
            Key.DirectionRight -> { onMove(LiveDir.RIGHT, held); true }
            else -> false
        }
    }) {
        // Rows that touch the bottom edge count too: the next channel peeks in under the last whole row (tvOS `grid`).
        val fit = maxOf(1, kotlin.math.ceil((maxHeight - rulerHeight) / (cellHeight + cellGap)).toInt())
        val focusRow = focus?.row?.toInt() ?: 0
        // At the end the last channel stands whole, above the edge (the peek row is not a place to rest).
        val first = maxOf(0, minOf(focusRow - 2, maxOf(0, live.guideRows.size - maxOf(1, fit - 1))))
        // The rows from here on, again on every move and group: without it the guide stays empty below the first pages.
        LaunchedEffect(live, first, fit, live.activeGroup, live.guideRows.size) { if (live.guideRows.isNotEmpty()) live.visibleGuideRows(first, fit + LiveViewport.AHEAD) }
        // Focus rule 6: a row change glides with the system's scroll curve; the focused cell itself switches at once.
        val glide by androidx.compose.animation.core.animateFloatAsState(first.toFloat(),
            tvTween(TvSpec.focusMs), label = "guideRows")
        // Turning the page glides too; the way back to now stands there at once.
        val shift = remember { androidx.compose.animation.core.Animatable(scrollMin.toFloat()) }
        val shiftSpec = tvTween<Float>(TvSpec.focusMs)
        LaunchedEffect(scrollMin, snap) { if (snap) shift.snapTo(scrollMin.toFloat()) else shift.animateTo(scrollMin.toFloat(), shiftSpec) }
        val left = shift.value
        val drawFrom = maxOf(0, kotlin.math.floor(glide).toInt())
        val last = minOf(live.guideRows.size, kotlin.math.ceil(glide).toInt() + fit)
        val screenWidth = maxWidth.value
        val nowShown = LiveGuideMath.nowInView(now, scrollMin, LiveGuideMath.viewport)
        val nowX = channelColumn.value + (now - left) * perMinute.value
        Box(Modifier.fillMaxWidth().height(rulerHeight).clip(androidx.compose.ui.graphics.RectangleShape)) {
            live.ruler.forEach { t ->
                val x = (t.minute.toInt() - left) * perMinute.value
                // The now tag (centred on the line) wins over a tick label it would cover.
                val covered = nowShown && live.nowLabel.isNotEmpty() && channelColumn.value + x < nowX + 35f && channelColumn.value + x + 40f > nowX - 35f
                if (x >= 0 && !covered) Text(t.label, style = TvTheme.small, color = Theme.fontQuiet, modifier = Modifier.offset(x = channelColumn + x.dp))
            }
            // The now tag above the line (design `.nowtag`: accent capsule centred on the line, text from the core).
            // Its digits stand without the wide tracking of the uppercase overline, as on tvOS.
            if (nowShown && live.nowLabel.isNotEmpty()) Text(live.nowLabel,
                style = Theme.group.copy(letterSpacing = 0.sp, fontFeatureSettings = "tnum"), color = Theme.onAccent, maxLines = 1,
                modifier = Modifier.layout { m, c ->
                        val p = m.measure(c.copy(minWidth = 0, maxWidth = androidx.compose.ui.unit.Constraints.Infinity))
                        layout(c.maxWidth, p.height) { p.place((nowX.dp.toPx() - p.width / 2f).toInt(), 1.5.dp.roundToPx()) }
                    }.height(18.dp).background(Theme.accent, androidx.compose.foundation.shape.CircleShape)
                    .padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.xs)).wrapContentHeight(Alignment.CenterVertically))
        }
        Box(Modifier.padding(top = rulerHeight).fillMaxSize().clip(androidx.compose.ui.graphics.RectangleShape)) {
            val channelsById = remember(live.channelRows) { live.channelRows.associateBy { it.channel.id } }
            for (index in drawFrom until last) {
                val row = live.guideRows.getOrNull(index) ?: continue
                // By its id: the guide and the channel list may differ in length, a name never stands beside another channel's row.
                val channel = channelsById[row.channelId]
                Row(Modifier.offset(y = (cellHeight + cellGap) * (index - glide)).height(cellHeight)) {
                    // The channel column: logo (half a row high, 4:3), then number over name, on the page without a plate.
                    // It fills the row's height: centred beside its programmes, not at the row's top.
                    Row(Modifier.width(channelColumn).fillMaxHeight().padding(end = tvDp(SwiftlyTokens.TV.Spacing.sm)), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                        channel?.channel?.let { de.paulherter.swiftly.LogoTile(it, width = logoWidth, height = logoHeight) }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                            Text(channel?.channel?.number.orEmpty(), style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet, maxLines = 1)
                            // tvOS `minimumScaleFactor(0.7)`: a long name gets smaller before it is cut.
                            ShrinkingText(channel?.channel?.name.orEmpty(), TvTheme.tile, Theme.fontText, minScale = 0.7f)
                        }
                    }
                    Box(Modifier.fillMaxWidth().clip(androidx.compose.ui.graphics.RectangleShape)) {
                        row.cells.forEachIndexed { ci, cell ->
                            val on = hasFocus && focus?.row?.toInt() == index && focus.cell.toInt() == ci
                            val gap = cell.kind is LiveCellKind.Gap
                            val rawX = (cell.startMin.toInt() - left) * perMinute.value
                            val rawW = (cell.endMin - cell.startMin).toInt() * perMinute.value - cellGap.value
                            // A programme that began left of the edge keeps only its visible part, its title at the edge (tvOS
                            // `cellView`). Drawn at its true start it was wider than the row: `width` is capped at the row's
                            // width, so after paging a long programme its box ended left of the edge and the focused cell vanished.
                            // What starts right of the screen is not built either: a row holds the whole day.
                            if (rawX + rawW <= 0f || rawX > screenWidth) return@forEachIndexed
                            val x = maxOf(rawX, 0f)
                            val w = maxOf(cellMinWidth.value, rawW - (x - rawX))
                            // A cell too narrow for its text keeps its block but hides the words (tvOS `showsText`).
                            val showsText = w >= 16f + cellMinWidth.value
                            Column(Modifier.offset(x = x.dp).width(w.dp).height(cellHeight).clip(smoothRoundedShape(TvTheme.cornerCell))
                                    .background(if (on) TvTheme.focusWhite else Theme.area).padding(horizontal = 8.dp),
                                verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs), Alignment.CenterVertically)) {
                                if (showsText) Text(if (gap) translated("Keine Programmdaten") else cell.title, style = TvTheme.tile,
                                    color = if (on) Theme.reason else if (gap) Theme.fontVeryQuiet else Theme.fontText, maxLines = 1,
                                    overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                                // The second line: remaining time of what airs, start time of a later programme.
                                cellMeta(cell, channel)?.takeIf { showsText }?.let { m ->
                                    Text(m, style = TvTheme.small.copy(fontFeatureSettings = "tnum"), maxLines = 1,
                                         color = if (on) Theme.reason.copy(alpha = 0.7f) else Theme.fontQuiet)
                                }
                            }
                        }
                    }
                }
            }
            val nx = (now - left) * perMinute.value
            // The line ends with the last channel (tvOS `nowLineView`); with more channels below it runs to the edge.
            if (nx >= 0) Box(Modifier.offset(x = channelColumn + nx.dp).width(1.dp).height((cellHeight + cellGap) * maxOf(0f, last - glide)).background(Color.White.copy(alpha = 0.28f)))
        }
    }
}

/**
 * **A programme's page** (tvOS `TVLiveDetailPage`): title, episode, time and length, the description, and the button that tunes the
 * channel. It covers the whole screen; Back closes it and the focus goes back to the guide.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun TvLiveDetailPage(d: LiveCellDetail, close: () -> Unit, tune: () -> Unit) {
    val button = remember { FocusRequester() }
    BackHandler(onBack = close)
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); TvFocus.soon(button) }
    Column(Modifier.fillMaxSize().background(Theme.reason).padding(TvTheme.edgePage)
            .focusProperties { exit = { FocusRequester.Cancel } }.focusGroup(),
        verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm), Alignment.CenterVertically)) {
        val ends = androidx.compose.ui.text.style.TextOverflow.Ellipsis
        Text(d.title, style = TvTheme.titleLarge, color = Theme.fontText, maxLines = 2, overflow = ends)
        d.episodeTitle?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 2, overflow = ends) }
        // While it airs the meta line already ends with the time left; the time in front would say it twice.
        Text((if (d.airing) listOf(d.metaText) else listOf(d.timeText, d.metaText)).filter { it.isNotEmpty() }.joinToString(" · "), style = TvTheme.small, color = Theme.fontVeryQuiet)
        d.overview?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 6, overflow = ends, modifier = Modifier.widthIn(max = TvSpec.messageWidth)) }
        TvButton(d.tuneLabel, modifier = Modifier.padding(top = TvTheme.spacingAboveButtons).focusRequester(button), perform = tune)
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
    // A new state of the channel starts the wait again (tvOS `onChange(of: phase)`): a slow tune does not outlast the controls.
    LaunchedEffect(controlsTick, controls, sheetOpen, phase) { if (controls && !sheetOpen) { delay(8000); controls = false } }
    var focusTarget by remember { mutableStateOf(pillChannels) }
    fun show(at: FocusRequester = pillChannels) { focusTarget = at; controls = true; controlsTick++; TvFocus.soon(at) }
    fun hide() { controls = false; TvFocus.soon(picture) }
    // **Home ends the stream, the return tunes the channel again** with the controls up; an open sheet stays as it was.
    @Suppress("DEPRECATION")
    val lifeRun = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    DisposableEffect(live, lifeRun) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) live.screenLeft()
            if (event == androidx.lifecycle.Lifecycle.Event.ON_START &&
                live.screenBack(TvLiveHolder.playing && TvLiveHolder.model === live) && !menu.isOpen && !listOpen) show()
        }
        lifeRun.addObserver(observer)
        onDispose { lifeRun.removeObserver(observer); live.screenBack(false) }
    }
    fun openMenu(kind: de.paulherter.swiftly.MenuKind, from: FocusRequester) {
        opener = from
        val t = runCatching { live.tracks() }.getOrNull()
        menu.audioSelected = t?.audio?.firstOrNull { it.selected }?.index?.toInt() ?: -1
        menu.subtitleSelected = if (t?.subtitlesOff == true) -1 else t?.subtitles?.firstOrNull { it.selected }?.index?.toInt() ?: -1
        menu.tracksArrived = { true }
        menu.pictureShown = { true }
        menu.open(kind)
    }
    // A sheet closed: back to the pill that opened it, with the controls up.
    LaunchedEffect(sheetOpen) { if (!sheetOpen && opener != null) { delay(TvTheme.focusDeadline); show(opener!!) } }
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); show() }
    // Back, as tvOS `back()`: a sheet closes (the menu layer and the channel sheet answer first), then the controls go, then the
    // player leaves (which ends the stream).
    BackHandler { when { controlsShown -> hide(); else -> { live.stop(); onClose() } } }
    val playingId = (phase as? LivePhase.Playing)?.channelId
    val row = live.playerRow?.takeIf { it.channel.id == playingId }
    // The controls are there before the channel plays: the focus goes to the pills at once, to the picture when they go.
    LaunchedEffect(controlsShown, failed) {
        if (controlsShown) TvFocus.soon(focusTarget) else if (!sheetOpen && !failed) TvFocus.soon(picture)
    }
    val controlsTop = remember { ControlsTop() }
    var captions by remember { mutableStateOf<CaptionLayer?>(null) }
    // The subtitles stand above the live row while the controls show, with the film player's move.
    captions?.let { layer -> SubtitleClearanceEffect(layer, controlsShown, controlsTop, layer = false, tv = true) { layer.clearanceSet(it) } }
    val look = app.settings.subtitleLook
    LaunchedEffect(captions, look, SystemCaptions.version) { captions?.apply(runCatching { SystemCaptions.facts(look, true) }.getOrNull()) }
    DisposableEffect(live) { onDispose { live.engine.captionsDrop() } }
    Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color)) {
        AndroidView(factory = { live.engine.frame.also { (it.parent as? android.view.ViewGroup)?.removeView(it) } }, modifier = Modifier.fillMaxSize())
        val scrim by androidx.compose.animation.core.animateFloatAsState(if (controlsShown || sheetOpen) 1f else 0f, tween(controlsFadeMs), label = "liveScrim")
        val controlsAlpha by androidx.compose.animation.core.animateFloatAsState(if (controlsShown) 1f else 0f, tween(controlsFadeMs), label = "liveControls")
        if (scrim > 0.01f) Box(Modifier.fillMaxSize().graphicsLayer { alpha = de.paulherter.swiftly.design.parts.SwiftlyVeilCurve.veil(scrim) }.background(PlayerScrim))
        // Above the scrim (full brightness), below the controls.
        AndroidView(factory = { live.engine.captionsMake(it).also { captions = live.engine.captions } }, modifier = Modifier.fillMaxSize())
        // The picture holds the focus while the controls are away: Up/Down zap, a click or a side step fetches them.
        Box(Modifier.fillMaxSize().focusRequester(picture).focusProperties { canFocus = !controlsShown && !sheetOpen && !failed }.focusable()
            .onPreviewKeyEvent { e -> liveKeys(live, e, failed) { show() } })
        Column(Modifier.fillMaxSize().graphicsLayer { alpha = controlsAlpha }
                .padding(start = TvTheme.edgePage, end = TvTheme.edgePage, top = TvTheme.edgeTop, bottom = TvPlayerPillMetric.bottom)) {
            // The film player's head: the channel where the title stands, the programme where the meta line stands.
            Text(row?.let { "${it.channel.number}  ${it.channel.name}" }.orEmpty(), style = TvTheme.titleLarge.copy(letterSpacing = (-0.6).sp), color = Theme.font, maxLines = 1)
            Text(row?.let { it.now?.title ?: it.remainingText }.orEmpty(), style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1,
                 modifier = Modifier.padding(top = 5.dp))
            Spacer(Modifier.weight(1f))
            // The programme's range, how far it is and when it ends (the shared live row, `.live` mode on the TV).
            row?.now?.let { now ->
                row.afterText?.let { Text(it, style = TvTheme.tile.copy(fontWeight = FontWeight.Normal), color = SwiftlyTokens.Colors.textSecondary.color, maxLines = 1,
                    modifier = Modifier.padding(bottom = tvDp(SwiftlyTokens.TV.Spacing.sm))) }
                val times = TvTheme.tile.copy(fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
                Row(Modifier.measureControlsTop(controlsTop), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md))) {
                    Text(clockText(now.start), style = times, color = Theme.font)
                    // The shared progress line: accent on the quiet track, as every progress outside the film's own bar.
                    de.paulherter.swiftly.design.parts.SwiftlyProgress(row.progress ?: 0f, Modifier.weight(1f))
                    Text(translated("Endet um %s", clockText(now.end)), style = times, color = Theme.font)
                }
            }
            // The film player's pill row: Sender in Folgen's place, then Untertitel & Ton and Einstellungen.
            CompositionLocalProvider(de.paulherter.swiftly.design.LocalFocusHold provides !controlsShown) { TvPlayerPills(listOf(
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
                    }) }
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
            playing = { true }, copy = { first -> de.paulherter.swiftly.surfacePicture(live.engine.surface, first) })
        if (listOpen) TvLiveChannelSheet(live, playingId, close = { listOpen = false }) { id -> if (id != playingId) live.select(id); listOpen = false }
    }
}

/** Scrim, texts and pills of the live player come and go together. */
private const val controlsFadeMs = 120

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
internal fun ShrinkingText(text: String, style: androidx.compose.ui.text.TextStyle, color: Color, minScale: Float) {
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
private fun TvLiveLoader() = de.paulherter.swiftly.Spinner(43.dp, Theme.font)

/** Every menu of the live player, built by the core from the open session (the phone's `liveMenus`). */
private fun liveMenus(app: SwiftlyApplication, live: TvLiveModel): de.paulherter.swiftly.rustcore.PlayerMenus =
    live.menuState.let { live.vm.player() }.menus(de.paulherter.swiftly.rustcore.PlayerMenusInputs(
        language = de.paulherter.swiftly.shared.Texts.language, techBadge = app.settings.techBadge, group = null,
        look = de.paulherter.swiftly.lookInfo(app), seasons = emptyList(), shownSeason = null,
        handoff = live.vm.handoffMenuInput(emptyList()), system = de.paulherter.swiftly.rustcore.PlayerMenuSystem.ANDROID_TV))

/** A press of the live menus: the core runs the player's intents, what comes back is the shell's (the phone's `livePress`). */
private fun livePress(app: SwiftlyApplication, live: TvLiveModel, action: de.paulherter.swiftly.rustcore.PlayerMenuAction) {
    if (!liveCarriesOut(action)) return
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
    val keys = remember(channels) { RowKeys(channels.map { it.id }) }
    val keysNow by rememberUpdatedState(keys)
    val rows = live.channelRows
    val at = channels.indexOfFirst { it.id == playing }.coerceAtLeast(0)
    val current = remember { FocusRequester() }
    // Up from the first row goes to the chip of the group on show (tvOS `onMoveCommand`), not to the nearest one.
    val activeChip = remember { FocusRequester() }
    val firstRow = if (live.groups.any { it.id == live.activeGroup }) Modifier.focusProperties { up = activeChip } else Modifier
    val list = androidx.compose.foundation.lazy.rememberLazyListState(maxOf(0, at - 2))
    de.paulherter.swiftly.TopWithEveryGroup(list, live.activeGroup)
    LaunchedEffect(Unit) { TvFocus.soon(current) }
    LaunchedEffect(live.activeGroup) {
        androidx.compose.runtime.snapshotFlow { list.layoutInfo.visibleItemsInfo.mapNotNull { it.key as? String } }
            .collect { shown -> live.visibleChannelRows(shown.mapNotNull { keysNow.channel(it) }) }
    }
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
    // The sheets' full-screen glass over the running copy of the picture (tvOS `SwiftlyPlayerFullMenu` around the pane).
    val picture = remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    de.paulherter.swiftly.design.parts.RunPlayerBackdrop(true, picture, playing = { true }) { first -> de.paulherter.swiftly.surfacePicture(live.engine.surface, first) }
    Box(Modifier.fillMaxSize().focusProperties { exit = { FocusRequester.Cancel } }.focusGroup()) {
        de.paulherter.swiftly.design.parts.SwiftlyPlayerGlassBackdrop(picture, wide = true, dark = 0.82f)
        // The head of the other player sheets: the title on the title-safe margin; the pane below, 860 pt wide (halved).
        Column(Modifier.padding(start = tvDp(SwiftlyTokens.TV.Spacing.page), top = 30.dp).width(430.dp).fillMaxHeight()) {
            Box(Modifier.height(40.dp), contentAlignment = Alignment.CenterStart) {
                Text(de.paulherter.swiftly.rustcore.playerListLabel(true, false),
                     style = TvTheme.titleLarge,
                     color = Theme.font, maxLines = 1)
            }
            Spacer(Modifier.height(16.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(tvDp(SwiftlyTokens.TV.Spacing.xs)), horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
                    live.groups.forEach { g ->
                        TvChip(g.title, live.activeGroup == g.id, if (live.activeGroup == g.id) Modifier.focusRequester(activeChip) else Modifier) { live.group(g.id) }
                    }
                }
                LazyColumn(Modifier.weight(1f), state = list, verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs)),
                           contentPadding = PaddingValues(top = 4.dp, bottom = 34.dp)) {
                    previous?.let { p ->
                        item(key = "__previous__") {
                            FocusArea(firstRow, magnifier = 1f, perform = { pick(p.id) }) { focus ->
                                Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) TvTheme.focusWhite else Color.Transparent)
                                        .padding(start = tvDp(SwiftlyTokens.TV.Spacing.xs), end = tvDp(SwiftlyTokens.TV.Spacing.md), top = tvDp(SwiftlyTokens.TV.Spacing.xs), bottom = tvDp(SwiftlyTokens.TV.Spacing.xs)),
                                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                                    Box(Modifier.size(60.dp, 34.dp), contentAlignment = Alignment.Center) {
                                        Symbol(Glyph.History, 15.dp, color = if (focus) Color.Black.copy(alpha = 0.6f) else Theme.fontQuiet)
                                    }
                                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
                                        Text(translated("Zurück zu %@", p.name), style = TvTheme.tile.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                                             color = if (focus) SwiftlyTokens.Colors.baseBlack.color else Theme.font, maxLines = 1)
                                        Text(detail(p, false), style = TvTheme.small, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                                             color = if (focus) Color.Black.copy(alpha = 0.6f) else Theme.fontVeryQuiet)
                                    }
                                }
                            }
                        }
                    }
                    itemsIndexed(channels, key = { i, _ -> keys[i] }) { i, c ->
                        val now = c.id == playing
                        FocusArea((if (i == 0 && previous == null) firstRow else Modifier).then(if (i == at) Modifier.focusRequester(current) else Modifier),
                                  magnifier = 1f, perform = { pick(c.id) }) { focus ->
                            Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(if (focus) TvTheme.focusWhite else Color.Transparent)
                                    .padding(start = tvDp(SwiftlyTokens.TV.Spacing.xs), end = tvDp(SwiftlyTokens.TV.Spacing.md), top = tvDp(SwiftlyTokens.TV.Spacing.xs), bottom = tvDp(SwiftlyTokens.TV.Spacing.xs)),
                                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                                Box(Modifier.size(60.dp, 34.dp).clip(smoothRoundedShape(TvTheme.cornerSmall))
                                        .background(Color.hsv(c.hue.toFloat(), 0.35f, 0.35f)), contentAlignment = Alignment.Center) {
                                    c.logo?.let { ServerPicture(it.url, null, Modifier.fillMaxSize().padding(tvDp(SwiftlyTokens.TV.Spacing.xs)), contentScale = androidx.compose.ui.layout.ContentScale.Fit) }
                                        ?: LogoName(c.name)
                                }
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
                                    Text("${c.number} · ${c.name}", style = TvTheme.tile.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                                         color = if (focus) SwiftlyTokens.Colors.baseBlack.color else Theme.font, maxLines = 1)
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

/** The channel's name where a logo is missing (tvOS `TVLiveChannelPane`): two centred lines that shrink a little before they are cut. */
@Composable
private fun LogoName(name: String) {
    BoxWithConstraints(Modifier.fillMaxSize().padding(tvDp(SwiftlyTokens.TV.Spacing.xs)), contentAlignment = Alignment.Center) {
        val measurer = androidx.compose.ui.text.rememberTextMeasurer()
        val base = de.paulherter.swiftly.design.parts.partFont(de.paulherter.swiftly.design.SwiftlyPending.tvChannelName).copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        val room = constraints
        val style = remember(name, room) {
            val steps = listOf(1f, 0.9f, 0.8f).map { base.copy(fontSize = base.fontSize * it, lineHeight = base.lineHeight * it) }
            steps.firstOrNull { !measurer.measure(name, it, maxLines = 2, constraints = androidx.compose.ui.unit.Constraints(maxWidth = room.maxWidth)).hasVisualOverflow } ?: steps.last()
        }
        Text(name, style = style, color = Theme.fontQuiet, maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
    }
}

@Composable
private fun BoxScope.FailureCard(live: TvLiveModel, failure: LiveTuneFailure) {
    val text = live.failureText(failure)
    val r = remember { FocusRequester() }
    LaunchedEffect(failure) { delay(TvTheme.focusDeadline); runCatching { r.requestFocus() } }
    // Up, Down and the digits still change the channel: a broken one must not be a dead end.
    Column(Modifier.align(Alignment.Center).onPreviewKeyEvent { liveKeys(live, it, true) {} }
            .clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.reason.copy(alpha = 0.85f)).padding(28.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
        Text(text.text, style = TvTheme.titleLarge, color = Theme.font)
        text.detail?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
        Row(Modifier.padding(top = TvTheme.spacingAboveButtons), horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.lg))) {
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
    /** The programme whose page covers the guide. */
    var detail by mutableStateOf<LiveCellDetail?>(null)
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
    // The model runs in this scope: it goes with it. Kept for the next screen of the same account it would stand still for good.
    val mine = remember { arrayOfNulls<TvLiveModel>(1) }
    DisposableEffect(Unit) {
        onDispose {
            val live = mine[0] ?: return@onDispose
            mine[0] = null
            if (TvLiveHolder.model === live) { TvLiveHolder.playing = false; TvLiveHolder.detail = null; TvLiveHolder.model = null; live.release() }
        }
    }
    // **One model per profile**: its rights (the server's Live TV answer is per user), channels and favourites belong to the account it was
    // built for. The holder outlives a profile switch (the start's "Wer schaut?" runs after the first model exists), so a model
    // of another account is dropped and built anew: otherwise the tab shows the previous profile's state.
    LaunchedEffect(app.rk, app.accountSwitch.intValue) {
        val wanted = TvLiveModel.accountKeyOf(app)
        val old = TvLiveHolder.model
        // Only a model of this screen stays: one of the screen before (the app opened again while that one still closes) goes with it.
        if (old != null && old === mine[0] && old.accountKey == wanted) return@LaunchedEffect
        TvLiveHolder.playing = false
        TvLiveHolder.detail = null
        TvLiveHolder.model = null
        old?.release()
        var made: TvLiveModel? = null
        try {
            withContext(Dispatchers.IO) { made = TvLiveModel.make(app, scope) }
            mine[0] = made
            TvLiveHolder.model = made
        } finally {
            // The screen or the profile went while the model was built: nobody else would let it go.
            if (mine[0] !== made) made?.release()
        }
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
    TvLiveHolder.detail?.let { d ->
        TvLiveDetailPage(d, close = { TvLiveHolder.detail = null }) { m.select(d.channelId); TvLiveHolder.detail = null; TvLiveHolder.playing = true }
    }
    if (TvLiveHolder.playing) androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyOverVideo provides true) {
        TvLivePlayer(m) { TvLiveHolder.playing = false }
    }
}

// ---- search in the guide: the TV keyboard on the left, channels and programmes as rows on the right -------------

@Composable
private fun TvLiveSearch(live: TvLiveModel, onTune: (String) -> Unit, onLater: (LiveProgramHit) -> Unit, close: () -> Unit) {
    val focus = remember { SearchFocus(de.paulherter.swiftly.SearchState()) }
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); focus.toKeys() }
    val term = live.searchText
    Row(Modifier.fillMaxSize().padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm)), horizontalArrangement = Arrangement.spacedBy(28.dp)) {
        TvSearchKeyboard(term, { edit -> live.search(edit(live.searchText)) }, focus, speaking = false, speak = null, modifier = Modifier.fitHeight(),
                         placeholder = translated("Sender oder Sendung"))
        LazyColumn(Modifier.fillMaxHeight().weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
            if (term.isNotEmpty()) {
                val h = live.hits
                val found = live.searchRows
                if (found.isEmpty() && h.airing.isEmpty() && h.later.isEmpty()) {
                    // While the channels still load the column stays empty; the hits follow by themselves.
                    if (!h.waiting) item { Notice(translated("Nichts gefunden für „%s“.", term), Glyph.Magnifier, translated("Suche löschen") to close, modifier = Modifier.fillMaxWidth()) }
                } else {
                    val channelKeys = uniqueRowKeys(found.map { "c${it.channel.id}" })
                    itemsIndexed(found, key = { n, _ -> channelKeys[n] }) { _, r ->
                        TvResultRow("", "${r.channel.number}  ${r.channel.name}", r.now?.title) { onTune(r.channel.id) }
                    }
                    val airingKeys = uniqueRowKeys(h.airing.map { "a${it.channelId}${it.start}" })
                    itemsIndexed(h.airing, key = { n, _ -> airingKeys[n] }) { _, hit ->
                        TvResultRow(hit.startText, hit.title, hit.metaText, airing = true) { onTune(hit.channelId) }
                    }
                    val laterKeys = uniqueRowKeys(h.later.map { "l${it.channelId}${it.start}" })
                    itemsIndexed(h.later, key = { n, _ -> laterKeys[n] }) { _, hit ->
                        TvResultRow(hit.startText, hit.title, hit.dayMetaText) { onLater(hit) }
                    }
                }
            }
        }
    }
}

/** One hit (tvOS `resultRow`): the start time in its own column, the title, and at the end where and when it runs. */
@Composable
private fun TvResultRow(time: String, title: String, meta: String?, airing: Boolean = false, perform: () -> Unit) {
    FocusArea(Modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().height(42.dp).clip(smoothRoundedShape(TvTheme.cornerRow)).background(tvRowSurface(focus)).padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.lg)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md))) {
            Text(time, style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = tvRowInk(focus).copy(alpha = 0.6f), maxLines = 1, modifier = Modifier.width(75.dp))
            Text(title, style = TvTheme.tile, color = tvRowInk(focus), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            meta?.let { Text(it, style = TvTheme.small, color = if (focus) tvRowQuiet(true) else if (airing) Theme.accent else Theme.fontVeryQuiet, maxLines = 1) }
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
                horizontalArrangement = Arrangement.spacedBy(TvTheme.gridColumn)) {
            if (last != null) item(key = "last") {
                TvOnNowCard(last.logo?.url, translated("Weiter auf %s", last.name), last.number) { live.select(last.id); TvLiveHolder.playing = true }
            }
            val onNow = live.onNow
            val keys = uniqueRowKeys(onNow.map { it.channel.id })
            itemsIndexed(onNow, key = { n, _ -> keys[n] }) { _, c ->
                TvOnNowCard(c.channel.logo?.url, c.program.title, "${c.channel.number}  ${c.channel.name}") {
                    live.select(c.channel.id); TvLiveHolder.playing = true
                }
            }
        }
    }
}

/**
 * What airs on one channel (tvOS `TVLiveOnNowRail.card`): the channel's logo whole at the top, the programme in up to two lines and
 * the channel below. A logo is not a picture, so it is never cropped to the tile's shape; the surface is a list row's, white in focus.
 */
@Composable
private fun TvOnNowCard(logo: String?, title: String, meta: String, perform: () -> Unit) {
    FocusArea(Modifier.semantics { contentDescription = "$title, $meta" }, magnifier = 1f, perform = perform) { focus ->
        Column(Modifier.size(TvTheme.landscapeWidth, TvTheme.landscapeHeight).clip(smoothRoundedShape(TvTheme.cornerWide)).background(tvRowSurface(focus))
                .padding(tvDp(SwiftlyTokens.TV.Spacing.sm)), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
            logo?.let { ServerPicture(it, null, Modifier.height(28.dp), alignment = Alignment.CenterStart, contentScale = androidx.compose.ui.layout.ContentScale.Fit) }
            Spacer(Modifier.weight(1f))
            Text(title, style = TvTheme.tileCaption, color = tvRowInk(focus, Theme.fontText), maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            Text(meta, style = TvTheme.small, color = tvRowInk(focus, Theme.fontText).copy(alpha = 0.7f), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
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
