package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.rustcore.IssuePill
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.RequestPill
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrAdminScreen
import de.paulherter.swiftly.rustcore.SeerrAdminScreenInterface
import de.paulherter.swiftly.rustcore.SeerrIssueDetail
import de.paulherter.swiftly.rustcore.SeerrIssuesInfo
import de.paulherter.swiftly.rustcore.SeerrRequestDetail
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.rustcore.SeerrRequestsInfo
import de.paulherter.swiftly.rustcore.ServerAdminAsk
import de.paulherter.swiftly.rustcore.ServerAdminIntent
import de.paulherter.swiftly.rustcore.ServerAdminPart
import de.paulherter.swiftly.rustcore.ServerAdminVm
import de.paulherter.swiftly.rustcore.ServerLogsIntent
import de.paulherter.swiftly.rustcore.ServerLogsPart
import de.paulherter.swiftly.rustcore.ServerLogsVm
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * **State holders of the admin sections** (Anfragen queue, Meldungen, Server) for phone and TV alike: they only hold what
 * the core answered (`SeerrAdminScreen`, `ServerAdminVm`, `ServerLogsVm`); the phone and TV UIs draw it. Mirrors
 * `SeerrAdminFlow` / `ServerAdminModel` / `ServerLogsModel` (Sources/Shared).
 */
private suspend fun <T> io(block: suspend () -> T): T? = withContext(Dispatchers.IO) {
    try { block() } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
}

private suspend fun adminScreen(app: SwiftlyApplication): SeerrAdminScreen = SeerrAdminScreen(app.seerr.ready().hub())

/**
 * A page painted from the last visit stands while its live read is on its way; the core's own lists are still empty then.
 * Such an unread list never replaces one that is already shown ("Keine Meldungen" beside "Meldungen 1").
 */
internal fun unreadList(load: ListLoad, rows: Int): Boolean = (load == ListLoad.IDLE || load == ListLoad.LOADING) && rows == 0

/** What the page shows after the core answered [next] while [shown] is on screen. */
internal fun shownQueue(shown: SeerrRequestsInfo?, next: SeerrRequestsInfo): SeerrRequestsInfo =
    if (shown != null && unreadList(next.load, next.rows.size)) shown else next

/** The same for the problems. */
internal fun shownIssues(shown: SeerrIssuesInfo?, next: SeerrIssuesInfo): SeerrIssuesInfo =
    if (shown != null && unreadList(next.load, next.rows.size)) shown else next

/** The Seerr queue of a manager: approve, decline, retry. */
class AdminQueueModel(private val app: SwiftlyApplication, private val scope: CoroutineScope) {
    var info by mutableStateOf<SeerrRequestsInfo?>(null)
    /** The first live read came back, with an answer or without: only then an empty page may say so. */
    var settled by mutableStateOf(false)
        private set
    /** The admin screen's own tabs ("Anfragen", "Probleme", each with its count), for the page opened from Start (iOS `flow.tabs`). */
    var tabs by mutableStateOf<List<de.paulherter.swiftly.rustcore.SeerrTabInfo>>(emptyList())
    private var screen: SeerrAdminScreen? = null

    private suspend fun screen(): SeerrAdminScreen? = screen ?: io { adminScreen(app) }?.also { screen = it }

    /** The queue of the last visit first (the core's stash, no call), then one live read of counts, queue and problems side by side. */
    fun load(): Job = scope.launch {
        val s = screen()
        if (s != null) {
            if (info == null) io { s.restoreAll() }?.queue?.let { if (info == null) info = it }
            val loaded = io { s.loadAll() }
            if (loaded != null) tabs = loaded
            if (loaded != null) info = shownQueue(info, s.requests())
        }
        settled = true
    }
    fun pill(p: RequestPill) { scope.launch { screen()?.let { s -> io { s.selectPill(p) } }?.let { info = shownQueue(info, it) } } }

    private fun act(id: Long, call: suspend (SeerrAdminScreen) -> SeerrRequestsInfo) {
        scope.launch {
            val s = screen() ?: return@launch
            // The row reads the core's "Wird freigegeben…" while the server answers.
            val running = scope.launch { delay(60); info = shownQueue(info, s.requests()) }
            info = shownQueue(info, io { call(s) } ?: s.requests())
            running.cancel()
        }
    }
    fun approve(id: Long) = act(id) { it.approve(id) }
    fun decline(id: Long) = act(id) { it.decline(id) }
    fun retry(id: Long) = act(id) { it.retry(id) }
}

/**
 * **One request opened** (iPhone `RequestDetailView` + `SeerrAdminFlow.detail`): the core's card (row on top, label/value rows) and the
 * verbs it allows this account. A verb runs on the core's admin screen, reads the card again and bumps [RequestsChanged], so the
 * list that opened this reads again when it is back on screen. The card says at once what is on its way, as the row in the queue
 * does (F-441), and a second press meanwhile does nothing.
 */
class RequestDetailModel internal constructor(private val scope: CoroutineScope, private val id: Long, private val open: suspend () -> SeerrAdminScreenInterface?) {
    constructor(app: SwiftlyApplication, scope: CoroutineScope, id: Long) : this(scope, id, { io { adminScreen(app) } })

    var detail by mutableStateOf<SeerrRequestDetail?>(null)
    var settled by mutableStateOf(false)
    private var screen: SeerrAdminScreenInterface? = null

    private suspend fun screen(): SeerrAdminScreenInterface? = screen ?: open()?.also { screen = it }

    /** Asked again after "Erneut versuchen" the page waits with its ring once more; one that shows a request keeps it. */
    fun load() {
        settled = false
        scope.launch { val s = screen(); detail = s?.let { io { it.requestDetail(id) } }; settled = true }
    }

    /** [leave]: the request is gone afterwards, so there is no card to read again and the page goes back at once. */
    private fun act(working: String, leave: (() -> Unit)? = null, call: suspend (SeerrAdminScreenInterface) -> SeerrRequestsInfo) {
        val before = detail?.takeIf { it.row.work != RowWork.WORKING } ?: return
        detail = before.copy(row = before.row.working(working))
        scope.launch {
            val s = screen()
            if (s == null) { detail = before; return@launch }
            io { call(s) }
            if (leave == null) detail = io { s.requestDetail(id) } ?: before
            RequestsChanged.version.intValue++
            leave?.invoke()
        }
    }
    fun approve() = act(translated("Wird freigegeben…")) { it.approve(id) }
    fun decline() = act(translated("Wird abgelehnt…")) { it.decline(id) }
    fun retry() = act(translated("Wird neu gestartet…")) { it.retry(id) }
    fun withdraw(then: () -> Unit) = act(translated("Wird zurückgezogen…"), then) { it.withdraw(id) }
}

/** The row while a verb is on its way, with the words that say which one. */
internal fun SeerrRequestRow.working(text: String): SeerrRequestRow = copy(work = RowWork.WORKING, workText = text)

/** "Meine Anfragen" while the request [id] is being withdrawn; `null` when that is on its way already. */
internal fun withdrawing(shown: SeerrRequestsInfo, id: Long, text: String): SeerrRequestsInfo? =
    if (shown.rows.none { it.id == id && it.work != RowWork.WORKING }) null
    else shown.copy(rows = shown.rows.map { if (it.id == id) it.working(text) else it })

/** A verb on a request changed what the lists show: "Meine Anfragen" and the queue read again when this moves. */
object RequestsChanged { val version = mutableIntStateOf(0) }

/** The reason a season of a Seerr title page may be approved/declined here: the core's rule (`SeasonAdmin` on Apple). */
object SeasonAdmin {
    fun waitingRequest(app: SwiftlyApplication, waiting: Long?): Long? = if (app.seerr.hub().info().canManageRequests) waiting else null

    /** Approves or declines, off the main thread; the caller reads the page again afterwards. */
    suspend fun decide(app: SwiftlyApplication, request: Long, approve: Boolean) {
        io { val s = adminScreen(app); if (approve) s.approve(request) else s.decline(request) }
    }
}

/** The issue list and the open thread. */
class AdminIssuesModel(private val app: SwiftlyApplication, private val scope: CoroutineScope) {
    var info by mutableStateOf<SeerrIssuesInfo?>(null)
    /** The first live read came back, with an answer or without: only then an empty page may say so. */
    var settled by mutableStateOf(false)
        private set
    var detail by mutableStateOf<SeerrIssueDetail?>(null)
    private var screen: SeerrAdminScreen? = null

    private suspend fun screen(): SeerrAdminScreen? = screen ?: io { adminScreen(app) }?.also { screen = it }

    /** The problems of the last visit first (the core's stash, no call), then one live read of counts, queue and problems side by side. */
    fun load(): Job = scope.launch {
        val s = screen()
        if (s != null) {
            if (info == null) io { s.restoreAll() }?.issues?.let { if (info == null) info = it }
            val tabs = io { s.loadAll() }
            if (tabs != null) info = shownIssues(info, s.issues())
        }
        settled = true
    }
    fun pill(p: IssuePill) { scope.launch { screen()?.let { s -> io { s.selectIssuePill(p) } }?.let { info = shownIssues(info, it) } } }
    /** One report was asked for and the answer came back, with a thread or without. */
    var opened by mutableStateOf(false)
        private set
    /** The report that was opened, from the press on: the TV's page waits for its answer with it. */
    var openId by mutableStateOf<Long?>(null)
        private set
    fun open(id: Long) {
        openId = id; opened = false
        scope.launch {
            val next = screen()?.let { s -> io { s.openIssue(id) } }
            // Closed again, or another one opened, while the answer was on its way.
            if (openId == id) { detail = next; opened = true }
        }
    }
    fun close() { openId = null; scope.launch { screen()?.closeIssue(); detail = null; load() } }
    private var sending = false
    /** Sends a reply; [sent] runs only when it went through, so the field keeps a text that did not. A second press does not send it twice. */
    fun reply(text: String, sent: () -> Unit) {
        if (text.isBlank() || sending) return
        sending = true
        scope.launch {
            try {
                val next = screen()?.let { s -> io { s.reply(text) } }
                detail = next ?: detail
                if (next != null && next.error == null) sent()
                RequestsChanged.version.intValue++
            } finally { sending = false }
        }
    }
    fun resolve() { scope.launch { detail = screen()?.let { s -> io { s.resolveIssue() } } ?: detail; RequestsChanged.version.intValue++ } }
    fun reopen() { scope.launch { detail = screen()?.let { s -> io { s.reopenIssue() } } ?: detail; RequestsChanged.version.intValue++ } }
}

/** The server page and its logs. `start` when the page is on screen, `stop` when it leaves. */
class ServerAdminModel(private val app: SwiftlyApplication, private val scope: CoroutineScope) {
    var part by mutableStateOf<ServerAdminPart?>(null)
    var logs by mutableStateOf<ServerLogsPart?>(null)
    var logsOpen by mutableStateOf(false)
    var message by mutableStateOf("")
    private var vm: ServerAdminVm? = null
    private var logsVm: ServerLogsVm? = null
    private var job: Job? = null

    val ask: ServerAdminAsk get() = (part?.state as? de.paulherter.swiftly.rustcore.ServerAdminState.Ready)?.page?.ask ?: ServerAdminAsk.Nothing

    fun start() {
        job = scope.launch(Dispatchers.IO) {
            val account = app.rk.account() ?: return@launch
            val v = try { app.rk.core().serverAdminVm(account, Texts.language) } catch (e: CancellationException) { throw e } catch (_: Exception) { return@launch }
            vm = v
            v.send(ServerAdminIntent.Start)
            var p = v.part(); part = p
            var seen = p.version
            while (true) {
                runCatching { v.changed(seen) }.getOrNull() ?: break
                p = v.part(); part = p; seen = p.version
            }
        }
    }

    fun stop() { job?.cancel(); scope.launch(Dispatchers.IO) { runCatching { vm?.send(ServerAdminIntent.Stop) } } }

    fun send(intent: ServerAdminIntent) { scope.launch(Dispatchers.IO) { vm?.send(intent) } }

    /** The core's question: the stream message starts with the core's default. */
    fun confirm(withMessage: Boolean) { send(ServerAdminIntent.Confirm(if (withMessage) message else null)); message = "" }
    fun cancel() { send(ServerAdminIntent.Cancel); message = "" }

    fun openLogs() {
        logsOpen = true
        scope.launch(Dispatchers.IO) {
            val account = app.rk.account() ?: return@launch
            val v = try { app.rk.core().serverLogsVm(account, Texts.language) } catch (e: CancellationException) { throw e } catch (_: Exception) { return@launch }
            logsVm = v
            v.send(ServerLogsIntent.Load)
            var p = v.part(); logs = p
            var seen = p.version
            while (true) {
                runCatching { v.changed(seen) }.getOrNull() ?: break
                p = v.part(); logs = p; seen = p.version
            }
        }
    }
    fun openLog(name: String) { scope.launch(Dispatchers.IO) { logsVm?.send(ServerLogsIntent.Open(name)) } }
    /** Back inside the logs: one level up, then out. Returns false when the logs were not open. */
    fun logsBack(): Boolean {
        val inText = logs?.state is de.paulherter.swiftly.rustcore.ServerLogsState.Text
        return when (logsBackStep(logsOpen, inText)) {
            LogsBack.NONE -> false
            LogsBack.TO_LIST -> { scope.launch(Dispatchers.IO) { logsVm?.send(ServerLogsIntent.Back) }; true }
            LogsBack.CLOSE -> { logsOpen = false; logs = null; logsVm = null; true }
        }
    }
}

/** What one Back press does inside the Server section. */
enum class LogsBack { NONE, TO_LIST, CLOSE }

/** The levels of the Server section: the page, the log files, one log's text. Pure, so the order is tested. */
fun logsBackStep(logsOpen: Boolean, inText: Boolean): LogsBack = when {
    !logsOpen -> LogsBack.NONE
    inText -> LogsBack.TO_LIST
    else -> LogsBack.CLOSE
}
