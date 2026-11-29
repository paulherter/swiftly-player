package de.paulherter.swiftly

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** What the app opens on, decided from the core's start state (u7-5 round 2); the same decision on every start. */
enum class StartPhase { Main, SignInAgain, FirstRun }

/** `signedIn`: an account could be used; `needsSignIn`: the core's start state names servers that need a new sign-in. */
internal fun startPhaseFor(signedIn: Boolean, needsSignIn: Boolean): StartPhase = when {
    signedIn -> StartPhase.Main
    needsSignIn -> StartPhase.SignInAgain
    else -> StartPhase.FirstRun
}

/** The accounts page of "an account needs sign-in": the core's notice, one row per server; a tap opens that server's sign-in. */
@Composable
internal fun SignInAgainStartContent(found: UnreadableAccounts, insets: WindowInsets = WindowInsets.statusBars, open: (ServerKind, String?, String?) -> Unit) {
    // The same notice and rows as the profile list (`UnreadableAccountsList`), so one piece serves both pages.
    Column(Modifier.fillMaxWidth().windowInsetsPadding(insets).padding(top = 8.dp)) { UnreadableAccountsList(found, open) }
}

/** Reads the core's state off the main thread and shows the page; `open` gets the server whose row was tapped. */
@Composable
internal fun SignInAgainStart(app: SwiftlyApplication, open: (ServerKind, String?, String?) -> Unit) {
    var found by remember { mutableStateOf<UnreadableAccounts?>(null) }
    LaunchedEffect(Unit) {
        found = try { withContext(Dispatchers.IO) { app.rk.unreadableAccounts() } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    }
    found?.let { SignInAgainStartContent(it, open = open) }
}

/** Whether the token check of a page's 401 is due for `active`: once per account, so a second account that is revoked too is not left on "Sign-in refused". */
internal val revokedCheckDueFor: (String?, String) -> Boolean = { lastChecked, active -> active.isNotEmpty() && lastChecked != active }
