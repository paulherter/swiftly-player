package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import de.paulherter.swiftly.ServerKind
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.UnreadableAccounts
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * The TV twin of `SignInAgainStartContent` (u7-5 prefill r3): the core's start state "an account needs sign-in" shows the
 * core's notice and one focusable row per server, the same state the same way on both devices. A press opens that server's
 * form with the address and user name the core kept (never the password). Stateless: `found` is the core's answer.
 */
@Composable
internal fun TvSignInAgainStartContent(found: UnreadableAccounts, open: (ServerKind, String?, String?) -> Unit) {
    val first = firstFocus()
    Box(Modifier.fillMaxSize().background(Theme.reason), contentAlignment = Alignment.Center) {
        Column(Modifier.width(TvSpec.messageWidth), verticalArrangement = Arrangement.spacedBy(TvSpec.pickerCardSpacing)) {
            // Like the phone: the core's own notice, no extra text of ours.
            found.notice?.let { Text(it, style = TvTheme.body, color = Theme.font) }
            Column(Modifier.padding(top = TvSpec.pickerCardsTop)) {
                found.kinds.forEachIndexed { index, raw ->
                    val kind = ServerKind.from(raw)
                    TvAction(name = kind.displayName, glyph = Glyph.Server, value = found.label,
                             modifier = if (index == 0) Modifier.focusRequester(first) else Modifier) {
                        open(kind, found.addressFor(raw), found.userNameFor(raw))
                    }
                }
            }
        }
    }
}

/** Reads the core's state off the main thread and shows the page; `open` gets the server whose row was pressed. */
@Composable
internal fun TvSignInAgainStart(app: SwiftlyApplication, open: (ServerKind, String?, String?) -> Unit) {
    var found by remember { mutableStateOf<UnreadableAccounts?>(null) }
    LaunchedEffect(Unit) {
        found = try { withContext(Dispatchers.IO) { app.rk.unreadableAccounts() } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    }
    found?.let { TvSignInAgainStartContent(it, open) }
}
