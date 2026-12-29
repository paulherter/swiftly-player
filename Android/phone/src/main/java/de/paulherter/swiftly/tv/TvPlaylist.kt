package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// MARK: Video playlists on TV (mirrors `PlaylistView` on tvOS)

/** A playlist's tile in the grid: the number of the section's entries under the name. */
@Composable
fun TvPlaylistTile(s: CollectionTile, modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    TvTile(s.poster, s.name, playlistCount(s.count), modifier = modifier, focusChanged = focusChanged, perform = perform)
}

/**
 * The playlist page: name, "Abspielen" and the count above the grid, the entries in the playlist's order.
 * "Abspielen" starts the first entry; the player's "Next episode" then walks along the list.
 */
@Composable
fun TvPlaylist(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    val state = remember(target.id, target.role) { PlaylistState(target.id, target.role) }
    val run = rememberCoroutineScope()
    var prepares by remember { mutableStateOf(false) }
    LaunchedEffect(state) { state.load(app.rk) }
    WatchStateChange(app) { state.load(app.rk) }
    val focus = firstFocus(!state.loads)
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        TvGrid(state.items, {}, focus, open, loads = state.loads, withUnderRow = false, header = {
            Column(Modifier.padding(bottom = 10.dp)) {
                Text(target.name, style = TvTheme.rail, color = Theme.fontText, maxLines = 1,
                     modifier = Modifier.padding(top = 48.dp, bottom = tvDp(48f)))
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.sm))) {
                    // Nothing to play yet: no focus (tvOS `.disabled`), the look stays.
                    TvCapsule(translated("Abspielen"), Modifier.focusProperties { canFocus = state.items.isNotEmpty() }, symbol = Glyph.Play) {
                        if (state.items.isEmpty() || prepares) return@TvCapsule
                        prepares = true
                        run.launch {
                            // `finally`: if asking or starting fails, the button must not stay dead.
                            try {
                                val first = try { state.start(app.rk) } catch (e: CancellationException) { throw e } catch (_: Exception) { "" }
                                if (first.isEmpty() || !de.paulherter.swiftly.continueWatchingAsking(app, first))
                                    app.message.value = translated("Der Server hat keine Datei zu diesem Titel.")
                            } finally { prepares = false }
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    if (state.items.isNotEmpty()) Text(playlistCount(state.items.size), style = TvTheme.small, color = Theme.fontVeryQuiet)
                }
                if (state.disrupted) TvDisruption(app, cause = state.cause, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
                else if (!state.loads && state.items.isEmpty())
                    TvEmpty(translated("Hier ist noch nichts"), translated("Sobald in dieser Wiedergabeliste etwas liegt, taucht es hier auf."),
                        symbol = Glyph.Tray, button = translated("Aktualisieren") to { run.launch { state.load(app.rk) } }, buttonModifier = Modifier.focusRequester(focus))
            }
        })
    }
}
