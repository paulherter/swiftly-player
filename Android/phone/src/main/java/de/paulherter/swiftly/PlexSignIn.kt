package de.paulherter.swiftly

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.KeyboardType
import de.paulherter.swiftly.design.parts.SwiftlyCode
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlyPeople
import de.paulherter.swiftly.design.parts.SwiftlyPerson
import de.paulherter.swiftly.design.parts.SwiftlyPinCells
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySpinner
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import de.paulherter.swiftly.design.parts.swiftlyShake
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowState
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.LoginPlexServer
import de.paulherter.swiftly.rustcore.ProfilePinPart
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

/**
 * **Plex in the sign-in flow** (iOS `LoginPlexPage`): the link code, then profiles, PIN and server, drawn from the core's state.
 *
 * More than the iPhone shows: a server says that it is being connected to or did not answer, and an account without a server
 * says so and offers another one. Without these a tap or an empty list would have no answer at all.
 */
@Composable
internal fun LoginPlexPage(app: SwiftlyApplication, run: LoginFlowRun, s: LoginFlowState, send: (LoginFlowIntent) -> Unit,
                           chromeTitle: String?, leave: (() -> Unit)?) {
    val activity = LocalContext.current.activity()
    // The sign-in tab lies above the app: our own window comes to the front when the code is done with, which closes it.
    DisposableEffect(run, activity) {
        run.plexLinkEnded = { activity?.let(::bringToFront) }
        onDispose { run.plexLinkEnded = {} }
    }
    val link = s.step == LoginFlowStep.PLEX_LINK
    val noServer = s.step == LoginFlowStep.PLEX_SERVERS && s.servers.isEmpty()
    Subpage(app, form = chromeTitle, glow = if (link) LookGlow.Bright else LookGlow.Soft, back = leave,
            dock = {
                val url = s.plexLink?.url
                if (link && !url.isNullOrEmpty()) LoginDock.Primary(translated("Plex öffnen")) { activity?.let { openPlex(it, url) } }
                if (noServer) {
                    LoginDock.Primary(translated("Noch mal suchen")) { send(LoginFlowIntent.PlexSearchAgain) }
                    LoginDock.Quiet(translated("Anderes Plex-Konto")) { send(LoginFlowIntent.PlexOtherAccount) }
                }
            }) {
        LoginSlot { KindPill(ServerKind.Plex) }
        SwiftlyLoginTitle(s.title.takeIf { it != chromeTitle }, Modifier.padding(top = Gap.title), if (link || noServer) null else s.line, s.account,
                          if (link) null else s.note, AppLogin.look)
        val block = Modifier.padding(top = Gap.block)
        when (s.step) {
            LoginFlowStep.PLEX_LINK -> {
                // The design's order: code in boxes, the plex.tv/link line, the promise about the password.
                val code = s.plexLink?.code
                if (code != null) SwiftlyCode(code.toList(), block, look = AppLogin.look) else Box(block) { SwiftlySpinner() }
                SwiftlyLoginText(s.line, SwiftlyLoginTextRole.Line, Modifier.padding(top = Gap.title), AppLogin.look)
                SwiftlyLoginText(s.note, SwiftlyLoginTextRole.Note, Modifier.padding(top = Gap.title), AppLogin.look)
            }
            LoginFlowStep.PLEX_PROFILES -> SwiftlyPeople(block) {
                s.profiles.forEach { p ->
                    key(p.rowKey) {
                        SwiftlyPerson(p.name, { send(LoginFlowIntent.PlexPickProfile(p.id)) },
                                      lock = if (p.protected) AppLogin.glyph(Glyph.Padlock, 12f) else null, look = AppLogin.look)
                    }
                }
            }
            LoginFlowStep.PLEX_PIN -> {
                s.pin?.let { pin ->
                    PinEntry(pin, send, block)
                    // The core's line: the wrong PIN until the next digit, or that it is being checked.
                    val bad = pin.wrong || pin.locked != null
                    SwiftlyLoginText((pin.locked ?: pin.hint).takeIf { it.isNotEmpty() }, if (bad) SwiftlyLoginTextRole.Error else SwiftlyLoginTextRole.Line, look = AppLogin.look)
                }
                SwiftlyLoginText(s.error?.takeIf { it.isNotEmpty() }, SwiftlyLoginTextRole.Error, look = AppLogin.look)
            }
            LoginFlowStep.PLEX_SERVERS ->
                if (noServer) SwiftlyStatusPage(SwiftlyStatusMode.Error, block, SwiftlyStatusPlacement.Card, symbol = AppLogin.glyph(Glyph.Server),
                    text = s.line, look = AppLogin.status)
                else Box(block) { Servers(s, send) }
            else -> Box(block) { SwiftlySpinner() }
        }
    }
}

/** The page says its cause once, inside the card and not under the title too: the core puts a failed Plex sign-in's sentence in `line` and `error`. */
internal fun causeOnCard(s: LoginFlowState): Boolean =
    s.step == LoginFlowStep.UNREACHABLE || s.step == LoginFlowStep.CERTIFICATE || s.step == LoginFlowStep.PLEX_FAILED

/** The servers of the account as the rows of one group. While one is tried its arrow gives way to a spinner and the others are locked. */
@Composable
private fun Servers(s: LoginFlowState, send: (LoginFlowIntent) -> Unit) {
    val busy = s.servers.any { it.connecting }
    // iOS `SettingGroup(title: "")`: the empty heading line keeps its place above the card.
    SettingGroup("", emptyLine = true) {
        s.servers.forEachIndexed { i, server ->
            val open = !busy || server.connecting
            key(server.rowKey) {
                SwiftlyRow(if (server.connecting) SwiftlyRowMode.Action else SwiftlyRowMode.Navigation, server.name, icon = AppRow.icon(Glyph.Server),
                           under = plexServerLine(server), look = AppRow.look.let { if (server.unreachable && open) it.copy(under = Theme.error) else it },
                           enabled = open, action = { send(LoginFlowIntent.PlexTapServer(i.toUInt())) }) {
                    if (server.connecting) SwiftlySpinner(diameter = SwiftlyPartsTheme.spinnerSmall)
                }
            }
        }
    }
}

/** The line under a server's name on phone and TV: what a tap on it came to, else whose it is and where it is reached. */
internal fun plexServerLine(server: LoginPlexServer): String {
    if (server.connecting) return translated("Verbinden…")
    if (server.unreachable) return translated("Antwortet gerade nicht. Versuch es noch mal.")
    val owner = server.sharedBy?.let { translated("Von %s freigegeben", it.ifEmpty { translated("einem anderen Konto") }) } ?: translated("Dein Server")
    val place = if (!server.online) translated("laut Plex offline") else if (server.local) translated("im WLAN") else translated("über das Internet")
    return "$owner · $place"
}

/**
 * The PIN's four cells (iOS `LoginPinEntry`); an unseen number field on top takes the digits. Every digit and delete goes to the core,
 * which checks at the fourth; when it empties the cells after a wrong PIN, the field empties with them.
 */
@Composable
private fun PinEntry(pin: ProfilePinPart, send: (LoginFlowIntent) -> Unit, modifier: Modifier) {
    val filled = pin.filled.toInt()
    var text by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { focus.requestFocus(); keyboard?.show() }
    LaunchedEffect(filled) { if (text.length > filled) text = text.take(filled) }
    LaunchedEffect(pin.shake) { if (pin.shake > 0u) { delay(450); send(LoginFlowIntent.PlexPinSettled) } }
    Box(modifier) {
        SwiftlyPinCells(filled, Modifier.swiftlyShake(pin.shake.toInt()), showsActive = !pin.checking, look = AppLogin.look)
        // No autofill hint: the PIN is neither a password to save nor a one-time code to fill.
        BasicTextField(text, { new ->
            val digits = new.filter(Char::isDigit).take(4)
            val have = text.length
            text = digits
            if (digits.length > have) digits.drop(have).forEach { send(LoginFlowIntent.PlexPinDigit(it.toString())) }
            else repeat(have - digits.length) { send(LoginFlowIntent.PlexPinDelete) }
        }, readOnly = pin.checking || filled >= 4, singleLine = true, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
            cursorBrush = SolidColor(Color.Transparent), modifier = Modifier.matchParentSize().alpha(0.011f).focusRequester(focus))
    }
}

/** plex.tv/link in a tab above the app, or in any browser where there are no such tabs. */
private fun openPlex(activity: Activity, url: String) {
    val dark = CustomTabColorSchemeParams.Builder().setToolbarColor(android.graphics.Color.BLACK).build()
    val tab = CustomTabsIntent.Builder().setColorScheme(CustomTabsIntent.COLOR_SCHEME_DARK)
        .setDefaultColorSchemeParams(dark).setShowTitle(true).setShareState(CustomTabsIntent.SHARE_STATE_OFF).build()
    try { tab.launchUrl(activity, Uri.parse(url)) }
    catch (_: ActivityNotFoundException) {
        try { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } catch (_: ActivityNotFoundException) {}
    }
}

private fun bringToFront(activity: Activity) =
    activity.startActivity(Intent(activity, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
