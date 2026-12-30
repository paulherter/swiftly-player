package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import de.paulherter.swiftly.rustcore.SeerrIssueDetail
import de.paulherter.swiftly.rustcore.SeerrIssueMessage
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.SecondaryButton
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrIssueRow
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.rustcore.ServerAdminAsk
import de.paulherter.swiftly.rustcore.ServerAdminIntent
import de.paulherter.swiftly.rustcore.ServerAdminState
import de.paulherter.swiftly.rustcore.ServerLogsState
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlySpinner
import kotlinx.coroutines.delay
import de.paulherter.swiftly.design.parts.SwiftlyPosterRow
import de.paulherter.swiftly.design.parts.SwiftlyPosterRowSize
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySheetCancel
import de.paulherter.swiftly.design.parts.SwiftlySheetLine
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.partText
import de.paulherter.swiftly.design.parts.posterLineIndent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import kotlinx.coroutines.flow.first
import de.paulherter.swiftly.shared.translated

// Phone drawing of the admin sections of the hub (Anfragen queue, Meldungen, Server). State: ManagementAdminModels.kt.
// Built from the design parts like the iOS views: chips, poster rows, setting groups with `SwiftlyRow`s, the status page.

/** The room of a page that is still being read: the ring turns in it, after a moment, so it never stands blank (iOS `arrives`). */
@Composable
internal fun Wait() = Box(Modifier.fillMaxWidth().height(600.dp), contentAlignment = Alignment.TopCenter) {
    if (ringDue()) Box(Modifier.height(120.dp), contentAlignment = Alignment.Center) { SwiftlySpinner() }
}

/** The loading ring comes after a moment only: a page painted from the last visit must not flash it. */
@Composable
internal fun ringDue(): Boolean {
    var due by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { delay(300); due = true }
    return due
}

@Composable
private fun Pills(items: List<Triple<String, Boolean, () -> Unit>>) = AppChipRow {
    items.forEach { (title, on, tap) -> AppChip(title, selected = on, perform = tap) }
}

/** A state under the hub's tabs: the status page with the core's sentence. */
@Composable
private fun Offline(text: String?, retry: (() -> Unit)? = null) =
    AppStatus(SwiftlyStatusMode.Offline, Glyph.WlanFrom, translated("Seerr antwortet gerade nicht"), text, retry)

// ------------------------------------------------------------------ Anfragen (queue)

/** The page that pulls to refresh holds the model itself; everywhere else the list makes its own. */
@Composable
fun rememberAdminQueueModel(app: SwiftlyApplication): AdminQueueModel {
    val run = rememberCoroutineScope()
    return remember { AdminQueueModel(app, run) }
}

@Composable
fun rememberAdminIssuesModel(app: SwiftlyApplication): AdminIssuesModel {
    val run = rememberCoroutineScope()
    return remember { AdminIssuesModel(app, run) }
}

@Composable
fun ColumnScope.AdminQueueContent(app: SwiftlyApplication, open: (Destination) -> Unit,
                                   model: AdminQueueModel = rememberAdminQueueModel(app),
                                   tabs: (List<de.paulherter.swiftly.rustcore.SeerrTabInfo>) -> Unit = {}) {
    LaunchedEffect(model.tabs) { tabs(model.tabs) }
    // Also when a verb on the request page changed the queue (it stays under that page on the stack).
    LaunchedEffect(RequestsChanged.version.intValue) { model.load() }
    val i = model.info
    when {
        // The first read is over and no list came: nothing here waits for this account (iOS `AdminQueueView.content`, AdminQueueView.swift:69).
        model.settled && (i == null || i.rows.isEmpty() && i.load == ListLoad.IDLE) -> AppStatus(SwiftlyStatusMode.Empty, Glyph.Tray, translated("Nichts zu verwalten"),
                                                translated("Hier erscheint, worüber du bei Seerr entscheidest."))
        i == null || i.rows.isEmpty() && (i.load == ListLoad.LOADING || i.load == ListLoad.IDLE) -> Wait()
        i.load == ListLoad.OFFLINE || i.load == ListLoad.FAILED -> Offline(i.error ?: adminWords().seerrOffline) { model.load() }
        else -> ReadColumn(Alignment.Start) {
            Pills(i.pills.map { p -> Triple(p.title + " " + p.count, p.selected) { model.pill(p.pill) } })
            if (i.rows.isEmpty()) AppStatus(SwiftlyStatusMode.Empty, Glyph.CheckmarkCircle, translated("Nichts zu entscheiden"),
                                            translated("Neue Anfragen erscheinen hier."))
            i.rows.forEach { r -> QueueRow(r, open = { open(Destination(r.id.toString(), r.title, "Anfrage")) }, model = model) }
        }
    }
}

@Composable
private fun QueueRow(r: SeerrRequestRow, open: () -> Unit, model: AdminQueueModel) {
    val indent = SwiftlyPartsTheme.posterLineIndent.dp
    // `.padding(.vertical, Spacing.sm)` of iOS `AdminQueueEntry`: the rows have air between them.
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing, vertical = SwiftlyTokens.Spacing.sm.dp).semantics { contentDescription = "queue-row-" + r.id },
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        // The poster and words open the request; the verbs are siblings of that tap, never inside it. They stand in the text column at
        // the poster's foot (iOS `AdminQueueEntry`, ZStack bottomLeading, AdminQueueView.swift:141): no band under the status line, every
        // row as tall as its poster.
        Box(Modifier.fillMaxWidth()) {
            RequestPosterRow(r.title, r.poster, requestMeta(r.art, r.detail, r.requestedBy), r.badge, Modifier.pressRow(open))
            if (r.work != RowWork.WORKING && (r.canApprove || r.canDecline || r.canRetry || (r.canWithdraw && !r.canDecline))) {
                Row(Modifier.align(Alignment.BottomStart).padding(start = indent), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                    if (r.canApprove) AppChip(adminWords().approve, glyph = Glyph.Checkmark) { model.approve(r.id) }
                    if (r.canDecline) AppChip(adminWords().decline, glyph = Glyph.Cross) { model.decline(r.id) }
                    if (r.canRetry) AppChip(adminWords().retry, glyph = Glyph.Reload) { model.retry(r.id) }
                    if (r.canWithdraw && !r.canDecline) AppChip(adminWords().withdraw, glyph = Glyph.Undo) { model.decline(r.id) }
                }
            }
        }
        if (r.work == RowWork.WORKING) Text(r.workText.orEmpty(), style = Theme.small.copy(fontWeight = FontWeight.Medium), color = Theme.accent,
                                            modifier = Modifier.padding(start = indent))
        if (r.work == RowWork.FAILED) r.workText?.let { Text(it, style = Theme.small, color = Theme.error, modifier = Modifier.padding(start = indent)) }
    }
}

// ------------------------------------------------------------------ Meldungen (issues)

@Composable
fun ColumnScope.AdminIssuesContent(app: SwiftlyApplication, open: (Destination) -> Unit,
                                   model: AdminIssuesModel = rememberAdminIssuesModel(app)) {
    LaunchedEffect(RequestsChanged.version.intValue) { model.load() }
    val i = model.info
    when {
        model.settled && (i == null || i.rows.isEmpty() && i.load == ListLoad.IDLE) -> NoReports(Glyph.Tray)
        i == null || i.rows.isEmpty() && (i.load == ListLoad.LOADING || i.load == ListLoad.IDLE) -> Wait()
        i.load == ListLoad.OFFLINE || i.load == ListLoad.FAILED -> Offline(i.error ?: adminWords().seerrOffline) { model.load() }
        else -> {
            Pills(i.pills.map { p -> Triple(p.title + " " + p.count, p.selected) { model.pill(p.pill) } })
            if (i.rows.isEmpty()) NoReports(Glyph.CheckmarkCircle)
            i.rows.forEach { r -> Box(Modifier.padding(horizontal = Theme.edgeSpacing).pressRow { open(Destination(r.id.toString(), r.title, "Verwaltungsmeldung")) }) { IssueHead(r) } }
        }
    }
}

@Composable
private fun NoReports(glyph: Glyph) = AppStatus(SwiftlyStatusMode.Empty, glyph, adminWords().noReports, translated("Was beim Schauen nicht stimmt, steht hier."))

@Composable
private fun IssueHead(r: SeerrIssueRow) {
    SwiftlyPosterRow(r.title, size = SwiftlyPosterRowSize.Compact, poster = {
        ServerPicture(model = tmdbImage(r.poster, 185), contentDescription = null, contentScale = ContentScale.Crop,
                   modifier = Modifier.fillMaxSize().clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area))
    }, lines = {
        // `IssueEntry` (AdminIssuesView.swift): what was reported (13 medium, up to two lines), then the state and who reported it (12).
        Text(listOfNotNull(r.kindWord, r.place, r.timeText).joinToString(" · "), style = Theme.tile,
             color = Theme.fontQuiet, maxLines = 2)
        Text(listOfNotNull(r.statusWord, r.reporter).joinToString(" · "), style = Theme.footnote,
             color = if (r.isOpen) Theme.warning else Theme.fontVeryQuiet, maxLines = 1)
    })
}

/**
 * **One report opened** (`IssueDetailView`, AdminIssuesView.swift): what and where, the thread as bubbles, the reply field with its round
 * send button and the verbs the core allows this account. A page of its own; a verb tells the list through [RequestsChanged].
 */
@Composable
fun AdminIssuePage(app: SwiftlyApplication, target: Destination, back: () -> Unit) {
    val id = target.id.toLongOrNull()
    if (id == null) { LaunchedEffect(Unit) { back() }; return }
    val model = rememberAdminIssuesModel(app)
    LaunchedEffect(id) { model.open(id) }
    val d = model.detail
    SettingPage(d?.row?.title ?: target.name.ifEmpty { translated("Meldung") }, back, readAt = Alignment.Start) {
        when {
            d != null -> IssueThread(d, model)
            model.opened -> Offline(translated("Diese Meldung lässt sich gerade nicht lesen.")) { model.open(id) }
            else -> Wait()
        }
    }
}

@Composable
private fun IssueThread(d: SeerrIssueDetail, model: AdminIssuesModel) {
    val r = d.row
    val jerk = rememberJerk()
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp)) {
        Column(Modifier.semantics(mergeDescendants = true) { }, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            // The page header names the title (one title per object, as on the request's page; F-230).
            Text(listOfNotNull(r.kindWord, r.place, r.timeText).joinToString(" · "), style = Theme.body.copy(fontWeight = FontWeight.Medium), color = Theme.fontQuiet)
            Text(listOfNotNull(r.statusWord, r.reporter).joinToString(" · "), style = Theme.footnote, color = if (r.isOpen) Theme.warning else Theme.fontVeryQuiet)
        }
        Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) { d.messages.forEach { Bubble(it) } }
        d.error?.let { Text(it, style = Theme.small, color = Theme.error) }
        if (d.canReply) ReplyField(model)
        if (d.canResolve || d.canReopen) Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            if (d.canResolve) PrimaryButton(adminWords().resolve) { jerk(Jerk.Medium); model.resolve() }
            if (d.canReopen) SecondaryButton(adminWords().reopen) { jerk(Jerk.Medium); model.reopen() }
        }
    }
}

/** One message of the thread: who and when over the words, the managers' names in the accent (`Bubble`). */
@Composable
private fun Bubble(m: SeerrIssueMessage) {
    Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(SwiftlyCorner.control.dp)).background(Theme.groupsArea)
               .padding(horizontal = SwiftlyTokens.Spacing.md.dp, vertical = SwiftlyTokens.Spacing.sm.dp).semantics(mergeDescendants = true) { },
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
        Text(listOfNotNull(m.author, m.whenText).joinToString(" · "), style = Theme.small.copy(fontWeight = FontWeight.SemiBold),
             color = if (m.byAdmin) Theme.accent else Theme.fontQuiet)
        Text(m.text, style = Theme.body, color = Theme.font)
    }
}

/** The answer: up to four lines, and the round button that turns to the accent once there is something to send. */
@Composable
private fun ReplyField(model: AdminIssuesModel) {
    var text by remember { mutableStateOf("") }
    val ready = text.isNotBlank()
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        Box(Modifier.weight(1f).clip(smoothRoundedShape(Theme.cornerField)).background(Theme.area).padding(SwiftlyTokens.Spacing.md.dp)) {
            if (text.isEmpty()) Text(translated("Antwort schreiben …"), style = Theme.body, color = Theme.fontVeryQuiet, maxLines = 1)
            BasicTextField(text, { text = it }, textStyle = Theme.body.copy(color = Theme.font), cursorBrush = SolidColor(Theme.accent), maxLines = 4,
                           modifier = Modifier.fillMaxWidth().semantics { contentDescription = "issue-reply" })
        }
        Box(Modifier.size(44.dp).pressText { if (ready) { val written = text; model.reply(written.trim()) { if (text == written) text = "" } } }.semantics { contentDescription = translated("Senden") },
            contentAlignment = Alignment.Center) {
            Symbol(Glyph.ArrowUpCircleFilled, 30.dp, color = if (ready) Theme.accent else Theme.fontVeryQuiet)
        }
    }
}

// ------------------------------------------------------------------ Server

@Composable
fun ColumnScope.ServerAdminContent(app: SwiftlyApplication, openLogs: () -> Unit) {
    val run = rememberCoroutineScope()
    val model = remember { ServerAdminModel(app, run) }
    DisposableEffect(Unit) { model.start(); onDispose { model.stop() } }
    when (val s = model.part?.state) {
        null, ServerAdminState.Loading -> Wait()
        is ServerAdminState.Failed -> ServerNotice(s.hint) { model.send(ServerAdminIntent.Retry) }
        is ServerAdminState.NotAllowed -> ServerNotice(s.hint)
        is ServerAdminState.Ready -> ServerPageBody(app, s.page, model, openLogs)
    }
    ServerAskSheet(app, model)
}

/** **The core's question as a sheet** (`ServerAskSheet`: restart, stop a task, stop a stream): there while the core asks, answered once. */
@Composable
private fun ServerAskSheet(app: SwiftlyApplication, model: ServerAdminModel) {
    val ask = model.ask
    val answered = remember(ask) { booleanArrayOf(false) }
    val request = remember(ask) {
        if (ask is ServerAdminAsk.Nothing) null
        else serverAskRequest(ask, model) { answered[0] = true; model.confirm(ask is ServerAdminAsk.StopStream) }
    }
    LaunchedEffect(request) {
        if (request == null) return@LaunchedEffect
        if (ask is ServerAdminAsk.StopStream) model.message = ask.message
        app.sheet.value = request
        // Closed without an answer (cancel, the scrim, a swipe, back): the core takes its question back.
        snapshotFlow { app.sheet.value === request }.first { !it }
        if (!answered[0]) model.cancel()
    }
    DisposableEffect(request) { onDispose { if (request != null && app.sheet.value === request) app.sheet.value = null } }
}

private fun serverAskRequest(ask: ServerAdminAsk, model: ServerAdminModel, confirm: () -> Unit): SheetRequest {
    val (title, note, action) = when (ask) {
        is ServerAdminAsk.Restart -> Triple(ask.title, ask.note, ask.action)
        is ServerAdminAsk.StopTask -> Triple(ask.title, null, ask.action)
        is ServerAdminAsk.StopStream -> Triple(ask.title, ask.line, ask.action)
        else -> Triple("", null, "")
    }
    return SheetRequest(title, emptyList(), null, content = { close ->
        note?.let {
            Text(it, style = Theme.small, color = Theme.fontQuiet,
                 modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.md.dp))
        }
        if (ask is ServerAdminAsk.StopStream) {
            Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.md.dp),
                   verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                Text(ask.messageLabel, style = Theme.small, color = Theme.fontQuiet)
                BasicTextField(model.message, { model.message = it }, textStyle = Theme.body.copy(color = Theme.font), cursorBrush = SolidColor(Theme.font),
                               minLines = 2, maxLines = 4,
                               modifier = Modifier.fillMaxWidth().clip(smoothRoundedShape(Theme.cornerField)).background(Theme.area)
                                   .padding(SwiftlyTokens.Spacing.md.dp).semantics { contentDescription = "stop-stream-message" })
            }
        }
        SwiftlySheetLine()
        Row(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight)
                .pressRow { confirm(); close() }
                .padding(horizontal = Theme.edgeSpacing).semantics { contentDescription = "server-ask" },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            Box(Modifier.width(Theme.characterColumn), contentAlignment = Alignment.Center) {
                Symbol(if (ask is ServerAdminAsk.Restart) Glyph.Reload else Glyph.CrossCircle, 17.dp, color = Theme.warning)
            }
            Text(action, style = partText(SwiftlyTokens.TypeScale.labelField), color = Theme.warning)
        }
        SwiftlySheetLine()
        SwiftlySheetCancel(perform = close)
    }) {}
}

/** A sentence in place of the page (`ServerAdminView.notice`): the core's words and, where it helps, "Nochmal" under them. */
@Composable
private fun ServerNotice(hint: String, retry: (() -> Unit)? = null) =
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = (SwiftlyTokens.Spacing.xl * 6 + SwiftlyTokens.Spacing.lg).dp),
           horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp)) {
        Text(hint, style = Theme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center)
        if (retry != null) AppChip(translated("Nochmal"), glyph = Glyph.Reload) { retry() }
    }

/**
 * **The server's log files** (`ServerLogsView`): the list, and one file's text under its own name, opened at its end. Back goes from the
 * text to the list first ([logsBackStep]).
 */
@Composable
fun ServerLogsPage(app: SwiftlyApplication, back: () -> Unit) {
    val run = rememberCoroutineScope()
    val model = remember { ServerAdminModel(app, run) }
    LaunchedEffect(Unit) { model.openLogs() }
    val state = model.logs?.state
    val file = state as? ServerLogsState.Text
    BackHandler(enabled = file != null) { model.logsBack() }
    SettingPage(file?.name ?: model.logs?.title.orEmpty(), { if (file != null) model.logsBack() else back() },
                readAt = Alignment.CenterHorizontally.takeIf { file == null }) {
        when (state) {
            null, ServerLogsState.Loading -> Wait()
            is ServerLogsState.Files -> Box(Modifier.padding(top = SwiftlyTokens.Spacing.lg.dp)) {
                CardView {
                    state.rows.forEach { r ->
                        SwiftlyRow(SwiftlyRowMode.Navigation, r.name, under = listOfNotNull(r.day, r.sizeText).joinToString(" · "), look = AppRow.look,
                                   action = { model.openLog(r.name) })
                    }
                }
            }
            is ServerLogsState.Empty -> ServerNotice(state.hint)
            is ServerLogsState.Failed -> ServerNotice(state.hint)
            is ServerLogsState.Text -> LogText(state)
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun LogText(file: ServerLogsState.Text) {
    val end = remember { BringIntoViewRequester() }
    LaunchedEffect(file.name) { withFrameNanos { }; end.bringIntoView() }
    SelectionContainer {
        Text(file.text, style = partText(SwiftlyTokens.TypeScale.labelIndex).copy(fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Normal),
             color = Theme.fontQuiet, modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.lg.dp))
    }
    Spacer(Modifier.height(1.dp).bringIntoViewRequester(end))
}
