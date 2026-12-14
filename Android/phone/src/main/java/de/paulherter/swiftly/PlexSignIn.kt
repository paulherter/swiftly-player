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
import de.paulherter.swiftly.shared.smoothRoundedShape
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
    val title = ""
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

    Column(Modifier.fillMaxSize().background(Theme.reason)) {
        SubpageHeader(title, { stepBack() })
        Box(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = 40.dp)) {
                when (val s = step) {
                    PlexStep.Start, PlexStep.Opening -> PlexCodePage(null, opened)
                    is PlexStep.Waiting -> PlexCodePage(s.code, opened)
                    PlexStep.LoadingServers -> PlexPlaceholder()
                    is PlexStep.Profiles -> PlexProfiles(s.list, model.account, ::pickProfile)
                    is PlexStep.Pin -> PlexPin(s.profile, model.account, pinWrong, pinChecking, { model.submitPin(s.profile, it) }) { model.pinWrong = false }
                    is PlexStep.Servers ->
                        if (s.list.isEmpty()) Box(Modifier.padding(top = 48.dp).heightIn(min = 360.dp)) {
                            EmptyState(Glyph.Server, translated("Kein Server auf diesem Konto"),
                                       translated("Richte Plex Media Server ein oder lass dir einen freigeben. Danach hier noch mal suchen."),
                                       primaryButton = translated("Noch mal suchen") to { loadServers() },
                                       quietButton = translated("Anderes Plex-Konto") to { otherAccount() })
                        } else PlexServers(s.list, connecting, unreachable, profileName ?: model.account, ::pickServer)
                    PlexStep.PlexUnreachable -> Failure(Glyph.WlanDisruption, translated("Plex ist nicht erreichbar"),
                        translated("Die Anmeldung läuft über plex.tv, und die Seite antwortet gerade nicht. Prüf deine Verbindung und versuch es noch mal."),
                        translated("Noch mal versuchen")) { start() }
                    PlexStep.Expired -> Failure(Glyph.History, translated("Code abgelaufen"),
                        translated("Der Code gilt nur ein paar Minuten. Hol dir einen neuen, dann gehts weiter."),
                        translated("Neuen Code holen")) { start() }
                    is PlexStep.Failed -> Failure(Glyph.Warning, translated("Anmeldung hat nicht geklappt"), s.message,
                        translated("Noch mal versuchen")) { start() }
                }
            }
        }
        // The bottom, as the footer on Apple: one button, or the quiet way to another account.
        Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(bottom = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().padding(horizontal = Theme.edgeSpacing)) {
                when (val s = step) {
                    is PlexStep.Waiting ->
                        if (opened) SecondaryButton(translated("Seite noch mal öffnen")) { openPage(s.url) }
                        else PrimaryButton(translated("Plex öffnen")) { openPage(s.url) }
                    is PlexStep.Servers -> if (s.list.isNotEmpty()) {
                        Box(Modifier.fillMaxWidth().heightIn(min = 44.dp), contentAlignment = Alignment.Center) {
                            QuietButton(translated("Anderes Plex-Konto")) { if (connecting == null) otherAccount() }
                        }
                    }
                    else -> {}
                }
            }
        }
    }
}

// MARK: - Steps

/** Design LG-09: kind pill, "Bei Plex anmelden", the code in boxes, plex.tv/link, then the wait line. */
@Composable
private fun PlexCodePage(code: String?, opened: Boolean) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        KindPill(ServerKind.Plex)
        Text(translated("Bei Plex anmelden"), style = Theme.titleLarge, color = Theme.font, textAlign = TextAlign.Center,
             modifier = Modifier.padding(top = 20.dp))
        Box(Modifier.padding(top = 40.dp).clearAndSetSemantics {
            contentDescription = translated("Code") + " " + (code ?: "").toList().joinToString(" ")
        }) { CodeBoxes((code ?: "    ").map { it.toString() }, active = null) }
        val line = translated("Oder gib ihn am Laptop auf plex.tv/link ein.")
        Text(buildAnnotatedString {
            val i = line.indexOf("plex.tv/link"); append(line)
            if (i >= 0) addStyle(SpanStyle(color = Theme.accent, fontWeight = FontWeight.SemiBold), i, i + "plex.tv/link".length)
        }, style = Theme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 16.dp))
        Box(Modifier.padding(top = 24.dp).heightIn(min = 20.dp), contentAlignment = Alignment.Center) {
            if (code == null) Text(translated("Code wird geholt"), style = Theme.small, color = Theme.fontQuiet)
            else if (opened) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                Box(Modifier.size(8.dp).background(Theme.accent, CircleShape))
                Text(translated("Warte auf Plex"), style = Theme.small.copy(fontFamily = FontFamily.Monospace), color = Theme.fontQuiet)
            } else Text(translated("Dein Passwort sieht Swiftly nie."), style = Theme.small, color = Theme.fontQuiet)
        }
    }
}

/** Placeholders in the shape of what comes next: the servers (the profiles arrive inside the poll's answer). */
@Composable
private fun PlexPlaceholder() {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        PlexHead(null, translated("Welcher Server?"))
        Column(Modifier.padding(top = 32.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            repeat(2) { LoadField(Modifier.fillMaxWidth().height(80.dp), Theme.cornerCard) }
        }
    }
}

/** Design head of the Plex pages: the kind pill (with the account or profile) and the large title. */
@Composable
private fun PlexHead(name: String?, title: String) {
    KindPill(ServerKind.Plex, name)
    Text(title, style = Theme.titleLarge, color = Theme.font, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 20.dp))
}

/** Design LG-10: the people in rows of three, round 88, a small lock badge on a protected profile. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlexProfiles(profiles: List<PlexProfile>, account: String?, pick: (PlexProfile) -> Unit) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        PlexHead(account, translated("Wer schaut?"))
        FlowRow(Modifier.padding(top = 32.dp).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(24.dp)) {
            profiles.forEach { p ->
                Column(Modifier.width(100.dp).tapOn { pick(p) }, horizontalAlignment = Alignment.CenterHorizontally,
                       verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box {
                        ProfileCharacter(p.name, p.image, 88.dp)
                        if (p.protected) PlexLockBadge(Modifier.align(Alignment.BottomEnd))
                    }
                    Text(p.name, style = Theme.tile.copy(fontSize = 13.sp, textAlign = TextAlign.Center), color = Theme.fontQuiet, maxLines = 2,
                         overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
private fun PlexLockBadge(modifier: Modifier) {
    Box(modifier.size(28.dp).background(Theme.raised, CircleShape), contentAlignment = Alignment.Center) {
        Symbol(Glyph.Padlock, 12.dp, color = Theme.font, strength = Strength.Semibold)
    }
}

@Composable
private fun PlexPin(profile: PlexProfile, account: String?, wrong: Boolean, checking: Boolean, submit: (String) -> Unit, clearWrong: () -> Unit) {
    var pin by remember { mutableStateOf("") }
    var focused by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { focus.requestFocus(); keyboard?.show() }
    // A wrong PIN is wiped so the next try starts empty.
    LaunchedEffect(wrong) { if (wrong) { pin = ""; focus.requestFocus() } }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.padding(top = 12.dp)) {
            ProfileCharacter(profile.name, profile.image, 112.dp)
            PlexLockBadge(Modifier.align(Alignment.BottomEnd))
        }
        Text(profile.name, style = Theme.titleLarge, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis,
             textAlign = TextAlign.Center, modifier = Modifier.padding(top = 16.dp))
        Text(translated("PIN eingeben"), style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = 8.dp))
        // Four boxes; the field on top takes the digits. Shown as dots: someone on the sofa next to
        // you need not read the PIN.
        Box(Modifier.padding(top = 32.dp)) {
            CodeBoxes((0 until 4).map { if (it < pin.length) "\u2022" else " " }, active = if (focused) pin.length else null)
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
                modifier = Modifier.matchParentSize().alpha(0.011f).focusRequester(focus).onFocusChanged { focused = it.isFocused })
        }
        Box(Modifier.padding(top = 12.dp).heightIn(min = 16.dp)) {
            if (checking) Text(translated("Wird geprüft…"), style = Theme.small, color = Theme.fontQuiet)
            else if (wrong) Text(translated("Die PIN passt nicht. Versuchs noch mal."), style = Theme.small, color = Theme.error)
        }
    }
}

/**
 * **A code in single boxes**, the build of the Quick Connect code: nobody reads four or six
 * characters in a row off a screen without errors. `active` marks the box the next digit goes
 * into with the stronger edge, the way `InputField` shows focus.
 */
@Composable
private fun CodeBoxes(characters: List<String>, active: Int? = null) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        characters.forEachIndexed { index, c ->
            val shape = smoothRoundedShape(Theme.cornerField)
            Box(Modifier.size(46.dp, 60.dp).clip(shape).background(Theme.area)
                    .then(if (active == index) Modifier.border(2.dp, Theme.margin, shape) else Modifier),
                contentAlignment = Alignment.Center) {
                Text(c, style = Theme.titleLarge.copy(fontSize = 34.sp, fontWeight = FontWeight.SemiBold, fontFamily = FontFamily.Monospace),
                     color = Theme.font)
            }
        }
    }
}

@Composable
private fun PlexServers(servers: List<PlexServer>, connecting: String?, unreachable: Set<String>, profile: String?,
                        pick: (PlexServer) -> Unit) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        PlexHead(profile, translated("Welcher Server?"))
        Column(Modifier.padding(top = 32.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            servers.forEach { server ->
                PlexServerRow(server, busy = connecting == server.id, failed = server.id in unreachable,
                              locked = connecting != null && connecting != server.id) { pick(server) }
            }
        }
    }
}

/** Design LG-11: a card per server, a 48 plate on the left, name and one line, the chevron (a spinner while connecting). */
@Composable
private fun PlexServerRow(server: PlexServer, busy: Boolean, failed: Boolean, locked: Boolean, perform: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea)
            .then(if (locked) Modifier else Modifier.pressRow(perform)).padding(14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.size(48.dp).background(Theme.raised, smoothRoundedShape(Theme.cornerTile)).breathing(busy), contentAlignment = Alignment.Center) {
            Symbol(Glyph.Server, 20.dp, color = Theme.fontQuiet)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(server.name, style = Theme.body.copy(fontWeight = FontWeight.SemiBold), color = Theme.font, maxLines = 2,
                 overflow = TextOverflow.Ellipsis)
            // In order of urgency: running now, did not answer, then the plain facts (whose, where).
            if (busy) Text(translated("Verbinden…"), style = Theme.small, color = Theme.fontQuiet)
            else if (failed) Text(translated("Antwortet gerade nicht. Tipp für einen neuen Versuch."), style = Theme.small, color = Theme.warning)
            else {
                val owner = server.sharedBy?.let { translated("Von %@ freigegeben", it) } ?: translated("Dein Server")
                val place = if (!server.online) translated("laut Plex offline")
                            else if (server.local) translated("im WLAN") else translated("über das Internet")
                Text("$owner \u00b7 $place", style = Theme.small, color = Theme.fontQuiet)
            }
        }
        // Running now: a spinner where the arrow stands, so the tap visibly did something.
        if (busy) de.paulherter.swiftly.Spinner(16.dp)
        else Symbol(Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
    }
}

@Composable
private fun Failure(symbol: Glyph, headerLine: String, text: String, button: String, perform: () -> Unit) {
    Box(Modifier.padding(top = 48.dp).heightIn(min = 360.dp)) {
        EmptyState(symbol, headerLine, text, primaryButton = button to perform)
    }
}
