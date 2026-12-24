package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.SecondaryButton
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import androidx.compose.foundation.layout.Box
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlySheetCancel
import de.paulherter.swiftly.design.parts.SwiftlySheetLine

/**
 * **One request opened** (Sources/Shared/RequestDetailView.swift): poster and state on top, the core's card of label/value rows (who asked,
 * version, quality, folder, seasons, when) and the verbs the core allows this account: "Freigeben", "Nochmal", "Ablehnen" (asks once),
 * "Zurückziehen". Opened from "Meine Anfragen" and from the queue; a verb tells the list through [RequestsChanged].
 * State: [RequestDetailModel]; texts from the catalogue and the core's words.
 */
@Composable
fun RequestDetailPage(app: SwiftlyApplication, target: Destination, back: () -> Unit) {
    val id = target.id.toLongOrNull()
    if (id == null) { LaunchedEffect(Unit) { back() }; return }
    val run = rememberCoroutineScope()
    val model = remember(id) { RequestDetailModel(app, run, id) }
    LaunchedEffect(id) { model.load() }
    val d = model.detail
    SettingPage(d?.row?.title ?: target.name.ifEmpty { translated("Anfrage") }, back, readAt = Alignment.Start) {
        when {
            d != null -> {
                val row = d.row
                Row(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                    Box(Modifier.size(80.dp, 120.dp).clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area), contentAlignment = Alignment.Center) {
                        val poster = tmdbImage(row.poster, 342)
                        if (poster == null) Symbol(Glyph.Film, Theme.actionSymbol, color = Theme.font)
                        else ServerPicture(model = poster, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    }
                    // The title stands in the header: the first lines say what it is and where the request stands.
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                        Text(listOfNotNull(translated(if (row.art == "tv") "Serie" else "Film"), row.detail).joinToString(" · "),
                             style = Theme.small, color = Theme.fontVeryQuiet)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                            Symbol(SeerrBadgeMark.glyph(row.badge.kind), 12.dp, color = SeerrBadgeMark.color(row.badge.kind), strength = Strength.Semibold)
                            Text(row.badge.line, style = Theme.body.copy(fontWeight = FontWeight.Medium), color = SeerrBadgeMark.color(row.badge.kind))
                        }
                        row.badge.progress?.let { ProgressBar(it.toDouble(), Modifier.padding(top = 4.dp), round = true) }
                    }
                }
                if (d.rows.isNotEmpty()) Box(Modifier.padding(top = SwiftlyTokens.Spacing.lg.dp)) {
                    CardView {
                        d.rows.forEach { r ->
                            Row(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp, vertical = SwiftlyTokens.Spacing.md.dp).semantics(mergeDescendants = true) { },
                                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                                Text(r.label, style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.alignByBaseline())
                                Text(r.value, style = Theme.body, color = Theme.font, textAlign = TextAlign.End, modifier = Modifier.weight(1f).alignByBaseline())
                            }
                        }
                    }
                }
                Verbs(row, model, ask = { app.sheet.value = declineRequest(row.title) { model.decline() } }, back = back)
            }
            model.settled -> SeerrOffline(translated("Diese Anfrage lässt sich gerade nicht lesen.")) { model.load() }
            else -> Wait()
        }
    }
}

@Composable
private fun Verbs(row: SeerrRequestRow, model: RequestDetailModel, ask: () -> Unit, back: () -> Unit) {
    val w = adminWords()
    Column(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.lg.dp).padding(horizontal = Theme.edgeSpacing), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        // While a verb is on its way its words stand in the buttons' place.
        if (row.work == RowWork.WORKING) Text(row.workText.orEmpty(), style = Theme.body.copy(fontWeight = FontWeight.Medium), color = Theme.accent)
        else {
            if (row.canApprove) Box(Modifier.semantics { contentDescription = "detail-approve" }) { PrimaryButton(w.approve) { model.approve() } }
            if (row.canRetry) PrimaryButton(w.retry) { model.retry() }
            if (row.canDecline) SecondaryButton(w.decline) { ask() }
            if (row.canWithdraw) SecondaryButton(w.withdraw) { model.withdraw(back) }
        }
    }
}

/** "Anfrage ablehnen?": the question asks once, in the shared sheet (DeclineSheet.swift; Seerr takes no reason). */
private fun declineRequest(title: String, confirm: () -> Unit) = SheetRequest(translated("Anfrage ablehnen?"), emptyList(), null, content = { close ->
    Text(title, style = Theme.buttonText, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis,
         modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).semantics { contentDescription = "decline-ask" })
    Text(translated("Wer sie gestellt hat, sieht nur „Abgelehnt“."), style = Theme.small, color = Theme.fontQuiet,
         modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing)
             .padding(top = SwiftlyTokens.Spacing.xs.dp, bottom = SwiftlyTokens.Spacing.md.dp))
    SwiftlySheetLine()
    Box(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow { close(); confirm() }.semantics { contentDescription = "decline-confirm" },
        contentAlignment = Alignment.Center) {
        Text(adminWords().decline, style = Theme.buttonText, color = Theme.warning)
    }
    SwiftlySheetLine()
    SwiftlySheetCancel(perform = close)
}) {}
