package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyAskDialog
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Mirrors `ConnectView` in `Sources/Shared/RootView.swift`.
 *
 * `back`: reached through the kind picker. Then a subpage with its arrow back to the picker and
 * "Mit Jellyfin anmelden" on top, and the app icon stands over the question where the wordmark stood before.
 * `presetAddress`: an address another page already knows (Emby found a Jellyfin there).
 */
@Composable
fun ServerPage(app: SwiftlyApplication, back: (() -> Unit)? = null, presetAddress: String? = null,
               connected: (String, String) -> Unit) {
    var address by remember { mutableStateOf(presetAddress ?: app.store.lastServer ?: "") }
    var running by remember { mutableStateOf(false) }
    /** The running check; only it may take effect. A changed address cancels it. */
    var verification by remember { mutableStateOf<Job?>(null) }
    // After a revoked sign-in this says why the server choice is shown again.
    var error by remember { mutableStateOf<String?>(app.loginHint.value.also { app.loginHint.value = null }) }
    val scope = rememberCoroutineScope()
    /** "Advanced": custom headers for a service in front of the server. */
    val headers = rememberHeaderRow()
    val found = rememberFoundServers(app)
    /** The core's `InsecureServer` question while it waits for the answer. */
    var ask by remember { mutableStateOf<InsecureAsk?>(null) }

    fun linkUp() {
        if (address.isBlank() || running) return
        running = true; error = null
        val checked = address
        verification = scope.launch {
            try {
                val json = withContext(Dispatchers.IO) { app.rk.linkUp(checked, headers.asJson()).await() }
                val answer = JSONObject(json)
                InsecureAsk.from(answer)?.let { ask = it; return@launch }
                // Store only now: for an address where nothing answers, nothing is left behind.
                if (headers.isNotEmpty()) app.storeOwnHeaders()
                app.store.lastServer = checked
                connected(answer.getString("name"), answer.getString("version"))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                error = errorString(app, e)
            } finally {
                // A cancelled check already releases the form in `addressChange`.
                if (verification == coroutineContext[Job]) running = false
            }
        }
    }

    /** Like `AppModel.addressChanged` on Apple: changing the address during the check cancels it. */
    fun addressChange(new: String) {
        if (new != address && running) {
            verification?.cancel(); verification = null; running = false; error = null
        }
        address = new
    }

    /** Allow checks the address again (now over http); cancel shows the first reason on the address step. */
    fun insecureAnswer(allow: Boolean) {
        val q = ask ?: return
        ask = null
        app.rk.insecureAnswer(q.address, allow)
        if (allow) linkUp() else error = q.error.ifEmpty { null }
    }

    BackHandler(ask != null) { insecureAnswer(false) }
    Box(Modifier.fillMaxSize()) {
        Subpage(app, form = if (back != null) translated("Mit Jellyfin anmelden") else null, back = back,
                dock = { LoginDock.Primary(translated("Verbinden"), busy = running, enabled = address.isNotBlank()) { linkUp() } }) {
            if (back == null) AppIconMark(72.dp)
            KindPill(ServerKind.Jellyfin)
            SwiftlyLoginTitle(translated("Wo steht dein Jellyfin-Server?"), Modifier.padding(top = SwiftlyTokens.Spacing.blockGap.dp), look = AppLogin.look)
            LoginField(address, { addressChange(it) }, Glyph.Globe, "jellyfin.beispiel.de", address = true,
                       modifier = Modifier.padding(top = SwiftlyTokens.Spacing.cardGap.dp)) { linkUp() }
            // `error`, not `warning`: the connection failed, it is not waiting.
            SwiftlyLoginText(error, SwiftlyLoginTextRole.Error, look = AppLogin.look)
            if (presetAddress == null) SwiftlyLoginText(translated("https:// kannst du weglassen. Du bleibst auch beim anderen Server angemeldet."),
                                                         SwiftlyLoginTextRole.Note, Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp), AppLogin.look)
            AdvancedSection(headers, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp))
            FoundServers(found) { addressChange(it.address); linkUp() }
        }
        ask?.let {
            SwiftlyAskDialog(title = it.question, cancel = it.decline, confirm = it.allow, text = it.detail.ifEmpty { null }, look = AppLogin.look,
                             buttons = AppLogin.buttons, onCancel = { insecureAnswer(false) }, onConfirm = { insecureAnswer(true) })
        }
    }
}

/** A Jellyfin server that answered on the local network; see `ServerDiscovery` in the package. */
data class FoundServer(val name: String, val address: String, val short: String)

/**
 * Mirrors `.serverSearch` on Apple: the servers on the local network, while the page is shown.
 * One round after another in the core, which merges and sorts; leaving the page ends the loop.
 * `except`: addresses the page already offers some other way.
 */
@Composable
fun rememberFoundServers(app: SwiftlyApplication, except: List<String> = emptyList()): List<FoundServer> {
    var found by remember { mutableStateOf(emptyList<FoundServer>()) }
    LaunchedEffect(except) {
        val taken = JSONArray(except).toString()
        val pause = app.rk.serverSearchPause().toLong()
        var known = "[]"
        while (true) {
            known = withContext(Dispatchers.IO) { app.rk.serverSearch(known, taken).await() }
            val list = JSONArray(known)
            found = (0 until list.length()).map { i ->
                list.getJSONObject(i).let { FoundServer(it.getString("name"), it.getString("adresse"), it.getString("kurz")) }
            }
            delay(pause)
        }
    }
    return found
}

/**
 * Mirrors `FoundServersSection`: the servers that answered, as rows of a group (`SwiftlyRow` navigation: server icon, name, the
 * address under it, the arrow). Nothing while no server has answered, so a network without one shows the page as before.
 */
@Composable
fun FoundServers(found: List<FoundServer>, modifier: Modifier = Modifier, pick: (FoundServer) -> Unit) {
    if (found.isEmpty()) return
    SettingGroup(translated("Im Netzwerk gefunden")) {
        found.forEach { server ->
            SwiftlyRow(SwiftlyRowMode.Navigation, server.name, modifier, icon = AppRow.icon(Glyph.Server), under = server.short,
                       look = AppRow.look, action = { pick(server) })
        }
    }
}
