package de.paulherter.swiftly.tv

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.Offering
import de.paulherter.swiftly.SheetRequest
import de.paulherter.swiftly.SharedGroup
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.takeoverIcon
import de.paulherter.swiftly.werWatch
import de.paulherter.swiftly.stateTextOf
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Watch together on TV (tvOS `TVSharedPanel`): the words, what applies and the buttons in the middle of the screen, Back closes.
//
// No name field: nobody types a name with a remote, so the group is called "Filmabend" like the
// phone default (empty -> package default).

/** The panels outlive the page that opens them, and so do their callbacks. */
private val panelRun = MainScope()

/** A panel in the middle whose content brings its own words, rows and buttons. */
private fun sharedPanel(app: SwiftlyApplication, content: @Composable ColumnScope.(close: () -> Unit, start: FocusRequester) -> Unit) {
    app.sheet.value = SheetRequest("", emptyList(), null, tvPlace = TvPanelPlace.Center, content = { close ->
        val start = remember { FocusRequester() }
        var inside by remember { mutableStateOf(false) }
        // Ask until the focus is inside: over the player, the closing settings sheet can still hold it for a moment.
        LaunchedEffect(Unit) {
            delay(TvTheme.focusDeadline)
            repeat(12) { if (inside) return@LaunchedEffect; runCatching { start.requestFocus() }; delay(80) }
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = tvDp(space.sm), vertical = tvDp(space.xs)).onFocusChanged { inside = it.hasFocus }, horizontalAlignment = Alignment.CenterHorizontally,
               verticalArrangement = Arrangement.spacedBy(tvDp(space.lg))) { content(close, start) }
    }) {}
}

private val space = SwiftlyTokens.TV.Spacing

@Composable
private fun SharedHeader(title: String, under: String?) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(tvDp(space.xs))) {
        Text(title, style = TvTheme.subpageTitle, color = Theme.fontText, textAlign = TextAlign.Center, modifier = Modifier.semantics { heading() })
        // Titles and names from the server, shown as they are.
        if (!under.isNullOrEmpty()) Text(under, style = TvTheme.small, color = Theme.fontQuiet, textAlign = TextAlign.Center)
    }
}

/** The action with the focus and "Abbrechen" beside it (tvOS `ActionPair`). */
@Composable
private fun SharedButtons(action: String, start: FocusRequester, close: () -> Unit, perform: () -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(tvDp(space.md))) {
        TvButton(action, modifier = Modifier.focusRequester(start)) { perform(); close() }
        TvButton(translated("Abbrechen"), perform = close)
    }
}

/** "Gemeinsam schauen": the title, what applies, then "Gruppe öffnen". */
fun tvCreateOpen(app: SwiftlyApplication, titleIdentifier: String, titleLine: String) = sharedPanel(app) { close, start ->
    SharedHeader(translated("Gemeinsam schauen"), titleLine)
    Text(translated("Alle auf deinem Server sehen die Gruppe und können mit einsteigen. Pause und Springen gelten dann für alle."),
         style = TvTheme.small, color = Theme.fontQuiet)
    SharedButtons(translated("Gruppe öffnen"), start, close) {
        panelRun.launch { withContext(Dispatchers.IO) { app.rk.syncPlayCreate("", titleIdentifier).await() } }
    }
}

/** Joining a group: its name, who is watching, the state, what applies. */
fun tvJoinOpen(app: SwiftlyApplication, g: SharedGroup) = sharedPanel(app) { close, start ->
    SharedHeader(g.name, werWatch(g))
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(tvDp(space.xs))) {
        stateTextOf(g.condition)?.let { Text(it, style = TvTheme.small, color = Theme.accent) }
        Text(translated("Pause und Springen gelten für alle."), style = TvTheme.small, color = Theme.fontVeryQuiet, textAlign = TextAlign.Center)
    }
    SharedButtons(translated("Beitreten"), start, close) { join(app, g) }
}

private fun join(app: SwiftlyApplication, g: SharedGroup) {
    panelRun.launch { withContext(Dispatchers.IO) { app.rk.syncPlayJoin(g.id).await() } }
}

/** "Läuft gerade": other devices first, then the groups; each row says at its end what a press does. */
fun tvSelectionOpen(app: SwiftlyApplication, continueWatching: (Offering) -> Unit) {
    val offerings = app.offerings.value
    val groups = app.gemeinsam.value.openGroups
    sharedPanel(app) { close, start ->
        // A press may open the next panel right away; then the focus stays there and nothing is closed.
        val press = { perform: () -> Unit ->
            val mine = app.sheet.value
            perform()
            if (app.sheet.value === mine) close()
        }
        Text(translated("Läuft gerade"), style = TvTheme.subpageTitle, color = Theme.fontText, modifier = Modifier.semantics { heading() })
        Column(Modifier.weight(1f, fill = false).heightIn(max = 300.dp).verticalScroll(rememberScrollState()).padding(horizontal = 6.dp, vertical = 2.dp),
               verticalArrangement = Arrangement.spacedBy(tvDp(space.sm))) {
            offerings.forEachIndexed { i, o ->
                SharedRow(takeoverIcon(o.art), o.device ?: translated("Gerät"), o.titleLine, translated("Hier weiterschauen"),
                          if (i == 0) Modifier.focusRequester(start) else Modifier) { press { continueWatching(o) } }
            }
            groups.forEachIndexed { i, g ->
                SharedRow(Glyph.ClusterFilled, g.name, werWatch(g), translated("Beitreten"),
                          if (i == 0 && offerings.isEmpty()) Modifier.focusRequester(start) else Modifier) { press { join(app, g) } }
            }
        }
        SharedCapsule(Modifier, close) { ink -> Text(translated("Abbrechen"), style = TvTheme.button, color = ink, maxLines = 1) }
    }
}

/** A device or a group of the picker (tvOS `row`): the badge's capsule with the word for the press at its end. */
@Composable
private fun SharedRow(glyph: Glyph, title: String, under: String?, action: String, modifier: Modifier, perform: () -> Unit) =
    SharedCapsule(modifier.fillMaxWidth(), perform, Modifier.fillMaxWidth().height(44.dp)) { ink ->
        Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { Symbol(glyph, 14.dp, color = ink, strength = Strength.Medium) }
        Column(Modifier.weight(1f)) {
            Text(title, style = TvTheme.button, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!under.isNullOrEmpty()) Text(under, style = TvTheme.small, color = ink.copy(alpha = 0.75f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(action, style = TvTheme.small.copy(fontWeight = FontWeight.SemiBold), color = ink, maxLines = 1)
    }

/** The badge of another device (tvOS `.tvBadge(otherDevice: true)`): a tint of the accent at rest, white in focus. */
@Composable
private fun SharedCapsule(modifier: Modifier, perform: () -> Unit, surface: Modifier = Modifier.height(32.dp), content: @Composable RowScope.(ink: Color) -> Unit) {
    FocusArea(modifier, magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        Row(surface.clip(RoundedCornerShape(50)).background(Theme.reason)
                .background(if (focus) TvTheme.focusWhite else Theme.accent.copy(alpha = 0.18f)).padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            content(if (focus) Theme.reason else Theme.accent)
        }
    }
}

/**
 * Mirrors `ReturnPathStrip`: "Filmabend verlassen · Wieder beitreten", shown for eight seconds.
 *
 * Takes focus on TV: the strip appears after the player closes, exactly when focus has just
 * returned to the trigger. It takes focus (OK rejoins) and hands it back to the trigger when it
 * disappears (`FocusRemember.postPlayer`). Without focus the button could not be reached with a
 * remote.
 */
@Composable
fun TvReturnPathStrip(app: SwiftlyApplication) {
    val name = app.gemeinsam.value.lastLeave
    val remembered = remember { arrayOfNulls<String>(1) }
    if (name != null) remembered[0] = name
    val button = remember { FocusRequester() }
    var hasFocus by remember { mutableStateOf(false) }
    val run = rememberCoroutineScope()
    LaunchedEffect(name != null) {
        if (name != null) {
            // After `FocusRemember.playerTo`, otherwise that would grab focus again right away.
            delay(TvTheme.focusDeadline * 3)
            repeat(4) { if (button.findsTarget()) return@LaunchedEffect; delay(TvTheme.focusDeadline) }
        } else if (hasFocus) {
            FocusRemember.postPlayer?.let { runCatching { it.requestFocus() } }
        }
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(name != null, enter = fadeIn(tween(220)), exit = fadeOut(tween(220))) {
            Row(Modifier.padding(bottom = TvTheme.edgeTop).clip(RoundedCornerShape(50)).background(Theme.raised)
                    .padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(translated("%@ verlassen", remembered[0].orEmpty()), style = TvTheme.body, color = Theme.fontText,
                     maxLines = 1, overflow = TextOverflow.Ellipsis)
                FocusArea(Modifier.focusRequester(button).onFocusChanged { hasFocus = it.hasFocus }, magnifier = TvTheme.focusPillMagnifier,
                    perform = { run.launch { withContext(Dispatchers.IO) { app.rk.syncPlayAgainJoin().await() } } }) { focus ->
                    // The badge of another device (tvOS `.tvBadge(otherDevice: true)`), as in the top bar: 64 pt high, a tint of the accent at rest.
                    Box(Modifier.height(32.dp).clip(RoundedCornerShape(50)).background(Theme.reason)
                            .background(if (focus) TvTheme.focusWhite else Theme.accent.copy(alpha = 0.18f)).padding(horizontal = 12.dp),
                        contentAlignment = Alignment.Center) {
                        Text(translated("Wieder beitreten"), style = TvTheme.button, color = if (focus) Theme.reason else Theme.accent, maxLines = 1)
                    }
                }
            }
        }
    }
}
