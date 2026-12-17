package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import de.paulherter.swiftly.KernRules
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.offset
import androidx.compose.animation.core.tween
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.AccountSwitchTransition
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

/**
 * **When the profile picker opens, and how large it draws.** Mirrors `ProfilePickerRule` (tvOS).
 * The decision is made once per process (`decide`), so a return from the background, a switch or a
 * sign-in cannot bring it up. The picker's switch and the row in Profile > Konto read the same key;
 * unset means on. Asks with a single account too.
 */
object ProfilePickerRule {
    const val key = "askProfileAtLaunch"
    private const val minimum = 1
    private var decided: Boolean? = null

    fun asks(app: SwiftlyApplication): Boolean = app.store.rememberValue(key) != "0"
    fun set(app: SwiftlyApplication, on: Boolean) = app.store.remember(key, if (on) "1" else "0")

    /** All accounts of all servers, with the server host. */
    fun accounts(app: SwiftlyApplication): List<Entry> {
        val bundle = app.store.accounts ?: return emptyList()
        val cards = runCatching { JSONArray(KernRules.bundleOverview(bundle)) }.getOrNull() ?: return emptyList()
        return (0 until cards.length()).flatMap { i ->
            val card = cards.getJSONObject(i)
            val list = card.optJSONArray("konten") ?: JSONArray()
            (0 until list.length()).map { list.getJSONObject(it) }.map { a ->
                Entry(a.optString("kennung"), a.optString("name"), a.optString("bild").ifEmpty { null },
                      serverName(app, card.optString("adresse"), card.optString("host")), a.optBoolean("aktiv"))
            }
        }
    }

    class Entry(val id: String, val name: String, val image: String?, val server: String, val active: Boolean)

    /** `Session` has no server name: what the server reported is kept per address, else the host. */
    private fun serverName(app: SwiftlyApplication, address: String, host: String): String =
        app.store.rememberValue("serverNamenCache|" + address.lowercase())?.takeIf { it.isNotEmpty() } ?: host

    fun remember(app: SwiftlyApplication, name: String?) {
        val address = app.activeServer() ?: return
        val host = runCatching { java.net.URI(address).host }.getOrNull()
        if (name.isNullOrEmpty() || name == host) return
        val k = "serverNamenCache|" + address.lowercase()
        if (app.store.rememberValue(k) != name) app.store.remember(k, name)
    }

    /** Evaluated on the first call in this process; later calls return the same answer. */
    fun opensAtLaunch(app: SwiftlyApplication, ready: Boolean): Boolean {
        decided?.let { return it }
        val now = ready && app.deepLink.value == null && accounts(app).size >= minimum && asks(app)
        decided = now
        return now
    }

    /** Once a profile is chosen, a recreated activity in the same process must not ask again. */
    fun answered() { decided = false }

    /** 2 to 5 profiles: 140 and a gap of 40 (tvOS 280/80, halved); from 6: 110 and 32. */
    fun size(count: Int): Dp = if (count <= 5) TvSpec.pickerSizeFew else TvSpec.pickerSizeMany
    fun gap(count: Int): Dp = if (count <= 5) TvSpec.pickerGapFew else TvSpec.pickerGapMany
}

/** The way back from "off": the same setting as the picker's switch, in Profile > Konto. */
@Composable
internal fun AskAtLaunchRow(app: SwiftlyApplication) {
    var asks by remember { mutableStateOf(ProfilePickerRule.asks(app)) }
    TvToggleRow(translated("Beim Start fragen, wer schaut"), asks, Glyph.Cluster) {
        asks = !asks; ProfilePickerRule.set(app, asks)
    }
}

/**
 * **"Wer schaut?"** at cold start. Mirrors `ProfilePicker` (tvOS). Sits above the blurred home page of
 * the last profile (opaque surface below API 31, which has no blur); a press starts the ordinary account switch. Focus from the switch upwards goes
 * back to the avatar that was focused last.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvProfilePicker(app: SwiftlyApplication, close: () -> Unit, notice: (String) -> Unit) {
    val accounts = remember { ProfilePickerRule.accounts(app) }
    val count = accounts.size
    val size = ProfilePickerRule.size(count)
    val gap = ProfilePickerRule.gap(count)
    var asks by remember { mutableStateOf(ProfilePickerRule.asks(app)) }
    var lastAvatar by remember { mutableStateOf(accounts.firstOrNull { it.active }?.id ?: accounts.firstOrNull()?.id ?: "") }
    val requesters = remember { accounts.associate { it.id to FocusRequester() } }
    val askSwitch = remember { FocusRequester() }
    val density = LocalDensity.current.density
    val calm = motionReduced()
    val waits = AccountSwitchTransition.waits
    val context = LocalContext.current
    var shown by remember { mutableStateOf(false) }
    // Staged in from the first frame on: nothing covers the page at launch any more.
    LaunchedEffect(Unit) { shown = true }
    // **Focus is asked for until it is inside the picker** (and again whenever it leaves): the old single request after 60 ms was
    // swallowed by `runCatching` when the avatar was not attached or the window had no focus yet (slow first frame, a page
    // below that grabbed focus after it), and nobody asked again: no avatar lit, keys did nothing. Same pattern as `TvStart`.
    var inside by remember { mutableStateOf(false) }
    val windowInfo = androidx.compose.ui.platform.LocalWindowInfo.current
    LaunchedEffect(inside) {
        android.util.Log.i("Swiftly", "[Profilwahl] Fokus im Bild: drin=$inside fenster=${windowInfo.isWindowFocused}")
        if (inside) return@LaunchedEffect
        delay(TvTheme.focusDeadline)
        var tries = 0
        while (!inside && tries++ < 200) {
            // One line per request (result + window focus), so a picker without a lit avatar can be read from `adb logcat -s Swiftly`.
            val result = runCatching { requesters[lastAvatar]?.requestFocus() }
            android.util.Log.i("Swiftly", "[Profilwahl] Fokusanfrage $tries: ${result.fold({ "ergebnis=$it" }, { "fehler=$it" })} fenster=${windowInfo.isWindowFocused} drin=$inside")
            withFrameNanos { }
            if (inside) break
            delay(TvTheme.focusDeadline)
        }
    }
    // The press: the still image lies on top by now, the picker goes away underneath it.
    val backState = remember { AccountSwitchTransition.back }
    LaunchedEffect(AccountSwitchTransition.back) { if (AccountSwitchTransition.back != backState) close() }
    // Neither focus nor Back reach the page below: Back leaves to the Home Screen.
    BackHandler { (context as? android.app.Activity)?.finish() }

    @Composable fun entrance(index: Int): Modifier {
        val step by animateFloatAsState(if (shown) 1f else 0f,
            if (calm) tween(150) else tween(300, delayMillis = index * 60), label = "auftritt")
        return Modifier.alpha(step).scale(if (calm) 1f else 0.97f + 0.03f * step)
    }

    Box(Modifier.fillMaxSize().onFocusChanged { inside = it.hasFocus }.focusGroup()) {
        Column(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage).padding(top = 50.dp),
               horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(32.dp)) {
            Text(translated("Wer schaut?"), style = TvTheme.titleLarge, color = Theme.font,
                 modifier = entrance(0).semantics { heading() })
            val row: @Composable () -> Unit = {
                Row(horizontalArrangement = Arrangement.spacedBy(gap), verticalAlignment = Alignment.Top) {
                    accounts.forEachIndexed { index, a ->
                        var focused by remember { mutableStateOf(false) }
                        val frameRect = remember { arrayOf(Rect.Zero) }
                        Column(Modifier.width(size).then(entrance(index + 1)), horizontalAlignment = Alignment.CenterHorizontally,
                               verticalArrangement = Arrangement.spacedBy(18.dp)) {
                            // Focus never leaves the picker: nothing above the avatars, nothing beyond the ends.
                            Box(Modifier.focusRequester(requesters.getValue(a.id)).focusProperties {
                                up = FocusRequester.Cancel
                                // Down reaches "Immer fragen" in the bottom-left corner from every avatar (it lies outside the
                                // avatar's column, so the geometric search found nothing below).
                                down = askSwitch
                                if (index == 0) left = FocusRequester.Cancel
                                if (index == count - 1) right = FocusRequester.Cancel
                            }) {
                                FocusArea(magnifier = TvTheme.focusMagnifier,
                                    focusChanged = { f -> focused = f; if (f) lastAvatar = a.id },
                                    perform = {
                                        if (waits) return@FocusArea
                                        val gone = ProfilePickerRule.accounts(app)
                                        if (gone.none { it.id == a.id }) {
                                            notice(translated("Das Profil gibts nicht mehr. Du bist bei %@.", app.username()))
                                            close(); return@FocusArea
                                        }
                                        AccountSwitchTransition.start(app, a.id, a.name, a.image, frameRect[0], Theme.reason, density, calm)
                                    }) { focus ->
                                    // Dim answers with the focus curve, like `ProfilePickerStyle` on tvOS. No ring: the image only
                                    // grows (`SwiftlySwitcher(.screen)`: nobody is "on" a profile yet).
                                    val dimAlpha by animateFloatAsState(
                                        if (waits) TvSpec.pickerDimWaitingOpacity else if (focus) 0f else TvSpec.pickerDimIdleOpacity,
                                        tvTween(TvSpec.focusMs), label = "abdunkeln")
                                    Box(Modifier.size(size).onGloballyPositioned { frameRect[0] = it.boundsInRoot() }
                                            .semantics {
                                                contentDescription = "${a.name}, ${a.server}. " + translated("Mit diesem Profil weiter")
                                            }) {
                                        Box(Modifier.fillMaxSize().clip(CircleShape)) {
                                            AccountCircle(a.name, a.image, size)
                                            Box(Modifier.fillMaxSize().background(Theme.reason.copy(alpha = dimAlpha)))
                                        }
                                    }
                                }
                            }
                            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Text(a.name, color = if (waits) Theme.fontVeryQuiet else if (focused) Theme.font else Theme.fontQuiet,
                                     fontSize = 15.sp, fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
                                     maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                                     modifier = Modifier.width(size + 20.dp).height(20.dp))
                                // Space is always reserved, only the opacity changes, so nothing jumps.
                                val shownServer = focused && !waits
                                val serverStep by animateFloatAsState(if (shownServer) 1f else 0f,
                                    tvTween(if (focused) TvSpec.revealMs else TvSpec.focusMs), label = "server")
                                Text(a.server, style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1,
                                     overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                                     modifier = Modifier.width(size + 20.dp).height(15.dp).offset(y = TvSpec.pickerServerOffset * (1f - serverStep)).alpha(serverStep))
                            }
                        }
                    }
                }
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                if (count > 5) Box(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = TvTheme.edgePage)) { row() }
                else row()
            }
        }

        Row(Modifier.align(Alignment.BottomStart).padding(start = TvTheme.edgePage, bottom = TvTheme.edgeTop).then(entrance(count + 1)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            // Up from the switch: back to the avatar we left, not to whichever lies geometrically above.
            Box(Modifier.focusRequester(askSwitch).focusProperties {
                up = requesters[lastAvatar] ?: FocusRequester.Default
                down = FocusRequester.Cancel; left = FocusRequester.Cancel; right = FocusRequester.Cancel
            }) {
                FocusArea(magnifier = 1f, perform = { if (!waits) { asks = !asks; ProfilePickerRule.set(app, asks) } }) { focus ->
                    Row(Modifier.height(TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.corner))
                            .background(if (focus) TvTheme.focusArea else Color.Transparent).padding(horizontal = 13.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(translated("Immer fragen"), style = TvTheme.body, color = Theme.fontQuiet, maxLines = 1)
                        TvToggle(asks)
                    }
                }
            }
        }
    }
}
