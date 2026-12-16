package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyAskDialog
import de.paulherter.swiftly.design.parts.SwiftlyFieldKind
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import de.paulherter.swiftly.design.parts.SwiftlySwitcher
import de.paulherter.swiftly.design.parts.SwiftlySwitcherMode
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated

/**
 * Mirrors `EmbySignInView` (with `AppModel.embyCheck` / `embySignIn`): **the Jellyfin way, two steps
 * on one page.** An address, then name and password, with the accounts the server shows as pictures.
 * Built from the same parts as `ServerPage` and `LoginPage` and differs only in what it says.
 * Without Quick Connect (Emby has none) and without "Zuletzt verbunden" (the picker is the way back).
 *
 * One page instead of two: the header stays, only the column changes, so the arrow at the top
 * always goes one step back, not out of the flow by surprise.
 *
 * - `address`: a known server's address (the plus on its card); checked at once.
 * - `useJellyfin`: only offered when an address answers as Jellyfin.
 */
@Composable
fun EmbySignInPage(app: SwiftlyApplication, address: String?, finished: () -> Unit, back: () -> Unit,
                   useJellyfin: ((String) -> Unit)? = null, userName: String? = null) {
    val scope = rememberCoroutineScope()
    val model = remember { EmbySignInModel(app, scope, address, finished, back, userName) }
    val headers = rememberHeaderRow()

    LaunchedEffect(Unit) { if (address != null) model.check(headers) }
    DisposableEffect(Unit) { onDispose { model.dispose() } }
    BackHandler(enabled = model.server != null) { model.goBack() }
    BackHandler(model.insecure != null) { model.insecureAnswer(false) }

    val found = model.server
    Box(Modifier.fillMaxSize()) {
        // One page, the frame stays and only its content changes: the arrow at the top always goes one step back.
        Subpage(app, form = translated("Mit Emby anmelden"), back = { model.goBack() }, dock = {
            if (found == null) LoginDock.Primary(translated("Verbinden"), busy = model.checking, enabled = model.address.isNotBlank()) { model.check(headers) }
            else LoginDock.Primary(translated("Anmelden"), busy = model.signingIn, enabled = model.user.isNotEmpty()) { model.signIn() }
        }) {
            KindPill(ServerKind.Emby)
            if (found == null) AddressStep(model.address, { model.address = it; model.problem = null }, headers, model.checking,
                                           model.problem, { model.check(headers) }, useJellyfin)
            else SignInStep(found.first, found.second, model.users.orEmpty(), model.user,
                            { model.user = it; model.signInError = null }, model.password,
                            { model.password = it }, model.signingIn, model.signInError) { model.signIn() }
        }
        model.insecure?.let {
            SwiftlyAskDialog(title = it.question, cancel = it.decline, confirm = it.allow, text = it.detail.ifEmpty { null }, look = AppLogin.look,
                             buttons = AppLogin.buttons, onCancel = { model.insecureAnswer(false) }, onConfirm = { model.insecureAnswer(true) })
        }
    }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.AddressStep(
    address: String, change: (String) -> Unit, headers: androidx.compose.runtime.snapshots.SnapshotStateList<HeaderRow>,
    checking: Boolean, problem: EmbyProblem?, check: () -> Unit, useJellyfin: ((String) -> Unit)?) {
    SwiftlyLoginTitle(translated("Wo steht dein Emby-Server?"), Modifier.padding(top = SwiftlyTokens.Spacing.blockGap.dp), look = AppLogin.look)
    LoginField(address, { if (!checking) change(it) }, Glyph.Globe, translated("emby.beispiel.de"), address = true, enabled = !checking,
               modifier = Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp)) { check() }
    SwiftlyLoginText(translated("https:// kannst du weglassen."), SwiftlyLoginTextRole.Note, Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp), AppLogin.look)
    AdvancedSection(headers, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp))
    when (problem) {
        null -> {}
        // The same card as everywhere a server does not answer: one sentence for one situation.
        is EmbyProblem.Unreachable -> SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp), SwiftlyStatusPlacement.Card,
            symbol = AppLogin.glyph(Glyph.WlanDisruption), title = problem.address,
            text = translated("%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?", problem.address), look = AppLogin.status)
        is EmbyProblem.NotEmby -> {
            SwiftlyLoginText(if (problem.found != null) translated("Unter der Adresse läuft %@, kein Emby.", problem.found)
                             else translated("Unter der Adresse antwortet etwas, aber kein Emby."), SwiftlyLoginTextRole.Error, look = AppLogin.look)
            // Jellyfin and Emby share their roots and answer alike: whoever typed the address of a Jellyfin server here only picked the wrong card.
            if (useJellyfin != null && problem.found == ServerKind.Jellyfin.displayName)
                Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { LoginDock.Secondary(translated("Mit Jellyfin weiter")) { useJellyfin(address) } }
        }
        is EmbyProblem.Other -> SwiftlyLoginText(problem.message, SwiftlyLoginTextRole.Error, look = AppLogin.look)
    }
}

@Composable
private fun androidx.compose.foundation.layout.ColumnScope.SignInStep(
    serverName: String, version: String, users: List<EmbyUser>, user: String, userChange: (String) -> Unit,
    password: String, passwordChange: (String) -> Unit, signingIn: Boolean, error: String?, signIn: () -> Unit) {
    // The accent dot of the old header is the card's "answered": the name is the place, the line says it is connected.
    SwiftlyLoginTitle(serverName, Modifier.padding(top = SwiftlyTokens.Spacing.blockGap.dp),
                      line = translated("Verbunden · Emby %@", version), look = AppLogin.look)
    if (users.isNotEmpty()) SwiftlySwitcher(
        SwiftlySwitcherMode.Screen, users.map { SwiftlySwitcherPerson(it.id, it.name, image = it.image, active = user == it.name) },
        Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp), pick = { id -> users.firstOrNull { it.id == id }?.let { userChange(it.name) } })
    LoginField(user, userChange, Glyph.Person, translated("Benutzername"), SwiftlyFieldKind.Username, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp))
    LoginField(password, passwordChange, Glyph.Padlock, translated("Passwort"), SwiftlyFieldKind.Password, secret = true, enabled = !signingIn,
               modifier = Modifier.padding(top = SwiftlyTokens.Spacing.md.dp)) { signIn() }
    SwiftlyLoginText(error, SwiftlyLoginTextRole.Error, look = AppLogin.look)
}
