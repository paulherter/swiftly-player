package de.paulherter.swiftly.tv

import androidx.compose.ui.unit.sp
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import de.paulherter.swiftly.AdminIssuesModel
import de.paulherter.swiftly.AdminQueueModel
import de.paulherter.swiftly.RequestsChanged
import de.paulherter.swiftly.ServerAdminModel
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.adminWords
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.SeerrIssueDetail
import de.paulherter.swiftly.rustcore.ServerActionKind
import de.paulherter.swiftly.rustcore.ServerAdminAsk
import de.paulherter.swiftly.rustcore.ServerAdminIntent
import de.paulherter.swiftly.rustcore.ServerAdminPage
import de.paulherter.swiftly.rustcore.ServerAdminState
import de.paulherter.swiftly.rustcore.ServerLogsState
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.launch

// The admin sections of the hub on TV (tvOS `TVAdminQueue`, `TVManagementAdmin.swift`): every row is a focus target for the D-pad; Back
// leaves a sub-view (thread, log, question) first, then the hub. State: ManagementAdminModels.kt (shared with the phone).

private val gaps = SwiftlyTokens.TV.Spacing

/** Section "Anfragen" for a manager: the queue. A row opens the request card, where the verbs live. */
@Composable
internal fun TvAdminQueueContent(app: SwiftlyApplication, hub: TvHubFocus) {
    val run = rememberCoroutineScope()
    val model = remember { AdminQueueModel(app, run) }
    LaunchedEffect(RequestsChanged.version.intValue) { model.load() }
    val i = model.info
    TvArrives(model.settled || i != null) {
        when {
            i != null && (i.load == ListLoad.CONTENT || i.rows.isNotEmpty()) -> TvRequestList(i, withAsker = true, hub) { model.pill(it) }
            !model.settled -> {}
            i?.load == ListLoad.OFFLINE || i?.load == ListLoad.FAILED -> TvSeerrAway(app, hub.takesFirst) { model.load() }
            else -> TvEmpty(translated("Nichts zu verwalten"), translated("Hier erscheint, worüber du bei Seerr entscheidest."), Glyph.Tray)
        }
    }
}

// ------------------------------------------------------------------ Meldungen

@Composable
internal fun TvAdminIssuesContent(app: SwiftlyApplication, takesFirst: Boolean) {
    val run = rememberCoroutineScope()
    val model = remember { AdminIssuesModel(app, run) }
    LaunchedEffect(Unit) { model.load() }
    val d = model.detail
    val waiting = model.openId
    BackHandler(enabled = d != null || waiting != null) { model.close() }
    // Closing the thread puts the focus back on the row it was opened from, or on the one that moved up when that row left the list.
    var opened by remember { mutableStateOf<Long?>(null) }
    var openedAt by remember { mutableStateOf(0) }
    val back = issueRowToReturn(model.info?.rows.orEmpty().map { it.id }, opened, openedAt)
    val returnFocus = remember { FocusRequester() }
    val onList = d == null && waiting == null
    TvFocusOn(onList to back, returnFocus, on = onList && opened != null)
    if (d != null) { key(d.row.id) { TvIssueThread(d, model) }; return }
    if (waiting != null) {
        if (!model.opened) TvAnswerWait { model.close() }
        else TvEmpty(translated("Seerr antwortet gerade nicht"), translated("Diese Meldung lässt sich gerade nicht lesen."), Glyph.WlanDisruption,
                     button = translated("Erneut versuchen") to { model.open(waiting) }, buttonModifier = Modifier.focusRequester(firstFocus()),
                     quietButton = translated("Zurück") to { model.close() }, symbolQuiet = true)
        return
    }
    val i = model.info
    TvArrives(model.settled || i != null) {
        when {
            i != null && (i.load == ListLoad.CONTENT || i.rows.isNotEmpty()) -> {
                val first = firstFocus(ready = takesFirst)
                TvHubList {
                    TvHubPills {
                        i.pills.forEachIndexed { n, p ->
                            val start = if (n > 0) Modifier else if (back != null) Modifier.focusRequester(first) else Modifier.focusRequester(first).focusRequester(returnFocus)
                            TvHubPill(p.title + " " + p.count, start, selected = p.selected, small = true) { opened = null; model.pill(p.pill) }
                        }
                    }
                    if (i.rows.isEmpty()) NoReports()
                    i.rows.forEachIndexed { at, r ->
                        key(r.id) {
                            TvPosterRow(r.title, r.poster, listOfNotNull(r.kindWord, r.place, r.timeText).joinToString(" · "),
                                        listOfNotNull(r.statusWord, r.reporter).joinToString(" · "), if (r.isOpen) Theme.warning else Theme.fontVeryQuiet,
                                        (if (r.id == back) Modifier.focusRequester(returnFocus) else Modifier).onFocusChanged {
                                            // Whoever moved on from the row is not pulled back when the list reloads later.
                                            if (it.hasFocus && opened != null) {
                                                if (r.id == back) { opened = r.id; openedAt = at } else if (i.rows.any { row -> row.id == opened }) opened = null
                                            }
                                        },
                                    gap = tvDp(gaps.titleGap), lines = tvDp(gaps.guideCellGap)) { opened = r.id; openedAt = at; model.open(r.id) }
                        }
                    }
                }
            }
            !model.settled -> {}
            i?.load == ListLoad.OFFLINE || i?.load == ListLoad.FAILED -> TvSeerrAway(app, takesFirst) { model.load() }
            else -> NoReports(Glyph.Tray)
        }
    }
}

/** The report the focus returns to (tvOS `rowToReturn`): the one that was [opened], else the one now at its place [at] or the last; null without rows. */
internal fun issueRowToReturn(rows: List<Long>, opened: Long?, at: Int): Long? = when {
    opened == null || rows.isEmpty() -> null
    opened in rows -> opened
    else -> rows[at.coerceIn(0, rows.lastIndex)]
}

@Composable
private fun NoReports(glyph: Glyph = Glyph.CheckmarkCircle) = TvEmpty(translated("Keine Meldungen"), translated("Was beim Schauen nicht stimmt, steht hier."), glyph)

/** One report: what and where, then the verbs (the remote lands on them), the reply, and the thread below. */
@Composable
private fun TvIssueThread(d: SeerrIssueDetail, model: AdminIssuesModel) {
    val run = rememberCoroutineScope()
    val list = rememberScrollState()
    val verb = remember { FocusRequester() }
    // "Erledigt" and "Wieder öffnen" take turns: the focus follows to the one that is there now.
    TvFocusOn(d.canResolve to d.canReopen, verb)
    val toTop: (Boolean) -> Unit = { if (it) run.launch { withFrameNanos { }; list.animateScrollTo(0) } }
    TvHubList(list) {
        Text(d.row.title, style = TvTheme.rail, color = Theme.fontText, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(listOfNotNull(d.row.kindWord, d.row.place, d.row.timeText).joinToString(" · "), style = TvTheme.body, color = Theme.fontQuiet)
        Text(listOfNotNull(d.row.statusWord, d.row.reporter).joinToString(" · "), style = TvTheme.body, color = if (d.row.isOpen) Theme.warning else Theme.fontVeryQuiet)
        Row(Modifier.padding(vertical = tvDp(gaps.sm)), horizontalArrangement = Arrangement.spacedBy(tvDp(gaps.railTitle))) {
            val change = d.canResolve || d.canReopen
            if (d.canResolve) TvHubPill(adminWords().resolve, Modifier.focusRequester(verb), focusChanged = toTop) { model.resolve() }
            else if (d.canReopen) TvHubPill(adminWords().reopen, Modifier.focusRequester(verb), focusChanged = toTop) { model.reopen() }
            TvHubPill(adminWords().back, if (change) Modifier else Modifier.focusRequester(verb), focusChanged = toTop) { model.close() }
        }
        d.error?.let { Text(it, style = TvTheme.small, color = Theme.error) }
        // The system keyboard opens on the field, "Senden" appears once there is text.
        if (d.canReply) {
            var reply by remember { mutableStateOf("") }
            val send = { val written = reply; model.reply(written.trim()) { if (reply == written) reply = "" } }
            Row(Modifier.padding(bottom = tvDp(gaps.xs)), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(gaps.railTitle))) {
                TvField(reply, { reply = it }, translated("Antwort schreiben …"), Modifier.width(620.dp), imeAction = ImeAction.Send, keyboardAction = send)
                if (reply.isNotBlank()) TvHubPill(translated("Senden"), perform = send)
            }
        }
        d.messages.forEach { m ->
            Column(Modifier.padding(vertical = tvDp(gaps.xs)), verticalArrangement = Arrangement.spacedBy(tvDp(gaps.xs))) {
                Text(listOfNotNull(m.author, m.whenText).joinToString(" · "), style = TvTheme.small, color = Theme.fontVeryQuiet)
                Text(m.text, style = TvTheme.body, color = Theme.fontText)
            }
        }
    }
}

// ------------------------------------------------------------------ Server

@Composable
internal fun TvServerAdminContent(app: SwiftlyApplication, takesFirst: Boolean) {
    val run = rememberCoroutineScope()
    val model = remember { ServerAdminModel(app, run) }
    DisposableEffect(Unit) { model.start(); onDispose { model.stop() } }
    BackHandler(enabled = model.logsOpen) { model.logsBack() }
    // The page takes the focus when it is the only section, and when the button that was pressed is gone with its page (retry, logs).
    var claims by remember { mutableStateOf(takesFirst) }
    var fromLogs by remember { mutableStateOf(false) }
    if (model.logsOpen) { TvLogs(model); return }
    TvArrives(model.part?.state.let { it != null && it != ServerAdminState.Loading }) {
        when (val s = model.part?.state) {
            null, ServerAdminState.Loading -> {}
            is ServerAdminState.Failed -> TvHint(s.hint) {
                val first = firstFocus(ready = claims)
                TvHubPill(adminWords().retry, Modifier.focusRequester(first)) { claims = true; model.send(ServerAdminIntent.Retry) }
            }
            is ServerAdminState.NotAllowed -> TvHint(s.hint)
            is ServerAdminState.Ready -> TvServerBody(s.page, model, claims, fromLogs) { claims = true; fromLogs = true; model.openLogs() }
        }
    }
    TvAskDialog(model)
}

/** The core's sentence in the middle, when a page has nothing else to show. */
@Composable
private fun TvHint(text: String, button: @Composable () -> Unit = {}) {
    Column(Modifier.fillMaxWidth().padding(horizontal = TvTheme.edgePage).padding(top = 60.dp), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy(tvDp(gaps.md))) {
        Text(text, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center)
        button()
    }
}

@Composable
private fun TvServerBody(p: ServerAdminPage, model: ServerAdminModel, claims: Boolean, fromLogs: Boolean, openLogs: () -> Unit) {
    val run = rememberCoroutineScope()
    val list = rememberScrollState()
    val first = firstFocus(ready = claims)
    val start = if (fromLogs) p.actions.indexOfFirst { it.kind == ServerActionKind.LOGS }.coerceAtLeast(0) else 0
    TvHubList(list) {
        Text(buildAnnotatedString {
            append(p.name)
            if (p.version.isNotEmpty()) withStyle(SpanStyle(color = Theme.fontVeryQuiet)) { append("  " + p.version) }
        }, style = TvTheme.rail, color = Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(p.counts.joinToString("   ") { it.text + " " + it.label }, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
        // Actions first: the D-pad lands on them, the long lists follow below.
        Column(Modifier.padding(top = tvDp(gaps.sm)), verticalArrangement = Arrangement.spacedBy(tvDp(gaps.xs))) {
            p.actions.forEachIndexed { n, a ->
                TvHubEntry(a.title, a.under, chevron = a.kind == ServerActionKind.LOGS, modifier = if (n == start) Modifier.focusRequester(first) else Modifier,
                           focusChanged = { if (it && n == 0) run.launch { withFrameNanos { }; list.animateScrollTo(0) } }) {
                    when (a.kind) {
                        ServerActionKind.SCAN_LIBRARIES -> model.send(ServerAdminIntent.Scan)
                        ServerActionKind.RESTART -> model.send(ServerAdminIntent.AskRestart)
                        ServerActionKind.LOGS -> openLogs()
                    }
                }
            }
        }
        p.load?.let { l ->
            TvHubGroup(p.loadTitle)
            listOfNotNull(l.cpu, l.memory).forEach { TvHubLine(it.label, it.text) }
            l.diskIo?.let { TvHubLine(it.label, it.text) }
            p.disks.forEach { TvHubLine(it.title, it.freeText) }
        }
        if (p.tasks.isNotEmpty()) {
            TvHubGroup(p.tasksTitle)
            p.tasks.forEach { t -> key(t.id) { TvHubEntry(t.name, t.progressText) { model.send(ServerAdminIntent.AskStopTask(t.id)) } } }
        }
        TvHubGroup(p.streamsTitle)
        if (p.streams.isEmpty()) Text(p.streamsEmpty, style = TvTheme.body, color = Theme.fontVeryQuiet)
        p.streams.forEach { s ->
            key(s.sessionId) {
                TvHubEntry(listOfNotNull(s.title, s.addition).joinToString(" · "), s.userName + " · " + s.timeLine) { model.send(ServerAdminIntent.AskStopStream(s.sessionId)) }
            }
        }
        p.notice?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(top = tvDp(gaps.sm))) }
    }
}

@Composable
private fun TvHubGroup(title: String) = Text(title, style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(top = tvDp(gaps.md)))

@Composable
private fun TvHubLine(label: String, value: String) = Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    Text(label, style = TvTheme.body, color = Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
    Text(value, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 1)
}

/** A row of the server page (tvOS `TVServerEntry`): the name, a quiet line under it, a chevron when it opens a page. */
@Composable
private fun TvHubEntry(title: String, under: String?, chevron: Boolean = false, modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    TvHubRow(modifier, focusChanged, perform) { focus ->
        Row(Modifier.fillMaxWidth().padding(horizontal = tvDp(gaps.md), vertical = tvDp(gaps.sm)), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(tvDp(gaps.railTitle))) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(gaps.xs))) {
                Text(title, style = TvTheme.body, color = tvRowInk(focus, Theme.fontText), maxLines = 1, overflow = TextOverflow.Ellipsis)
                under?.let { Text(it, style = TvTheme.small, color = if (focus) tvRowQuiet(true) else Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
            if (chevron) Symbol(Glyph.AngleRight, tvDp(SwiftlyTokens.TV.Metrics.capFont), color = tvRowQuiet(focus), strength = Strength.Semibold)
        }
    }
}

// ------------------------------------------------------------------ log files

/** The server's log files: the list, then one file at its end. Back returns from a file to the list, then to the server page. */
@Composable
private fun TvLogs(model: ServerAdminModel) {
    var read by remember { mutableStateOf<String?>(null) }
    when (val s = model.logs?.state) {
        null, ServerLogsState.Loading -> {}
        is ServerLogsState.Files -> {
            val first = firstFocus()
            val start = s.rows.indexOfFirst { it.name == read }.coerceAtLeast(0)
            TvHubList {
                s.rows.forEachIndexed { n, r ->
                    TvHubEntry(r.name, listOfNotNull(r.day, r.sizeText).joinToString(" · "), chevron = true,
                               modifier = if (n == start) Modifier.focusRequester(first) else Modifier) { read = r.name; model.openLog(r.name) }
                }
            }
        }
        is ServerLogsState.Empty -> TvHint(s.hint)
        is ServerLogsState.Failed -> TvHint(s.hint)
        is ServerLogsState.Text -> {
            val list = rememberScrollState()
            val end = remember { FocusRequester() }
            LaunchedEffect(s.name) {
                repeat(2) { withFrameNanos { } }
                list.scrollTo(list.maxValue)
                runCatching { end.requestFocus() }
            }
            TvHubList(list, reads = true) {
                Text(s.name, style = TvTheme.rail, color = Theme.fontText)
                Text(s.text.takeLast(6000), style = TvTheme.small.copy(fontSize = tvDp(SwiftlyTokens.TV.Metrics.groupFont).value.sp, fontFamily = FontFamily.Monospace), color = Theme.fontQuiet)
                // Holds the focus at the end of the text, so the D-pad scrolls it.
                Box(Modifier.fillMaxWidth().height(1.dp).focusRequester(end).focusable())
            }
        }
    }
}

// ------------------------------------------------------------------ the question

/** The core's question over the page: a window of its own, only while the core asks; Back cancels. */
@Composable
private fun TvAskDialog(model: ServerAdminModel) {
    val ask = model.ask
    if (ask is ServerAdminAsk.Nothing) return
    val (title, note, action) = when (ask) {
        is ServerAdminAsk.Restart -> Triple(ask.title, ask.note, ask.action)
        is ServerAdminAsk.StopTask -> Triple(ask.title, null, ask.action)
        is ServerAdminAsk.StopStream -> Triple(ask.title, ask.line, ask.action)
        else -> Triple("", null, "")
    }
    val stream = ask as? ServerAdminAsk.StopStream
    // The message starts with the core's sentence and can be emptied.
    LaunchedEffect(stream?.sessionId) { stream?.let { model.message = it.message } }
    Dialog(onDismissRequest = { model.cancel() }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        val first = firstFocus()
        Box(Modifier.fillMaxSize().background(Theme.reason.copy(alpha = 0.92f)), contentAlignment = Alignment.Center) {
            Column(Modifier.widthIn(max = 550.dp).fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerCard)).background(Theme.area).padding(tvDp(gaps.xl)),
                   verticalArrangement = Arrangement.spacedBy(tvDp(gaps.sm))) {
                Text(title, style = TvTheme.rail, color = Theme.fontText)
                note?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
                stream?.let {
                    Text(it.messageLabel, style = TvTheme.small, color = Theme.fontVeryQuiet)
                    TvField(model.message, { text -> model.message = text }, "", Modifier.fillMaxWidth())
                }
                Row(horizontalArrangement = Arrangement.spacedBy(tvDp(gaps.railTitle))) {
                    // The cancel button takes the first focus: a stray OK never restarts the server.
                    TvHubPill(adminWords().cancel, Modifier.focusRequester(first)) { model.cancel() }
                    TvHubPill(action) { model.confirm(stream != null) }
                }
            }
        }
    }
}
