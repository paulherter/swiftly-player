package de.paulherter.swiftly.support

import android.app.Activity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.legacySupportKeyStatus
import de.paulherter.swiftly.pressText
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.InputField
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tv.TvButton
import de.paulherter.swiftly.tv.TvField
import de.paulherter.swiftly.tv.TvTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * **The direct build (APK from GitHub) sells nothing and leads to no shop.** Whoever has a supporter
 * key enters it here; it is checked offline (`SupporterKeyCheck`) and a monthly one keeps renewing
 * itself (`SupporterKeyKeeper`). No Billing library, no BILLING permission.
 *
 * The contact comes from `DirectSupport` in the package's SupportKeyKit; the test
 * `SupporterKeyCheckTest` compares it.
 */
object FlavorSupport {
    /** `DirectSupport.contactEmail`. */
    const val CONTACT = "info@swiftlyplayer.com"

    fun channel(app: SwiftlyApplication, support: Support): SupportChannel = DirectChannel(keeper(app, support))

    /** The keeper on top of the app's records (`support.key`, `support.keyChecked`). */
    private fun keeper(app: SwiftlyApplication, support: Support) = SupporterKeyKeeper(
        storage = object : SupporterKeyKeeper.Storage {
            override fun get(key: String): String? = app.store.rememberValue(key)?.takeIf { it.isNotEmpty() }
            override fun set(key: String, value: String?) = app.store.remember(key, value.orEmpty())
        },
        sink = object : SupporterKeyKeeper.Sink {
            // The renewal runs on a background thread; state and records change on the main thread.
            private val main = android.os.Handler(android.os.Looper.getMainLooper())
            override fun grant(license: SupporterKeyCheck.License, fresh: Boolean) {
                val status = legacySupportKeyStatus(license.issuedAtMs)
                main.post { support.becameSupporter(status, fresh = fresh, plan = license.plan, end = license.expiresAtMs?.let { it / 1000 }) }
            }
            override fun withdraw() { main.post { if (!de.paulherter.swiftly.share.Share.holds(app)) support.keyStatusGone() } }
            override fun mayTouchStatus(): Boolean = support.source.value.let { it.isEmpty() || it == "key" }
        })

    /** The stored key while it counts (`Share`: this device connects others with it). */
    fun countingKey(app: SwiftlyApplication): String? = (app.support.channel as? DirectChannel)?.keeper?.let { keeper ->
        keeper.storedKey?.takeIf { keeper.license?.isActive(System.currentTimeMillis()) == true }
    }

    /** Checks a key; on success stores it, the status and the plan, and asks for the thanks. */
    private fun activate(app: SwiftlyApplication, text: String): Boolean {
        val result = (app.support.channel as? DirectChannel)?.keeper?.activate(text) ?: return false
        if (result !is SupporterKeyCheck.Result.Valid) {
            Support.log("Schluessel abgelehnt: ${(result as SupporterKeyCheck.Result.Invalid).failure}")
            return false
        }
        return true
    }

    /** "Swiftly unterstützen": the code for the phone with the purchase, and small under it the key field. Without the codes the field alone, under its own heading. */
    @Composable
    fun PhoneSheetBody(app: SwiftlyApplication, close: () -> Unit) = de.paulherter.swiftly.share.Share.CodeBody(app, close) { KeyField(app, close) }

    @Composable
    private fun KeyField(app: SwiftlyApplication, close: () -> Unit) {
        var key by remember { mutableStateOf("") }
        var refused by remember { mutableStateOf(false) }
        var checking by remember { mutableStateOf(false) }
        val context = LocalContext.current
        suspend fun check() {
            if (checking || key.isBlank()) return
            checking = true
            val ok = withContext(Dispatchers.Default) { activate(app, key) }
            checking = false
            if (ok) close() else refused = true
        }
        var go by remember { mutableStateOf(0) }
        LaunchedEffect(go) { if (go > 0) check() }
        Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = 12.dp),
               verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (app.support.byCode) Text(translated("Unterstützer-Schlüssel"), style = Theme.body, color = Theme.fontQuiet)
            InputField(key, { key = it; refused = false }, Glyph.Keys, "SS2-…", completion = { go += 1 })
            if (refused) Text(translated("Dieser Schlüssel passt nicht. Prüf ihn auf Tippfehler und versuch es noch einmal."),
                              style = Theme.small, color = Theme.error)
            PrimaryButton(translated("Aktivieren"), released = key.isNotBlank() && !checking, lockedArea = Theme.raised) { go += 1 }
            Row(Modifier.align(Alignment.CenterHorizontally), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(translated("Schlüssel verloren? Schreib uns an"), style = Theme.small, color = Theme.fontVeryQuiet)
                Text(CONTACT, style = Theme.small, color = Theme.accent,
                     modifier = Modifier.pressText { app.addressOpen(context, "mailto:$CONTACT") })
            }
        }
    }

    /** The key field on TV, typed with the remote's keyboard. */
    @Composable
    fun TvAskBody(app: SwiftlyApplication, close: () -> Unit, first: FocusRequester, extra: @Composable () -> Unit) {
        var key by remember { mutableStateOf("") }
        var refused by remember { mutableStateOf(false) }
        val submit = { if (key.isNotBlank()) { if (activate(app, key)) close() else refused = true } }
        de.paulherter.swiftly.tv.TvSupportColumn {
        Column(Modifier.width(de.paulherter.swiftly.tv.GrowColumn).padding(top = 18.dp, start = 10.dp, end = 10.dp)) {
            Text(translated("Unterstützer-Schlüssel"), style = TvTheme.titleLarge, color = Theme.font)
            TvField(key, { key = it; refused = false }, "SS2-…", Modifier.padding(top = 24.dp).widthIn(max = 620.dp).focusRequester(first),
                    imeAction = ImeAction.Done, keyboardAction = submit)
            if (refused) Text(translated("Dieser Schlüssel passt nicht. Prüf ihn auf Tippfehler und versuch es noch einmal."),
                              style = TvTheme.body, color = Theme.error, modifier = Modifier.padding(top = 10.dp))
            Row(Modifier.padding(top = 24.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                TvButton(translated("Aktivieren"), released = key.isNotBlank(), perform = submit)
                TvButton(translated("Abbrechen"), perform = close)
            }
            Text("${translated("Schlüssel verloren? Schreib uns an")} $CONTACT", style = TvTheme.small, color = Theme.fontVeryQuiet,
                 modifier = Modifier.padding(top = 20.dp))
        }
        extra()
        }
    }
}

/**
 * Always there, nothing to buy in the app. At every start and return to the front it applies the
 * stored key's expiry and, when due, asks the licence service for the renewed monthly key (a background
 * thread; the answer is only the licence number's state).
 */
private class DirectChannel(val keeper: SupporterKeyKeeper) : SupportChannel {
    private val yes = mutableStateOf(true)
    private val none = mutableStateOf<List<TipOffer>>(emptyList())
    override val available: State<Boolean> get() = yes
    override val keyEntry = "Unterstützer-Schlüssel"
    override val offers: State<List<TipOffer>> get() = none
    override val plans: State<List<PlanOffer>> = androidx.compose.runtime.mutableStateOf(emptyList())
    private val main = android.os.Handler(android.os.Looper.getMainLooper())
    private val running = java.util.concurrent.atomic.AtomicBoolean(false)

    override fun connect() {
        runCatching { keeper.applyExpiry() }.onFailure { Support.log("Schluessel: $it") }
        if (!running.compareAndSet(false, true)) return
        Thread {
            try {
                val outcome = keeper.refreshIfDue()
                if (outcome != SupporterKeyKeeper.Refresh.NotDue) Support.log("Schluessel erneuert: $outcome")
            } catch (e: Exception) { Support.log("Schluessel erneuern: $e") } finally { running.set(false) }
        }.start()
    }
    override fun refresh() = connect()
    override fun buy(activity: Activity, productId: String) {}
}
