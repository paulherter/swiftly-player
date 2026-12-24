package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.ProgressBar
import de.paulherter.swiftly.RequestDetailModel
import de.paulherter.swiftly.SeerrBadgeMark
import de.paulherter.swiftly.SheetRequest
import de.paulherter.swiftly.Spinner
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.adminWords
import de.paulherter.swiftly.ringDue
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrRequestDetail
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

/**
 * **One request opened on TV** (tvOS `RequestDetailView.tvBody`): the poster left, the state, the core's label/value rows and the verbs
 * the core allows this account right. "Ablehnen" asks once in the panel. Back closes the card; the list under it kept its place.
 */
@Composable
internal fun TvRequestCard(app: SwiftlyApplication, id: Long, close: () -> Unit) {
    BackHandler(onBack = close)
    val run = rememberCoroutineScope()
    val model = remember(id) { RequestDetailModel(app, run, id) }
    LaunchedEffect(id) { model.load() }
    val d = model.detail
    val fade by rememberTvFadeIn(id, ready = model.settled || d != null)
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        if (d == null && !model.settled) TvAnswerWait(close)
        else Box(Modifier.fillMaxSize().tvInFade { fade }) {
            if (d != null) TvRequestFacts(app, d, model, close)
            else TvEmpty(translated("Seerr antwortet gerade nicht"), translated("Diese Anfrage lässt sich gerade nicht lesen."),
                                            Glyph.WlanDisruption, button = translated("Erneut versuchen") to { model.load() },
                                            buttonModifier = Modifier.focusRequester(firstFocus()), quietButton = translated("Zurück") to close, symbolQuiet = true)
        }
    }
}

/** An opened request or report until Seerr answers: the ring, after a moment, and the way back with the focus, so the remote always acts on something (F-345). */
@Composable
internal fun TvAnswerWait(back: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = TvTheme.statusGap).heightIn(min = TvTheme.statusZone), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.Center) {
        Box(Modifier.height(120.dp), contentAlignment = Alignment.Center) { if (ringDue()) Spinner(28.dp) }
        TvButton(translated("Zurück"), modifier = Modifier.focusRequester(firstFocus()), perform = back)
    }
}

@Composable
private fun TvRequestFacts(app: SwiftlyApplication, d: SeerrRequestDetail, model: RequestDetailModel, close: () -> Unit) {
    val row = d.row
    val small = SwiftlyTokens.Spacing
    Row(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.edgeTop),
        horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.md))) {
        TvPoster(row.poster, Modifier.size(150.dp, 225.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(small.pageWide))) {
            Column(verticalArrangement = Arrangement.spacedBy(tvDp(small.sm))) {
                Text(row.title, style = TvTheme.titleLarge, color = Theme.fontText, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(listOfNotNull(translated(if (row.art == "tv") "Serie" else "Film"), row.detail).joinToString(" · "), style = TvTheme.body, color = Theme.fontVeryQuiet)
                Text(row.badge.line, style = TvTheme.rail, color = SeerrBadgeMark.color(row.badge.kind), maxLines = 2, overflow = TextOverflow.Ellipsis)
                row.badge.progress?.let { ProgressBar(it.toDouble(), Modifier.padding(top = tvDp(small.xs)).width(210.dp)) }
            }
            Column {
                d.rows.forEachIndexed { n, r ->
                    if (n > 0) Box(Modifier.fillMaxWidth().height(tvDp(1f)).background(Theme.line))
                    Row(Modifier.fillMaxWidth().padding(vertical = tvDp(small.md)), horizontalArrangement = Arrangement.spacedBy(tvDp(small.xl))) {
                        Text(r.label, style = TvTheme.body, color = Theme.fontQuiet)
                        Text(r.value, style = TvTheme.body, color = Theme.fontText, textAlign = TextAlign.End, maxLines = 2, overflow = TextOverflow.Ellipsis,
                             modifier = Modifier.weight(1f))
                    }
                }
            }
            if (row.work == RowWork.WORKING) Text(row.workText.orEmpty(), style = TvTheme.body, color = Theme.accent)
            // The buttons stay while a verb is on its way, so the focus keeps its place; a press then does nothing ([RequestDetailModel]).
            val words = adminWords()
            val verbs = buildList<Pair<String, () -> Unit>> {
                if (row.canApprove) add(words.approve to { model.approve() })
                if (row.canRetry) add(words.retry to { model.retry() })
                if (row.canDecline) add(words.decline to { askDecline(app, row.title) { model.decline() } })
                if (row.canWithdraw) add(words.withdraw to { model.withdraw(close) })
                // Nothing left to decide (just approved, or done long ago): the way back holds the focus.
                if (isEmpty()) add(translated("Zurück") to close)
            }
            // A verb that was carried out is gone with its button: the focus goes to the first one left.
            val first = remember { FocusRequester() }
            TvFocusOn(verbs.map { it.first }, first)
            Row(horizontalArrangement = Arrangement.spacedBy(tvDp(small.xl))) {
                verbs.forEachIndexed { n, (text, perform) -> TvButton(text, modifier = if (n == 0) Modifier.focusRequester(first) else Modifier, perform = perform) }
            }
        }
    }
}

/** "Anfrage ablehnen?" in the middle over the covered page; the focus starts on "Abbrechen" (tvOS `TVAskLayer`, `start: 1`). */
private fun askDecline(app: SwiftlyApplication, title: String, confirm: () -> Unit) {
    app.sheet.value = SheetRequest(translated("Anfrage ablehnen?"), emptyList(), null, subline = title,
        note = translated("Wer sie gestellt hat, sieht nur „Abgelehnt“."), tvPlace = TvPanelPlace.Center, content = { close ->
            val words = adminWords()
            val start = remember { FocusRequester() }
            TvFocusOn(Unit, start)
            TvMenuRow(words.decline, symbol = Glyph.Cross, cautionary = true) { close(); confirm() }
            TvMenuRow(words.cancel, Modifier.focusRequester(start), symbol = Glyph.Undo) { close() }
        }) {}
}
