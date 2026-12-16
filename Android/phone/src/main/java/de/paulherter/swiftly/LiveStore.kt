package de.paulherter.swiftly

import android.content.Context
import android.widget.FrameLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.rustcore.AppTab
import de.paulherter.swiftly.rustcore.AppTabInputs
import de.paulherter.swiftly.rustcore.AppTabsIntent
import de.paulherter.swiftly.rustcore.LiveActivation
import de.paulherter.swiftly.rustcore.LiveCellDetail
import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelGroup
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveChannelsIntent
import de.paulherter.swiftly.rustcore.LiveChannelsVm
import de.paulherter.swiftly.rustcore.LiveDayChip
import de.paulherter.swiftly.rustcore.LiveFailure
import de.paulherter.swiftly.rustcore.LiveGuideBody
import de.paulherter.swiftly.rustcore.LiveGuideIntent
import de.paulherter.swiftly.rustcore.LiveGuideRow
import de.paulherter.swiftly.rustcore.LiveGuideState
import de.paulherter.swiftly.rustcore.LiveGuideVm
import de.paulherter.swiftly.rustcore.LiveGuideWindowPart
import de.paulherter.swiftly.rustcore.LiveHandoffPart
import de.paulherter.swiftly.rustcore.LiveHomeRail
import de.paulherter.swiftly.rustcore.LiveListView
import de.paulherter.swiftly.rustcore.LiveNotice
import de.paulherter.swiftly.rustcore.LivePageState
import de.paulherter.swiftly.rustcore.LiveOnNowCard
import de.paulherter.swiftly.rustcore.LivePhase
import de.paulherter.swiftly.rustcore.LiveRulerTick
import de.paulherter.swiftly.rustcore.LiveSearchHits
import de.paulherter.swiftly.rustcore.LiveSessionIntent
import de.paulherter.swiftly.rustcore.LiveTuneFailure
import de.paulherter.swiftly.rustcore.LiveTuneFailureText
import de.paulherter.swiftly.rustcore.LiveTv
import de.paulherter.swiftly.rustcore.LiveTvVm
import de.paulherter.swiftly.rustcore.LiveBusy
import de.paulherter.swiftly.rustcore.PlayerEngineEvent
import de.paulherter.swiftly.rustcore.PlayerPrefs
import de.paulherter.swiftly.rustcore.PlayerTracks
import de.paulherter.swiftly.rustcore.PlayerVm
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import java.util.UUID

/**
 * **Live TV on the phone: the one model over the core's `LiveTvVm` facade** (twin of `Sources/iOS/LiveStore.swift`).
 *
 * Nothing is decided here. The core owns the channel list, the guide, the session and the player; this class mirrors
 * their parts into Compose state (re-read whenever a core version moves) and forwards intents. One store per account
 * is shared by the tab and the player activity. Words (titles, remaining time, failure texts) come from the core.
 */
class LiveStore private constructor(
    private val app: SwiftlyApplication,
    private val live: LiveTv,
    val vm: LiveTvVm,
    val engine: PlayerEngine,
    private val host: Media3EngineHost,
    private val key: String,
) {
    var guideState by mutableStateOf<LiveGuideState>(LiveGuideState.Idle); private set
    var body by mutableStateOf<LiveGuideBody>(LiveGuideBody.Grid); private set
    var window by mutableStateOf<LiveGuideWindowPart?>(null); private set
    var ruler by mutableStateOf<List<LiveRulerTick>>(emptyList()); private set
    var days by mutableStateOf<List<LiveDayChip>>(emptyList()); private set
    var groups by mutableStateOf<List<LiveChannelGroup>>(emptyList()); private set
    var activeGroup by mutableStateOf(""); private set
    var listView by mutableStateOf<LiveListView>(LiveListView.Idle); private set
    var channelRows by mutableStateOf<List<LiveChannelRow>>(emptyList()); private set
    var guideRows by mutableStateOf<List<LiveGuideRow>>(emptyList()); private set
    var busy by mutableStateOf<LiveBusy?>(null); private set
    var phase by mutableStateOf<LivePhase>(LivePhase.Idle); private set
    var waitingForPicture by mutableStateOf(false); private set
    var notices by mutableStateOf<List<LiveNotice>>(emptyList()); private set
    var onNow by mutableStateOf<List<LiveOnNowCard>>(emptyList()); private set
    var lastChannel by mutableStateOf<LiveChannelCard?>(null); private set
    /** The shelf "Läuft gerade" on Home (`channelsVm.homeRail()`, as iOS `LiveStore.homeRail`): the core's title and tiles, empty = draw nothing. */
    var homeRail by mutableStateOf(LiveHomeRail(title = "", tiles = emptyList())); private set
    var hidden by mutableStateOf<List<LiveChannelCard>>(emptyList()); private set
    var hits by mutableStateOf(LiveSearchHits(emptyList(), emptyList(), emptyList())); private set
    var tracks by mutableStateOf<PlayerTracks?>(null); private set
    var available by mutableStateOf(false); private set
    var searchText by mutableStateOf(""); private set
    /** The core's tabs (`LiveTvVm.state().tabs`): the Live TV tab exists exactly when the core lists it (server has Live TV AND `liveAktiv`). */
    var tabs by mutableStateOf<List<AppTab>>(emptyList()); private set
    var handoff by mutableStateOf<LiveHandoffPart>(LiveHandoffPart.Unavailable); private set

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val channelsVm: LiveChannelsVm = vm.channels()
    private val guideVm: LiveGuideVm = vm.guide()
    private val player: PlayerVm = vm.player()
    private var tasks = emptyList<Job>()
    private val prefs = app.getSharedPreferences("swiftly-live", Context.MODE_PRIVATE)

    init {
        // The engine's events reach the live player's core model; the first frame ends the session's "waiting for the picture".
        // `player` is held by this object (strong), so no event is dropped (iOS lesson: a weak wrapper lost every event).
        host.sink = { event ->
            player.engineEvent(event)
            if (event is PlayerEngineEvent.FirstFrame) vm.sendSession(LiveSessionIntent.FirstFrame)
        }
        scope.launch {
            val on = runCatching { live.availability().enabled }.getOrDefault(false)
            available = on
            vm.sendTabs(AppTabsIntent.LiveAvailability(on))
            setEnabled(app.store.rememberValue("liveAktiv") != "0")
            refresh()
        }
    }

    /** The setting `liveAktiv` (default on): the core decides the tab from it and the server's Live TV. */
    fun setEnabled(on: Boolean) { runCatching { vm.sendTabs(AppTabsIntent.LiveEnabled(on)) }; refresh() }

    fun startObserving() {
        stopObserving()
        var seenGuide = guideVm.version(); var seenChannels = channelsVm.version()
        var seenSession = vm.sessionVersion(); var seenFacade = vm.version()
        tasks = listOf(
            scope.launch { while (true) { seenGuide = runCatching { guideVm.changed(seenGuide).version }.getOrNull() ?: return@launch; refresh() } },
            scope.launch { while (true) { seenChannels = runCatching { channelsVm.changed(seenChannels).version }.getOrNull() ?: return@launch; refresh() } },
            scope.launch { while (true) { seenSession = runCatching { vm.sessionChanged(seenSession).version }.getOrNull() ?: return@launch; refresh() } },
            scope.launch { while (true) { seenFacade = runCatching { vm.changed(seenFacade).version }.getOrNull() ?: return@launch; refresh() } },
        )
        refresh()
    }

    fun stopObserving() { tasks.forEach { it.cancel() }; tasks = emptyList() }

    /** Core reads can wait for a lock the guide holds while it loads; they never run on the main thread (that was an ANR). */
    private val io = Dispatchers.IO.limitedParallelism(1)
    private fun <T> onCore(block: () -> T) { scope.launch(io) { runCatching(block) } }

    private class Snapshot(
        val guideState: LiveGuideState, val body: LiveGuideBody, val window: LiveGuideWindowPart, val ruler: List<LiveRulerTick>,
        val days: List<LiveDayChip>, val groups: List<LiveChannelGroup>, val activeGroup: String, val listView: LiveListView,
        val channelRows: List<LiveChannelRow>, val guideRows: List<LiveGuideRow>, val busy: LiveBusy?, val phase: LivePhase,
        val waiting: Boolean, val notices: List<LiveNotice>, val onNow: List<LiveOnNowCard>, val last: LiveChannelCard?,
        val hidden: List<LiveChannelCard>, val hits: LiveSearchHits, val tracks: PlayerTracks?, val previous: LiveChannelCard?,
        val menu: List<LiveChannelCard>, val tabs: List<AppTab>, val handoff: LiveHandoffPart, val updated: String?,
        val dayTitle: String, val dayFootnote: String, val nowLabel: String, val page: LivePageState?, val homeRail: LiveHomeRail,
    )

    private var refreshing = false
    private var again = false

    fun refresh() {
        // One read at a time; a request that comes meanwhile runs once more afterwards.
        if (refreshing) { again = true; return }
        refreshing = true
        scope.launch(io) {
            do {
                again = false
                val snap = runCatching { read() }.onFailure { AppLog.writeOut("[Live] read failed: $it") }.getOrNull()
                if (snap != null) kotlinx.coroutines.withContext(Dispatchers.Main.immediate) { apply(snap) }
            } while (again)
            refreshing = false
        }
    }

    private fun read(): Snapshot {
        for (effect in channelsVm.takeEffects()) {
            when (effect) {
                is de.paulherter.swiftly.rustcore.LiveChannelsEffect.SaveLocalFavourites -> prefs.edit().putString("liveFavoritenLokal$key", effect.channelIds.joinToString("\n")).apply()
                is de.paulherter.swiftly.rustcore.LiveChannelsEffect.SaveHidden -> prefs.edit().putString("liveVersteckt$key", effect.channelIds.joinToString("\n")).apply()
                else -> {}
            }
        }
        val w = guideVm.window()
        val gs = guideVm.state().state
        val groups = channelsVm.groups()
        val active = channelsVm.activeGroup()
        val count = w.channels.takeIf { it > 0u } ?: groups.maxOfOrNull { it.count } ?: 0u
        val session = vm.session()
        return Snapshot(
            gs, guideVm.body(), w, guideVm.ruler(), guideVm.days(), groups, active, channelsVm.view(),
            if (count > 0u) channelsVm.rows(0u, count) else emptyList(), if (count > 0u) guideVm.rows(0u, count) else emptyList(),
            vm.state().busy, session.phase, session.waitingForPicture, session.notices, channelsVm.onNow(), channelsVm.lastChannel(),
            channelsVm.hiddenChannels(), channelsVm.search(), runCatching { player.tracks() }.getOrNull(), channelsVm.previousChannel(),
            channelsVm.miniList(active), vm.state().tabs.tabs, runCatching { vm.handoffState() }.getOrDefault(LiveHandoffPart.Unavailable),
            runCatching { channelsVm.updatedText() }.getOrNull(),
            runCatching { guideVm.daySheetTitle() }.getOrDefault(""), runCatching { guideVm.daySheetFootnote() }.getOrDefault(""),
            runCatching { guideVm.nowLabel() }.getOrDefault(""), runCatching { vm.page() }.getOrNull(),
            runCatching { channelsVm.homeRail() }.getOrDefault(LiveHomeRail(title = "", tiles = emptyList())),
        )
    }

    private fun apply(n: Snapshot) {
        guideState = n.guideState; body = n.body; window = n.window; ruler = n.ruler; days = n.days; groups = n.groups
        activeGroup = n.activeGroup; listView = n.listView; channelRows = n.channelRows; guideRows = n.guideRows; busy = n.busy
        if (n.phase != phase || n.waiting != waitingForPicture) AppLog.writeOut("[LiveTV] session phase=${n.phase::class.simpleName} waitingForPicture=${n.waiting}")
        phase = n.phase; waitingForPicture = n.waiting; notices = n.notices; onNow = n.onNow; lastChannel = n.last; hidden = n.hidden
        hits = n.hits; tracks = n.tracks; previousCard = n.previous; menu = n.menu; tabs = n.tabs; handoff = n.handoff; updatedText = n.updated
        daySheetTitle = n.dayTitle; daySheetFootnote = n.dayFootnote; nowLabel = n.nowLabel; page = n.page; homeRail = n.homeRail
    }

    /** The core's page state with its words (iOS `LivePageState`): the whole-page notices come from here. */
    var page by mutableStateOf<LivePageState?>(null); private set

    /** The page has no channel to show at all: the chips and the time rail have nothing to choose from (iOS `noChannelsToChoose`). */
    val noChannelsToChoose: Boolean get() = listView == LiveListView.NoChannels || listView == LiveListView.AllHidden

    /** The day sheet's title and footnote, as the core words them. */
    var daySheetTitle by mutableStateOf(""); private set
    var daySheetFootnote by mutableStateOf(""); private set
    /** The clock text of the now tag on the ruler ("14:32"), worded by the core. */
    var nowLabel by mutableStateOf(""); private set


    /** The core's "Aktualisiert vor …" while the list shows a stored copy (stale or offline); `null` otherwise. */
    var updatedText by mutableStateOf<String?>(null); private set
    var previousCard by mutableStateOf<LiveChannelCard?>(null); private set
    var menu by mutableStateOf<List<LiveChannelCard>>(emptyList()); private set

    // ---- intents ----------------------------------------------------------------------------------------------

    fun open() = onCore {
        channelsVm.send(LiveChannelsIntent.Open); guideVm.send(LiveGuideIntent.Open)
        channelsVm.send(LiveChannelsIntent.Visible(true)); guideVm.send(LiveGuideIntent.Visible(true))
        // The guide fetches the programmes of the rows it is told are in view (the first screens' worth here).
        guideVm.send(LiveGuideIntent.ScrollTo(0u, 40u))
        channelsVm.send(LiveChannelsIntent.Window(0u, 40u))
        refresh()
    }
    /** The Home shelf only needs the channel list (what airs now, the last channel), not the guide. */
    fun openChannels() = onCore { channelsVm.send(LiveChannelsIntent.Open); channelsVm.send(LiveChannelsIntent.Visible(true)); refresh() }
    fun close() = onCore { channelsVm.send(LiveChannelsIntent.Visible(false)); guideVm.send(LiveGuideIntent.Visible(false)) }
    /** The channel rows on screen: the core fetches now/next (and so the "Danach" line) for exactly these. */
    fun channelWindow(first: Int, count: Int) = onCore { channelsVm.send(LiveChannelsIntent.Window(first.toUInt(), count.toUInt())); refresh() }
    fun refreshAll() = onCore { guideVm.send(LiveGuideIntent.Refresh); channelsVm.send(LiveChannelsIntent.Refresh) }
    fun group(id: String) = onCore {
        channelsVm.send(LiveChannelsIntent.Group(id)); guideVm.send(LiveGuideIntent.Group(id))
        guideVm.send(LiveGuideIntent.ScrollTo(0u, 40u))
        // The list fetches now/next (the "Danach" line) only for the rows it is told are on screen.
        channelsVm.send(LiveChannelsIntent.Window(0u, 40u))
    }
    /** The ready lines of guide row `row` ("Danach 21:00 Tatort" etc.); `at` is null for "Jetzt", else the chosen time chip in UTC ms. */
    fun rowTexts(row: Int, at: Long?, answer: (de.paulherter.swiftly.rustcore.LiveRowTexts?) -> Unit) {
        scope.launch(io) { val t = runCatching { guideVm.rowTexts(row.toUInt(), at) }.getOrNull(); kotlinx.coroutines.withContext(Dispatchers.Main.immediate) { answer(t) } }
    }
    /** The ready lines of one channel's row at the chosen time `at` (UTC ms), from the core; `null` while the guide row is not there. */
    suspend fun rowTextsOf(channelId: String, at: Long?): de.paulherter.swiftly.rustcore.LiveRowTexts? {
        val index = guideRows.indexOfFirst { it.channelId == channelId }.takeIf { it >= 0 } ?: return null
        return kotlinx.coroutines.withContext(io) { runCatching { guideVm.rowTexts(index.toUInt(), at) }.getOrNull() }
    }
    /** The programme on air at `at` (UTC ms) on a channel, from the guide row the core serves. */
    fun airingAt(channelId: String, at: Long): de.paulherter.swiftly.rustcore.LiveGuideCell? =
        guideRows.firstOrNull { it.channelId == channelId }?.cells?.firstOrNull { it.kind !is de.paulherter.swiftly.rustcore.LiveCellKind.Gap && it.start <= at && at < it.end }
    fun day(chip: LiveDayChip) = onCore { guideVm.send(LiveGuideIntent.Day(chip.dayStartUtcMs)) }
    fun jumpToNow() = onCore { guideVm.send(LiveGuideIntent.JumpToNow) }
    fun search(text: String) {
        searchText = text
        onCore { channelsVm.send(LiveChannelsIntent.Search(text)); guideVm.send(LiveGuideIntent.Search(text)) }
    }
    fun toggleFavourite(id: String) = onCore { channelsVm.send(LiveChannelsIntent.ToggleFavourite(id)) }
    fun hide(id: String, hidden: Boolean = true) = onCore { channelsVm.send(LiveChannelsIntent.Hide(id, hidden)) }
    fun retry() = onCore { vm.sendSession(LiveSessionIntent.Retry) }
    fun stop() = onCore { vm.sendSession(LiveSessionIntent.Stop) }
    fun visible(on: Boolean) = onCore { vm.sendSession(LiveSessionIntent.Visible(on)) }
    fun background(on: Boolean) = onCore { vm.sendSession(LiveSessionIntent.Background(on)) }
    /** Swipe up = the next channel (the core's `ZapDown` goes to the higher number), swipe down = the previous. */
    fun zap(up: Boolean) = onCore { vm.sendSession(if (up) LiveSessionIntent.ZapUp else LiveSessionIntent.ZapDown) }
    fun select(channelId: String) = onCore { vm.select(channelId) }
    fun endOtherSession(id: String) = onCore { vm.endSession(id) }
    fun goPrevious() = onCore { channelsVm.send(LiveChannelsIntent.PreviousChannel) }
    fun previous(): LiveChannelCard? = previousCard
    fun changeTracks(audio: Long?, subtitle: Long?) = onCore { vm.changeTracks(audio, subtitle) }

    // ---- the player's menus (the core builds every level, `PlayerVm.menus`, `LiveTvVm.handoffMenuInput`) ----------------------

    fun menus(inputs: de.paulherter.swiftly.rustcore.PlayerMenusInputs): de.paulherter.swiftly.rustcore.PlayerMenus = player.menus(inputs)
    fun handoffInput(devices: List<de.paulherter.swiftly.rustcore.PlayerMenuHandoffDevice>) = vm.handoffMenuInput(devices)
    /** A press the box did not carry out itself: the core runs the player's intents, the rest comes back for the shell. */
    fun pressMenu(action: de.paulherter.swiftly.rustcore.PlayerMenuAction): de.paulherter.swiftly.rustcore.PlayerMenuAction? = player.pressMenu(action)
    /** "Übergeben an …": the core sets the state, asks the server and answers `Sent` or `Failed` (read `handoff`). */
    fun handOver(deviceId: String, name: String) {
        scope.launch(Dispatchers.IO) {
            runCatching { vm.handOver(app.rk.takeoverCalls(), deviceId, name) }.onFailure { AppLog.writeOut("[Live] hand-over failed: $it") }
            refresh()
        }
    }
    fun dismissHandoff() = onCore { vm.dismissHandoff(); refresh() }

    // ---- reads ------------------------------------------------------------------------------------------------

    /** A tap on a cell: the core says what it does; answered on the main thread. */
    fun activate(row: Int, cell: Int, answer: (LiveActivation) -> Unit) {
        scope.launch(io) { val a = runCatching { guideVm.activate(row.toUInt(), cell.toUInt()) }.getOrNull(); if (a != null) kotlinx.coroutines.withContext(Dispatchers.Main.immediate) { answer(a) } }
    }
    fun detail(row: Int, cell: Int, answer: (LiveCellDetail?) -> Unit) {
        scope.launch(io) { val d = runCatching { guideVm.cellDetail(row.toUInt(), cell.toUInt()) }.getOrNull(); kotlinx.coroutines.withContext(Dispatchers.Main.immediate) { answer(d) } }
    }
    fun listFailureText(failure: LiveFailure): String = live.failureText(failure)
    fun failureText(failure: LiveTuneFailure): LiveTuneFailureText = vm.tuneFailureText(failure)
    /** The detail of what airs now on a channel (genre, text), from the guide row the core serves for it. */
    fun nowDetail(channelId: String, answer: (LiveCellDetail?) -> Unit) {
        val r = guideRows.indexOfFirst { it.channelId == channelId }.takeIf { it >= 0 } ?: return answer(null)
        val c = guideRows[r].cells.indexOfFirst { it.airing }.takeIf { it >= 0 } ?: return answer(null)
        detail(r, c, answer)
    }
    fun menuChannels(): List<LiveChannelCard> = menu
    fun row(channelId: String): LiveChannelRow? = channelRows.firstOrNull { it.channel.id == channelId }

    /** The channel the session is on or opening, if any. */
    val tunedId: String? get() = when (val p = phase) {
        is LivePhase.Selecting -> p.channelId
        is LivePhase.Opening -> p.channelId
        is LivePhase.Playing -> p.channelId
        is LivePhase.Retuning -> p.channelId
        is LivePhase.Failed -> p.channelId
        else -> null
    }
    val isOpen: Boolean get() = phase !is LivePhase.Idle && phase !is LivePhase.Closing

    /** The picture: the engine draws into a Media3 `SurfaceView` inside this frame. */
    fun attach(frame: FrameLayout) { engine.attach(frame) }
    fun detach() { engine.detach() }

    companion object {
        @Volatile private var stores = HashMap<String, LiveStore>()

        /** The store of the signed-in account, or `null` when the core cannot serve this session. */
        @Synchronized fun shared(app: SwiftlyApplication): LiveStore? {
            val key = app.accountId()
            stores[key]?.let { return it }
            val made = runCatching { make(app, key) }.onFailure { AppLog.writeOut("[Live] store failed: $it") }.getOrNull() ?: return null
            stores[key] = made
            return made
        }

        private fun make(app: SwiftlyApplication, key: String): LiveStore {
            val live = app.rk.liveTv()
            val prefs = app.getSharedPreferences("swiftly-live", Context.MODE_PRIVATE)
            fun list(name: String) = prefs.getString(name + key, "").orEmpty().split("\n").filter { it.isNotEmpty() }
            val engine = PlayerEngine(app, false)
            val host = Media3EngineHost(engine)
            val vm = live.liveTvVm(
                host,
                PlayerPrefs(backSeconds = 10, forwardSeconds = 10, autoSkip = false, nextAutomatic = false,
                    networkFavorable = false, directPlay = true, bitrateLimit = 0, convertAllowed = true),
                UUID.randomUUID().toString(),
                AppTabInputs(liveAvailable = false, liveEnabled = true, wide = false, watchlist = true, downloadsOn = false,
                    hidden = emptyList(), activeDownloads = 0u),
                list("liveFavoritenLokal"), list("liveVersteckt"),
            )
            return LiveStore(app, live, vm, engine, host, key)
        }
    }
}
