package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyFieldKind
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlySwitcher
import de.paulherter.swiftly.design.parts.SwiftlySwitcherMode
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import de.paulherter.swiftly.design.parts.swiftlyShake
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray

/**
 * Mirrors `LoginView` in `Sources/Shared/RootView.swift`: name and password, quick connect below, on the form frame.
 *
 * `moreAccount`: the same page for a second account on the connected server. Back at the top (the subpage's arrow and title
 * "Konto hinzufügen"), nothing at the bottom: two ways back would be one too many. At the root, "Anderer Server" stays in the
 * dock. The running session stays until the new one is up.
 */
@Composable
fun LoginPage(app: SwiftlyApplication, serverName: String, version: String,
                 otherServer: () -> Unit, moreAccount: Boolean = false, signedIn: () -> Unit) {
    var user by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var running by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var quick by remember { mutableStateOf(false) }
    var jumpUser by remember { mutableIntStateOf(0) }
    var jumpPassword by remember { mutableIntStateOf(0) }
    /** Grows with every refused sign-in, so the password field shakes again (the core's `shake` on iOS). */
    var shake by remember { mutableIntStateOf(0) }
    val scope = rememberCoroutineScope()
    var knownOnes by remember { mutableStateOf<List<Triple<String, String, String?>>>(emptyList()) }
    LaunchedEffect(Unit) {
        knownOnes = runCatching {
            JSONArray(withContext(Dispatchers.IO) { app.rk.publicUser(false).await() }).let { a ->
                (0 until a.length()).map { a.getJSONObject(it) }.map { Triple(it.getString("kennung"), it.getString("name"), it.fieldText("bild")) }
            }
        }.getOrDefault(emptyList())
        // With exactly one account there is nothing to choose; making the user type the name anyway is a hurdle with no purpose.
        if (knownOnes.size == 1 && user.isEmpty()) user = knownOnes[0].second
    }

    if (quick) {
        QuickConnectLogin(app, newServer = false, back = { quick = false }) { session ->
            app.sessionRecord(session)
            signedIn()
        }
        return
    }

    fun signIn() {
        // An empty tap is never dead: the cursor jumps to what is missing.
        if (user.isBlank()) { jumpUser += 1; return }
        if (running) return
        running = true; error = null
        scope.launch {
            try {
                val session = withContext(Dispatchers.IO) { app.rk.signIn(user, password).await() }
                app.sessionRecord(session)
                signedIn()
            } catch (e: Throwable) {
                error = errorString(app, e); shake += 1
                if (password.isEmpty()) jumpPassword += 1
            } finally { running = false }
        }
    }

    val kind = if (moreAccount) ServerKind.from(app.kind()) else ServerKind.Jellyfin
    Subpage(app, form = if (moreAccount) translated("Konto hinzufügen") else null, back = if (moreAccount) otherServer else null,
            dock = {
                LoginDock.Primary(translated("Anmelden"), busy = running) { signIn() }
                // At the root only: the way to another server.
                if (!moreAccount) LoginDock.Quiet(translated("Anderer Server")) { otherServer() }
            }) {
        KindPill(kind)
        // "Another account" on a connected Emby is this page too; the first sign-in on it is always Jellyfin.
        SwiftlyLoginTitle(serverName, Modifier.padding(top = SwiftlyTokens.Spacing.blockGap.dp),
                          line = if (version.isNotEmpty()) translated("Verbunden · %@ %@", kind.displayName, version) else null, look = AppLogin.look)
        if (knownOnes.isNotEmpty()) SwiftlySwitcher(
            SwiftlySwitcherMode.Screen, knownOnes.map { (id, name, image) -> SwiftlySwitcherPerson(id, name, image = image, active = user == name) },
            Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp), accent = Theme.accent, line = Theme.line,
            pick = { id -> knownOnes.firstOrNull { it.first == id }?.let { user = it.second } })
        LoginField(user, { user = it }, Glyph.Person, translated("Benutzername"), SwiftlyFieldKind.Username, focus = jumpUser,
                   modifier = Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp))
        LoginField(password, { password = it }, Glyph.Padlock, translated("Passwort"), SwiftlyFieldKind.Password, secret = true, focus = jumpPassword,
                   enabled = !running, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.md.dp).swiftlyShake(shake)) { signIn() }
        // `error`, not `warning`: a rejected sign-in went wrong.
        SwiftlyLoginText(error, SwiftlyLoginTextRole.Error, look = AppLogin.look)
        // Always there, as on iOS, which does not ask beforehand whether the server supports it; if it says no, that shows on the
        // quick-connect page. Only where the server has it: Emby has no Quick Connect.
        if (!moreAccount || app.can("quickConnect")) Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) {
            LoginDock.Quiet(translated("Mit Quick Connect anmelden"), accent = true) { quick = true }
        }
    }
}
