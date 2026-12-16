package de.paulherter.swiftly

import androidx.compose.ui.unit.sp
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import coil3.compose.AsyncImage
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrIssueRow
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.rustcore.ServerActionKind
import de.paulherter.swiftly.rustcore.ServerAdminAsk
import de.paulherter.swiftly.rustcore.ServerAdminIntent
import de.paulherter.swiftly.rustcore.ServerAdminPage
import de.paulherter.swiftly.rustcore.ServerAdminState
import de.paulherter.swiftly.rustcore.ServerLogsState
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyNoticeLine
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlyPosterRow
import de.paulherter.swiftly.design.parts.SwiftlyPosterRowSize
import de.paulherter.swiftly.design.parts.SwiftlyProgress
import de.paulherter.swiftly.design.parts.SwiftlyProgressMode
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowLook
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySettingGroup
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.posterLineIndent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated

// Phone drawing of the admin sections of the hub (Anfragen queue, Meldungen, Server). State: ManagementAdminModels.kt.
// Built from the design parts like the iOS views: chips, poster rows, setting groups with `SwiftlyRow`s, the status page.

@Composable
private fun Wait() = Box(Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) { Spinner(26.dp) }

@Composable
private fun Pills(items: List<Triple<String, Boolean, () -> Unit>>) = AppChipRow {
    items.forEach { (title, on, tap) -> AppChip(title, selected = on, perform = tap) }
}

/** A state under the hub's tabs: the status page with the core's sentence. */
@Composable
private fun Offline(text: String?, retry: (() -> Unit)? = null) =
    AppStatus(SwiftlyStatusMode.Offline, Glyph.WlanDisruption, translated("Seerr antwortet gerade nicht"), text, retry)

// ------------------------------------------------------------------ Anfragen (queue)

@Composable
fun ColumnScope.AdminQueueContent(app: SwiftlyApplication, open: (Destination) -> Unit,
                                   tabs: (List<de.paulherter.swiftly.rustcore.SeerrTabInfo>) -> Unit = {}) {
    val run = rememberCoroutineScope()
    val model = remember { AdminQueueModel(app, run) }
    LaunchedEffect(model.tabs) { tabs(model.tabs) }
    // Also when a verb on the request page changed the queue (it stays under that page on the stack).
    LaunchedEffect(RequestsChanged.version.intValue) { model.load() }
    val i = model.info
    when {
        i == null || i.load == ListLoad.LOADING || i.load == ListLoad.IDLE -> Wait()
        i.load == ListLoad.OFFLINE || i.load == ListLoad.FAILED -> Offline(i.error ?: adminWords().seerrOffline) { model.load() }
        else -> {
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
fun ColumnScope.AdminIssuesContent(app: SwiftlyApplication, open: (Destination) -> Unit, onThread: (Boolean) -> Unit = {}) {
    val run = rememberCoroutineScope()
    val model = remember { AdminIssuesModel(app, run) }
    LaunchedEffect(Unit) { model.load() }
    val d = model.detail
    LaunchedEffect(d != null) { onThread(d != null) }
    // Back inside a thread goes up one level (to the list), not out of the hub; the TV page does the same.
    BackHandler(enabled = d != null) { model.close() }
    val i = model.info
    if (d != null) {
        Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            Box(Modifier.padding(horizontal = Theme.edgeSpacing)) { AppChip(adminWords().reports, glyph = Glyph.AngleLeft) { model.close() } }
            Box(Modifier.padding(horizontal = Theme.edgeSpacing)) { IssueHead(d.row, open) }
            SwiftlySettingGroup(top = 0.dp, look = AppRow.look) {
                d.messages.forEach { m ->
                    SwiftlyRow(SwiftlyRowMode.Value, m.text, under = m.author + (m.whenText?.let { " · $it" } ?: ""), look = AppRow.look)
                }
            }
            d.error?.let { Box(Modifier.padding(horizontal = Theme.edgeSpacing)) { SwiftlyNoticeLine(it, glyph = AppLogin.glyph(Glyph.Warning, 14f)) } }
            var text by remember { mutableStateOf("") }
            if (d.canReply) Column(Modifier.padding(horizontal = Theme.edgeSpacing), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                LoginField(text, { text = it }, Glyph.Conversation, adminWords().reply, modifier = Modifier.semantics { contentDescription = "issue-reply" })
                Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                    AppChip(adminWords().reply, selected = true) { model.reply(text); text = "" }
                    if (d.canResolve) AppChip(adminWords().resolve) { model.resolve() }
                    if (d.canReopen) AppChip(adminWords().reopen) { model.reopen() }
                }
            }
        }
        return
    }
    when {
        i == null || i.load == ListLoad.LOADING || i.load == ListLoad.IDLE -> Wait()
        i.load == ListLoad.OFFLINE || i.load == ListLoad.FAILED -> Offline(i.error ?: adminWords().seerrOffline) { model.load() }
        else -> {
            Pills(i.pills.map { p -> Triple(p.title + " " + p.count, p.selected) { model.pill(p.pill) } })
            if (i.rows.isEmpty()) AppStatus(SwiftlyStatusMode.Empty, Glyph.CheckmarkCircle, adminWords().noReports)
            i.rows.forEach { r -> Box(Modifier.padding(horizontal = Theme.edgeSpacing).pressRow { model.open(r.id) }) { IssueHead(r, open) } }
        }
    }
}

@Composable
private fun IssueHead(r: SeerrIssueRow, open: (Destination) -> Unit) {
    SwiftlyPosterRow(r.title, size = SwiftlyPosterRowSize.Compact, poster = {
        AsyncImage(model = tmdbImage(r.poster, 185), contentDescription = null, contentScale = ContentScale.Crop,
                   modifier = Modifier.fillMaxSize().clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area))
    }, lines = {
        // `IssueEntry` (AdminIssuesView.swift): what was reported (13 medium, up to two lines), then the state and who reported it (12).
        Text(listOfNotNull(r.kindWord, r.place, r.timeText).joinToString(" · "), style = Theme.tile,
             color = Theme.fontQuiet, maxLines = 2)
        Text(listOfNotNull(r.statusWord, r.reporter).joinToString(" · "), style = Theme.small,
             color = if (r.isOpen) Theme.warning else Theme.fontVeryQuiet, maxLines = 1)
    })
}

// ------------------------------------------------------------------ Server

@Composable
fun ColumnScope.ServerAdminContent(app: SwiftlyApplication, onLogs: (Boolean) -> Unit = {}) {
    val run = rememberCoroutineScope()
    val model = remember { ServerAdminModel(app, run) }
    DisposableEffect(Unit) { model.start(); onDispose { model.stop() } }
    LaunchedEffect(model.logsOpen) { onLogs(model.logsOpen) }
    // Back inside the logs: text -> file list -> server page, one level per press; only then the hub is left.
    BackHandler(enabled = model.logsOpen) { model.logsBack() }
    if (model.logsOpen) { ServerLogsContent(model); return }
    when (val s = model.part?.state) {
        null, ServerAdminState.Loading -> Wait()
        is ServerAdminState.Failed -> AppStatus(SwiftlyStatusMode.Error, Glyph.WlanDisruption, s.hint) { model.send(ServerAdminIntent.Retry) }
        is ServerAdminState.NotAllowed -> AppStatus(SwiftlyStatusMode.Empty, Glyph.Padlock, s.hint)
        is ServerAdminState.Ready -> ServerPageBody(app, s.page, model)
    }
    // Screen level: the question is a window of its own, there only while the core asks.
    ServerAskDialog(model)
}

@Composable
private fun ServerAskDialog(model: ServerAdminModel) {
    val ask = model.ask
    if (ask is ServerAdminAsk.Nothing) return
    Dialog(onDismissRequest = { model.cancel() }) {
        Column(Modifier.clip(smoothRoundedShape(SwiftlyTokens.Radius.card.dp)).background(Theme.area).padding(SwiftlyTokens.Spacing.xl.dp)
                   .semantics { contentDescription = "server-ask" },
               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            val (title, note, action) = when (ask) {
                is ServerAdminAsk.Restart -> Triple(ask.title, ask.note, ask.action)
                is ServerAdminAsk.StopTask -> Triple(ask.title, null, ask.action)
                is ServerAdminAsk.StopStream -> Triple(ask.title, ask.line, ask.action)
                else -> Triple("", null, "")
            }
            Text(title, style = Theme.listTitle, color = Theme.font)
            note?.let { Text(it, style = Theme.small, color = Theme.fontQuiet) }
            if (ask is ServerAdminAsk.StopStream) {
                if (model.message.isEmpty()) model.message = ask.message
                LoginField(model.message, { model.message = it }, Glyph.Conversation, ask.messageLabel)
            }
            LoginDock.Primary(action) { model.confirm(ask is ServerAdminAsk.StopStream) }
            LoginDock.Secondary(adminWords().cancel) { model.cancel() }
        }
    }
}

@Composable
private fun ColumnScope.ServerLogsContent(model: ServerAdminModel) {
    Box(Modifier.padding(horizontal = Theme.edgeSpacing)) { AppChip(adminWords().server, glyph = Glyph.AngleLeft) { model.logsBack() } }
    when (val s = model.logs?.state) {
        null, ServerLogsState.Loading -> Wait()
        is ServerLogsState.Files -> SwiftlySettingGroup(look = AppRow.look) {
            s.rows.forEach { r ->
                SwiftlyRow(SwiftlyRowMode.Navigation, r.name, under = listOfNotNull(r.sizeText, r.day).joinToString(" · "), look = AppRow.look,
                           action = { model.openLog(r.name) })
            }
        }
        is ServerLogsState.Empty -> AppStatus(SwiftlyStatusMode.Empty, Glyph.Document, s.hint)
        is ServerLogsState.Text -> {
            Text(s.name, style = Theme.listTitle, color = Theme.font, modifier = Modifier.padding(Theme.edgeSpacing))
            Text(s.text, style = Theme.small, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
        }
        is ServerLogsState.Failed -> AppStatus(SwiftlyStatusMode.Error, Glyph.WlanDisruption, s.hint) { model.logsBack() }
    }
}
