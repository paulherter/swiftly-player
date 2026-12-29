package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Where a tap on the "Neu anmelden nötig" row of `kind` leads: that server's sign-in, no picker (`AccountsPages` does the same for the plus on a card). */
internal fun signInAgainDestination(kind: ServerKind, address: String? = null, user: String? = null) =
    Destination(address?.takeIf { it.isNotEmpty() } ?: "serveraufnahme", kind.displayName, "ServerAufnahme", role = kind.raw, user = user?.takeIf { it.isNotEmpty() })

/** Reads the core's answer off the main thread; `null` until it is there or when reading fails. */
@Composable
internal fun rememberUnreadableAccounts(app: SwiftlyApplication): UnreadableAccounts? =
    rememberUnreadableRead(app).value?.takeIf { it.rows.isNotEmpty() }

/** The same with "not read yet" (`null`) apart from "none" (no rows), for a page that must know before it sets its focus. */
@Composable
internal fun rememberUnreadableRead(app: SwiftlyApplication): State<UnreadableAccounts?> {
    val found = remember { mutableStateOf<UnreadableAccounts?>(null) }
    LaunchedEffect(Unit) {
        found.value = try { withContext(Dispatchers.IO) { app.rk.unreadableAccounts() } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { UnreadableAccounts(null, emptyList()) }
    }
    return found
}

/**
 * Phone: the notice, then one greyed row per server; a tap opens that server's sign-in. Stateless: `found` is the core's
 * answer (`signInRows`, `unreadableNotice`). The notice stays while the rows do (u7-1b: it was
 * hidden for good after the first tap on a row, although nothing was resolved).
 */
@Composable
fun UnreadableAccountsList(found: UnreadableAccounts, signIn: (ServerKind, String?, String?) -> Unit) {
    Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(bottom = DesignTokens.Touch.SPACE_MD.dp)) {
        found.notice?.let { Text(it, style = Theme.small, color = Theme.fontQuiet, modifier = Modifier.padding(bottom = DesignTokens.Touch.SPACE_SM.dp)) }
        found.rows.forEach { row ->
            val kind = ServerKind.from(row.kind)
            Box(Modifier.alpha(0.55f)) {
                ProfileRow(Glyph.Server, kind.displayName, row.under) { signIn(kind, row.address, row.user) }
            }
        }
    }
}

/** Profile list: the core's unreadable accounts, a tap opens that server's sign-in. */
@Composable
fun UnreadableAccountsRows(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val found = rememberUnreadableAccounts(app) ?: return
    UnreadableAccountsList(found) { kind, address, user -> open(signInAgainDestination(kind, address, user)) }
}

/** The start screen (no readable account, so the server picker is the first page): the same notice and rows above it. */
@Composable
fun UnreadableAccountsAtStart(app: SwiftlyApplication, signIn: (ServerKind, String?, String?) -> Unit) {
    val found = rememberUnreadableAccounts(app) ?: return
    UnreadableAccountsList(found, signIn)
}
