package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Text
import de.paulherter.swiftly.HeaderRow
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.asJson
import de.paulherter.swiftly.cleaned
import de.paulherter.swiftly.design.SwiftlyFold
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.headerRowOut

/**
 * Advanced settings on TV: custom headers for a service in front of the server.
 * Mirrors tvOS `TVAdvanced`; same rows (`Kopfzeile`) as on the phone with TV-sized fields and
 * buttons: name and value side by side, remove button behind them. Collapsed and empty by
 * default so nothing changes for anyone else. The value is masked.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvAdvanced(rows: SnapshotStateList<HeaderRow>, expanded: Boolean = false, modifier: Modifier = Modifier, intro: String? = null,
               /** The pages outside the sign-in (tvOS `quiet: false`): everything at the left edge, 16 pt apart, "Erweitert" a grey button. */
               page: Boolean = false) {
    var opened by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (rows.isNotEmpty()) opened = true }
    val gap = if (page) tvDp(SwiftlyTokens.TV.Spacing.sm) else 20.dp
    val side = if (page) Alignment.Start else Alignment.CenterHorizontally
    Column(modifier.fillMaxWidth(), horizontalAlignment = side) {
        if (!expanded) {
            TvButton(translated("Erweitert"), if (opened) Glyph.AngleDown else Glyph.AngleRight,
                    symbolToText = true, quiet = !page) { opened = !opened }
        }
        SwiftlyFold(opened || expanded) {
            // The gap to the button above belongs to the fold, so nothing jumps when it opens or has closed.
            // While it folds away it takes no focus: it would be lost with the fields.
            Column(Modifier.fillMaxWidth().padding(top = if (expanded) 0.dp else gap)
                       .focusProperties { enter = { if (opened || expanded) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup(),
                   verticalArrangement = Arrangement.spacedBy(gap), horizontalAlignment = side) {
                Text(intro?.takeIf { it.isNotEmpty() } ?: translated("Für einen Dienst vor deinem Server, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."),
                     style = TvTheme.small, color = Theme.fontVeryQuiet)
                rows.forEach { row ->
                    androidx.compose.runtime.key(row.id) {
                        Column(verticalArrangement = Arrangement.spacedBy(if (page) tvDp(SwiftlyTokens.TV.Spacing.xs) else 12.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap)) {
                                TvField(row.name, { row.name = it }, translated("Header-Name"), Modifier.weight(1f))
                                // autofill-ok: header value, not an account password
                                TvField(row.value, { row.value = it }, translated("Wert"), Modifier.weight(1f), secret = true)
                                TvButton(null, Glyph.Minus, description = translated("Entfernen")) { rows.removeAll { it.id == row.id } }
                            }
                            if (row.locked) Text(translated("Den setzt Swiftly selbst."), style = TvTheme.small, color = Theme.warning)
                        }
                    }
                }
                TvButton(translated("Header hinzufügen"), Glyph.Plus) { rows.add(HeaderRow()) }
            }
        }
    }
}

/** Edits the active server's custom headers (Profile -> Server). Mirrors `TVOwnHeadersPage`. */
@Composable
fun TvOwnHeadersPage(app: SwiftlyApplication, close: () -> Unit) {
    val server = app.activeServer()
    val rows = remember { mutableStateListOf<HeaderRow>().apply { addAll(headerRowOut(app.ownHeaders(server))) } }
    var secured by remember { mutableStateOf(de.paulherter.swiftly.rustcore.legacyOwnHeadersCleaned(app.ownHeaders(server))) }
    // The focus starts on the first thing of the page (tvOS sets none, so the system takes the first field), not on "Fertig" at its end.
    val focus = firstFocus()
    val changed = rows.cleaned() != secured
    Box(Modifier.fillMaxSize().background(Theme.reason).verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.width(tvDp(900f)).padding(vertical = tvDp(SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.lg))) {
            Text(translated("Eigene Header"), style = TvTheme.titleLarge, color = Theme.fontText)
            TvAdvanced(rows, expanded = true, page = true, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xl)).focusRequester(focus).focusGroup())
            Row(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xl)), horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                if (changed && server != null) {
                    TvButton(translated("Sichern")) {
                        app.ownHeadersSafe(rows.asJson(), server)
                        secured = de.paulherter.swiftly.rustcore.legacyOwnHeadersCleaned(app.ownHeaders(server))
                        close()
                    }
                }
                TvButton(translated(if (changed) "Abbrechen" else "Fertig")) { close() }
            }
        }
    }
}
