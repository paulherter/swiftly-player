package de.paulherter.swiftly

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.Canvas
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.rustcore.ServerActionKind
import de.paulherter.swiftly.rustcore.ServerAdminIntent
import de.paulherter.swiftly.rustcore.ServerAdminPage
import de.paulherter.swiftly.rustcore.ServerBadgeKind
import de.paulherter.swiftly.rustcore.ServerMeter
import de.paulherter.swiftly.rustcore.ServerNumber
import de.paulherter.swiftly.rustcore.ServerStreamCard
import de.paulherter.swiftly.rustcore.ServerTaskRow
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

// The Server section of Verwaltung, in the build of `Sources/Shared/ServerAdminView.swift` (iOS): large section titles over cards,
// the numbers as a grid inside the server card, a task card with its cancel button, one card per playing session with poster, badges,
// user and delivery pill, and "Auslastung" as rings and bars. Every word and number is the core's; this only arranges.

@Composable
internal fun ServerPageBody(app: SwiftlyApplication, p: ServerAdminPage, model: ServerAdminModel) {
    val look = AppRow.look
    ServerGroup(p.serverTitle) { ServerCard(p) }
    if (p.tasks.isNotEmpty()) ServerGroup(p.tasksTitle) {
        p.tasks.forEach { t -> ServerTaskCard(t) { model.send(ServerAdminIntent.AskStopTask(t.id)) } }
    }
    // Wiedergaben: cards of their own, not rows in a group (`ServerAdminView.streams`).
    Column(Modifier.fillMaxWidth().padding(top = Theme.groupTop)) {
        GroupsTitle(p.streamsTitle)
        if (p.streams.isEmpty()) Text(p.streamsEmpty, style = Theme.body, color = Theme.fontVeryQuiet,
                                       modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.xs.dp))
        p.streams.forEach { s ->
            Box(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.sm.dp)) {
                ServerStreamCardView(app, s) { model.send(ServerAdminIntent.AskStopStream(s.sessionId)) }
            }
        }
    }
    if (p.load != null || p.disks.isNotEmpty()) ServerGroup(p.loadTitle) { LoadCard(p) }
    SwiftlySettingGroupOf(p.actionsTitle) {
        p.actions.forEach { a ->
            val mode = if (a.accent) SwiftlyRowMode.Destructive else if (a.kind == ServerActionKind.LOGS) SwiftlyRowMode.Navigation else SwiftlyRowMode.Action
            val glyph = when (a.kind) { ServerActionKind.SCAN_LIBRARIES -> Glyph.Reload; ServerActionKind.RESTART -> Glyph.Reload; ServerActionKind.LOGS -> Glyph.Document }
            SwiftlyRow(mode, a.title, icon = AppRow.icon(glyph), under = a.under, look = look,
                       modifier = Modifier.semantics { contentDescription = "server-action-" + a.kind.name.lowercase() },
                       action = {
                           when (a.kind) {
                               ServerActionKind.SCAN_LIBRARIES -> model.send(ServerAdminIntent.Scan)
                               ServerActionKind.RESTART -> model.send(ServerAdminIntent.AskRestart)
                               ServerActionKind.LOGS -> model.openLogs()
                           }
                           })
        }
    }
    p.notice?.let { Footer(it) }
    Spacer(Modifier.height(SwiftlyTokens.Spacing.xl.dp + SwiftlyTokens.Spacing.lg.dp))
}

/** `ServerGroup`: the big title, then one card. */
@Composable
private fun ServerGroup(title: String, content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = Theme.groupTop)) {
        GroupsTitle(title)
        Column(Modifier.padding(horizontal = Theme.edgeSpacing).clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea)) { content() }
    }
}

/** The actions keep the package's group (rows with their own hairlines) under a big title like every other group on this page. */
@Composable
private fun SwiftlySettingGroupOf(title: String, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = Theme.groupTop)) {
        GroupsTitle(title)
        CardView { content() }
    }
}

@Composable
private fun Hairline() = Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))

@Composable
private fun ServerCard(p: ServerAdminPage) {
    Column {
        Row(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp, vertical = Theme.rowPadV)) {
            Text(p.name, style = Theme.listTitle, color = Theme.font, maxLines = 1)
            if (p.version.isNotEmpty()) Text("  " + p.version, style = Theme.listTitle, color = Theme.fontVeryQuiet, maxLines = 1)
        }
        if (p.counts.isNotEmpty()) { Hairline(); ServerNumbers(p.counts) }
        if (p.resolutions.isNotEmpty()) { Hairline(); ServerNumbers(p.resolutions) }
        else if (p.resolutionsLoading) { Hairline(); Box(Modifier.fillMaxWidth().heightIn(min = 44.dp), contentAlignment = Alignment.Center) { Loader(size = 20.dp, strength = 2.dp) } }
    }
}

@Composable
private fun ServerNumbers(entries: List<ServerNumber>) {
    Row(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp, vertical = Theme.rowPadV),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        entries.forEach { n ->
            Column(Modifier.weight(1f)) {
                // Tabular digits, as iOS `.monospacedDigit()`: the numbers line up between the columns.
                Text(n.text, style = Theme.rail.copy(fontFeatureSettings = "tnum"), color = Theme.font, maxLines = 1)
                Text(n.label, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 1)
            }
        }
    }
}

/** A 4 dp bar that glides to the next value over almost the refresh second. */
@Composable
private fun ServerBar(share: Double, tint: Color, modifier: Modifier = Modifier) {
    val shown by animateFloatAsState(share.toFloat().coerceIn(0f, 1f), tween(900, easing = LinearEasing), label = "serverBar")
    Canvas(modifier.fillMaxWidth().height(4.dp)) {
        val r = CornerRadius(size.height / 2)
        drawRoundRect(Theme.margin, size = size, cornerRadius = r)
        drawRoundRect(tint, size = Size(size.width * shown, size.height), cornerRadius = r)
    }
}

@Composable
private fun ServerTaskCard(t: ServerTaskRow, stop: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp, vertical = Theme.rowPadV),
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(t.name, style = Theme.body.copy(fontSize = Theme.rowTitleSize, fontWeight = FontWeight.Medium), color = Theme.font, modifier = Modifier.weight(1f), maxLines = 1,
                 overflow = TextOverflow.Ellipsis)
            t.progressText?.let { Text(it, style = Theme.tile, color = Theme.fontQuiet, maxLines = 1) }
            Box(Modifier.size(width = 44.dp, height = 32.dp).pressText(stop).semantics { contentDescription = "server-stop-task" },
                contentAlignment = Alignment.Center) { Symbol(Glyph.CrossCircle, 20.dp, color = Theme.fontQuiet) }
        }
        ServerBar(t.progress ?: 0.0, Theme.accent)
    }
}

/** One session that is playing now: poster, title, who and on what, progress and how it is delivered. */
@Composable
private fun ServerStreamCardView(app: SwiftlyApplication, s: ServerStreamCard, ask: () -> Unit) {
    val posterWidth = 84.dp
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).heightIn(min = posterWidth * 1.5f)
            .clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea).pressText(ask)
            .semantics { contentDescription = "server-stream-" + s.sessionId }) {
        Box(Modifier.width(posterWidth).fillMaxHeight().background(Theme.raised)) {
            AsyncImage(model = app.rk.itemImage(s.posterId, s.posterTag, 270), contentDescription = null, contentScale = ContentScale.Crop,
                       modifier = Modifier.matchParentSize())
        }
        Column(Modifier.weight(1f).padding(SwiftlyTokens.Spacing.md.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(buildAnnotatedString {
                        append(s.title)
                        s.addition?.let { withStyle(SpanStyle(color = Theme.fontVeryQuiet)) { append("  $it") } }
                    }, style = Theme.listTitle, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    s.subtitle?.let { Text(it, style = Theme.small, color = Theme.fontQuiet, maxLines = 1) }
                }
                StreamUser(app, s)
            }
            if (s.badges.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                s.badges.forEach { b ->
                    Text(b.text, style = Theme.small.copy(fontWeight = FontWeight.SemiBold), color = Theme.font, maxLines = 1,
                         modifier = Modifier.clip(smoothRoundedShape(SwiftlyTokens.Radius.coverMini.dp)).background(badgeTint(b.kind))
                             .padding(horizontal = SwiftlyTokens.Spacing.xs.dp))
                }
            }
            Text(s.deviceLine, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.weight(1f))
            val tone = if (s.cautionary) Theme.warning else Theme.accent
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                Symbol(if (s.paused) Glyph.Pause else Glyph.Play, 11.dp, color = Theme.fontQuiet)
                Text(s.timeLine, style = Theme.small, color = Theme.fontQuiet, maxLines = 1, softWrap = false)
                ServerBar(s.share, Theme.fontQuiet, Modifier.weight(1f))
            }
            Text(s.deliveryLine, style = Theme.small.copy(fontWeight = FontWeight.SemiBold), color = tone, maxLines = 1,
                 modifier = Modifier.clip(CircleShape).background(tone.copy(alpha = 0.16f)).padding(horizontal = SwiftlyTokens.Spacing.sm.dp))
        }
    }
}

private fun badgeTint(kind: ServerBadgeKind): Color = when (kind) {
    ServerBadgeKind.RESOLUTION -> SwiftlyTokens.Colors.badgeResolution.color
    ServerBadgeKind.RANGE -> SwiftlyTokens.Colors.badgeRange.color
    ServerBadgeKind.VIDEO -> SwiftlyTokens.Colors.badgeVideo.color
    ServerBadgeKind.AUDIO -> SwiftlyTokens.Colors.badgeAudio.color
}

@Composable
private fun StreamUser(app: SwiftlyApplication, s: ServerStreamCard) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
        Box(Modifier.size(20.dp).clip(CircleShape).background(Theme.raised), contentAlignment = Alignment.Center) {
            Text(s.userName.take(1).uppercase(), style = Theme.small, color = Theme.font)
        }
        Text(s.userName, style = Theme.small, color = Theme.fontQuiet, maxLines = 1, modifier = Modifier.widthIn(max = 90.dp))
    }
}

@Composable
private fun LoadCard(p: ServerAdminPage) {
    Column {
        p.load?.let { load ->
            val rings = listOfNotNull(load.cpu, load.memory)
            if (rings.isNotEmpty()) Row(Modifier.fillMaxWidth().padding(vertical = SwiftlyTokens.Spacing.lg.dp),
                                        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.pageWide.dp, Alignment.CenterHorizontally)) {
                rings.forEach { ServerRing(it) }
            }
            load.diskIo?.let { if (rings.isNotEmpty()) Hairline(); ServerShareLine(it.label, it.text, null, false) }
            if (p.disks.isNotEmpty()) Hairline()
        }
        p.disks.forEachIndexed { i, d ->
            ServerShareLine(d.title, d.freeText, d.freeShare, d.nearlyFull)
            if (i < p.disks.size - 1) Hairline()
        }
    }
}

@Composable
private fun ServerShareLine(title: String, value: String, share: Double?, warn: Boolean) {
    Column(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp).padding(top = Theme.rowPadV, bottom = if (share == null) Theme.rowPadV else SwiftlyTokens.Spacing.md.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = Theme.listTitle.copy(fontWeight = FontWeight.Medium), color = Theme.font, modifier = Modifier.weight(1f), maxLines = 1,
                 overflow = TextOverflow.Ellipsis)
            Text(value, style = Theme.tile, color = if (warn) Theme.warning else Theme.fontQuiet, maxLines = 1)
        }
        if (share != null) ServerBar(share, if (warn) Theme.warning else Theme.accent, Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp))
    }
}

@Composable
private fun ServerRing(m: ServerMeter) {
    val shown by animateFloatAsState(m.share.toFloat().coerceIn(0f, 1f), tween(900, easing = LinearEasing), label = "serverRing")
    // 112 pt across, 10 pt line (ServerAdminView.swift ServerRing).
    Box(Modifier.size(112.dp).semantics { contentDescription = m.label + " " + m.text }, contentAlignment = Alignment.Center) {
        val track = Theme.raised; val fill = Theme.accent
        Canvas(Modifier.size(112.dp)) {
            val line = 10.dp.toPx()
            val box = Size(size.width - line, size.height - line)
            drawArc(track, 0f, 360f, false, Offset(line / 2, line / 2), box, style = Stroke(line))
            drawArc(fill, -90f, 360f * shown, false, Offset(line / 2, line / 2), box, style = Stroke(line, cap = StrokeCap.Round))
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(m.text, style = Theme.section, color = Theme.font, maxLines = 1)
            Text(m.label, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 1)
        }
    }
}
