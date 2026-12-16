package de.paulherter.swiftly

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableIntStateOf
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.LocalSwiftlyImageLoader
import de.paulherter.swiftly.design.parts.SwiftlyCode
import de.paulherter.swiftly.design.parts.SwiftlyLoginAvatar
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.QuietButton
import de.paulherter.swiftly.shared.SecondaryButton
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

/**
 * Mirrors `PlexSignInView` with `PlexSignInModel` / `PlexRun`: **sign in with Plex: one button,
 * a browser window, then the choice.**
 *
 * Plex has no address to type and no password for us. The sign-in happens on Plex's page, in the
 * Custom Tab (the counterpart of `ASWebAuthenticationSession`); the app holds a code and asks
 * plex.tv about once a second until it was confirmed. The Custom Tab never reports back by
 * itself, so the app brings its own window to the front when the token is seen, which closes
 * the tab (as `PlexBrowser.close()` does on Apple).
 *
 * After that, in this order: who is watching (Plex Home, only if there are several profiles,
 * with the PIN of a protected one), then the account's servers. The core does the network steps
 * (`plexStart`, `plexPoll`, `plexPickProfile`, `plexServers`, `plexPickServer`) and answers each
 * with the next step.
 *
 * `finished`: signed in and connected; the session is stored already.
 * `back`: the arrow at the top on the first step.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PlexSignInPage(app: SwiftlyApplication, finished: () -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val model = remember { PlexSignInModel(app, scope, tv = true, finished = finished, leave = back) }

    fun openBrowser(url: String) {
        val activity = context.activity() ?: return
        val dark = CustomTabColorSchemeParams.Builder().setToolbarColor(android.graphics.Color.BLACK).build()
        val tab = CustomTabsIntent.Builder().setColorScheme(CustomTabsIntent.COLOR_SCHEME_DARK)
            .setDefaultColorSchemeParams(dark).setShowTitle(true).setShareState(CustomTabsIntent.SHARE_STATE_OFF).build()
        try { tab.launchUrl(activity, Uri.parse(url)) }
        catch (_: ActivityNotFoundException) {
            // No browser with Custom Tabs: any browser does; the poll sees the token all the same.
            try { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } catch (_: ActivityNotFoundException) {}
        }
    }

    /** The window's job is done: our own screen comes to the front, which closes the Custom Tab above it. */
    fun bringToFront() {
        val activity = context.activity() ?: return
        activity.startActivity(Intent(activity, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
    }
    model.waitingEnded = { bringToFront() }

    // Design LG-09: no intro page; the code is fetched at once and stands on the page with plex.tv/link.
    var opened by remember { mutableStateOf(false) }
    fun start() { opened = false; model.start() }
    fun openPage(url: String) { opened = true; openBrowser(url) }

    val step = model.step
    val waiting = step is PlexStep.Waiting
    LaunchedEffect(waiting) { if (waiting) model.poll() }
    // The sign-in window closed by hand, or the page came back: look right now.
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) model.lookNow() }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    DisposableEffect(Unit) { onDispose { model.dispose() } }
    BackHandler { model.goBack() }

    LaunchedEffect(step) { if (step == PlexStep.Start) start() }
    val codeStep = step == PlexStep.Start || step == PlexStep.Opening || step is PlexStep.Waiting
    val connecting = model.connecting
    val unreachable = model.unreachable
    fun loadServers() = model.loadServers()
    fun otherAccount() = model.otherAccount()
    fun stepBack() = model.goBack()
    fun pickProfile(p: PlexProfile) = model.pickProfile(p)
    fun pickServer(s: PlexServer) = model.pickServer(s)
    val pinWrong = model.pinWrong
    val pinChecking = model.pinChecking
    val profileName = model.profileName

    val servers = step as? PlexStep.Servers
    Subpage(app, form = null, glow = if (waiting) LookGlow.Bright else LookGlow.Soft, back = { stepBack() },
            centered = codeStep || step == PlexStep.LoadingServers || step == PlexStep.PlexUnreachable || step == PlexStep.Expired || step is PlexStep.Failed ||
                (servers != null && servers.list.isEmpty()),
            dock = {
                // The bottom, as the footer on Apple: one button, or the quiet way to another account.
                when (val s = step) {
                    is PlexStep.Waiting ->
                        if (opened) LoginDock.Secondary(translated("Seite noch mal öffnen")) { openPage(s.url) }
                        else LoginDock.Primary(translated("Plex öffnen")) { openPage(s.url) }
                    is PlexStep.Servers ->
                        if (s.list.isNotEmpty()) LoginDock.Quiet(translated("Anderes Plex-Konto")) { if (connecting == null) otherAccount() }
                        else {
                            LoginDock.Primary(translated("Noch mal suchen")) { loadServers() }
                            LoginDock.Quiet(translated("Anderes Plex-Konto")) { otherAccount() }
                        }
                    PlexStep.PlexUnreachable -> LoginDock.Primary(translated("Noch mal versuchen")) { start() }
                    PlexStep.Expired -> LoginDock.Primary(translated("Neuen Code holen")) { start() }
                    is PlexStep.Failed -> LoginDock.Primary(translated("Noch mal versuchen")) { start() }
                    else -> {}
                }
            }) {
        KindPill(ServerKind.Plex)
        when (val s = step) {
            PlexStep.Start, PlexStep.Opening -> PlexCodePage(null, opened)
            is PlexStep.Waiting -> PlexCodePage(s.code, opened)
            PlexStep.LoadingServers -> PlexPlaceholder()
            is PlexStep.Profiles -> PlexProfiles(s.list, model.account, ::pickProfile)
            is PlexStep.Pin -> PlexPin(s.profile, model.account, pinWrong, pinChecking, { model.submitPin(s.profile, it) }) { model.pinWrong = false }
            is PlexStep.Servers ->
                if (s.list.isEmpty()) PlexProblem(Glyph.Server, translated("Kein Server auf diesem Konto"),
                    translated("Richte Plex Media Server ein oder lass dir einen freigeben. Danach hier noch mal suchen."))
                else PlexServers(s.list, connecting, unreachable, profileName ?: model.account, ::pickServer)
            PlexStep.PlexUnreachable -> PlexProblem(Glyph.WlanDisruption, translated("Plex ist nicht erreichbar"),
                translated("Die Anmeldung läuft über plex.tv, und die Seite antwortet gerade nicht. Prüf deine Verbindung und versuch es noch mal."))
            PlexStep.Expired -> PlexProblem(Glyph.History, translated("Code abgelaufen"),
                translated("Der Code gilt nur ein paar Minuten. Hol dir einen neuen, dann gehts weiter."))
            is PlexStep.Failed -> PlexProblem(Glyph.Warning, translated("Anmeldung hat nicht geklappt"), s.message)
        }
    }
}

// MARK: - Steps

private val PlexGap = SwiftlyTokens.Spacing.blockGap.dp
private val PlexBlock = SwiftlyTokens.Spacing.cardGap.dp

/** A person's picture from the server, drawn by the app's image loader (`null` without one: the letter stays). */
private fun pictureOf(url: String?): (@Composable (Modifier) -> Unit)? {
    if (url == null) return null
    return { m -> LocalSwiftlyImageLoader.current(url, m) }
}

/** The head of the Plex pages: the title block, the Plex account under it when the step belongs to one (`LoginTitle(account:)`). */
@Composable
private fun PlexTitle(title: String, line: String? = null, account: String? = null) =
    SwiftlyLoginTitle(title, Modifier.padding(top = PlexGap), line = line, account = account, look = AppLogin.look)

/** Design LG-09: kind pill, "Bei Plex anmelden", the code in boxes, plex.tv/link, then the wait line. */
@Composable
private fun PlexCodePage(code: String?, opened: Boolean) {
    PlexTitle(translated("Bei Plex anmelden"))
    // The design's order: code in boxes (a ring until it is there), the plex.tv/link line, the promise about the password.
    if (code != null) SwiftlyCode(code.toList(), Modifier.padding(top = PlexBlock), look = AppLogin.look)
    else Box(Modifier.padding(top = PlexBlock)) { SwiftlySpinner() }
    SwiftlyLoginText(translated("Oder gib ihn am Laptop auf plex.tv/link ein."), SwiftlyLoginTextRole.Line, Modifier.padding(top = PlexGap), AppLogin.look)
    SwiftlyLoginText(
        if (code == null) translated("Code wird geholt") else if (opened) translated("Warte auf Plex") else translated("Dein Passwort sieht Swiftly nie."),
        SwiftlyLoginTextRole.Note, Modifier.padding(top = PlexGap), AppLogin.look)
}

/** The servers are on their way (the profiles arrive inside the poll's answer). */
@Composable
private fun PlexPlaceholder() {
    PlexTitle(translated("Welcher Server?"))
    Box(Modifier.padding(top = PlexBlock)) { SwiftlySpinner() }
}

/** Design LG-10: the people of the Plex home, a small lock before the name of a protected profile. */
@Composable
private fun PlexProfiles(profiles: List<PlexProfile>, account: String?, pick: (PlexProfile) -> Unit) {
    PlexTitle(translated("Wer schaut?"), account = account)
    SwiftlyPeople(Modifier.padding(top = PlexBlock)) {
        profiles.forEach { p ->
            SwiftlyPerson(p.name, { pick(p) }, image = pictureOf(p.image),
                          lock = if (p.protected) AppLogin.glyph(Glyph.Padlock, 12f) else null, look = AppLogin.look)
        }
    }
}

@Composable
private fun PlexPin(profile: PlexProfile, account: String?, wrong: Boolean, checking: Boolean, submit: (String) -> Unit, clearWrong: () -> Unit) {
    var pin by remember { mutableStateOf("") }
    var shake by remember { mutableIntStateOf(0) }
    val focus = remember { FocusRequester() }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { focus.requestFocus(); keyboard?.show() }
    // A wrong PIN is wiped so the next try starts empty, and the cells shake once.
    LaunchedEffect(wrong) { if (wrong) { pin = ""; shake += 1; focus.requestFocus() } }
    SwiftlyLoginAvatar(profile.name, Modifier.padding(top = SwiftlyTokens.Spacing.xl.dp), size = 112f, look = AppLogin.look,
                       image = pictureOf(profile.image))
    PlexTitle(profile.name, translated("PIN eingeben"), account)
    // Four cells; the field on top takes the digits. Shown as dots: someone on the sofa next to you need not read the PIN.
    Box(Modifier.padding(top = PlexBlock)) {
        SwiftlyPinCells(pin.length, Modifier.swiftlyShake(shake), showsActive = !checking, look = AppLogin.look)
        BasicTextField(
            value = pin,
            onValueChange = { new ->
                val digits = new.filter(Char::isDigit).take(4)
                pin = digits
                if (digits.isNotEmpty()) clearWrong()
                if (digits.length == 4) submit(digits)
            },
            readOnly = checking, singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
            cursorBrush = SolidColor(Color.Transparent),
            modifier = Modifier.matchParentSize().alpha(0.011f).focusRequester(focus))
    }
    SwiftlyLoginText(if (checking) translated("Wird geprüft…") else if (wrong) translated("Die PIN passt nicht. Versuchs noch mal.") else null,
                     if (wrong && !checking) SwiftlyLoginTextRole.Error else SwiftlyLoginTextRole.Hint, Modifier.padding(top = PlexGap), AppLogin.look)
}

/** Design LG-11: the servers of the account as the rows of one group (the arrow is a spinner while connecting). */
@Composable
private fun PlexServers(servers: List<PlexServer>, connecting: String?, unreachable: Set<String>, profile: String?,
                        pick: (PlexServer) -> Unit) {
    PlexTitle(translated("Welcher Server?"), account = profile)
    val spinner: de.paulherter.swiftly.design.parts.SwiftlyGlyphSlot = { SwiftlySpinner(diameter = 16f) }
    SettingGroup("") {
        servers.forEach { server ->
            val busy = connecting == server.id
            val failed = server.id in unreachable
            // In order of urgency: running now, did not answer, then the plain facts (whose, where).
            val under = if (busy) translated("Verbinden…")
                else if (failed) translated("Antwortet gerade nicht. Tipp für einen neuen Versuch.")
                else {
                    val owner = server.sharedBy?.let { translated("Von %@ freigegeben", it) } ?: translated("Dein Server")
                    val place = if (!server.online) translated("laut Plex offline") else if (server.local) translated("im WLAN") else translated("über das Internet")
                    "$owner \u00b7 $place"
                }
            SwiftlyRow(SwiftlyRowMode.Navigation, server.name, icon = AppRow.icon(Glyph.Server), under = under, look = AppRow.look,
                       enabled = connecting == null || busy, action = { pick(server) },
                       trailingIcon = if (busy) spinner else null)
        }
    }
}

/** A card with a cause: icon, what it is about, and the sentence (Plex not reached, code expired, no server). */
@Composable
private fun PlexProblem(symbol: Glyph, head: String, text: String) =
    SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.padding(top = PlexBlock), SwiftlyStatusPlacement.Card,
                      symbol = AppLogin.glyph(symbol), title = head, text = text, look = AppLogin.status)
