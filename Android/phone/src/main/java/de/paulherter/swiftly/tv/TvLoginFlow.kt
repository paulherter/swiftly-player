package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.AppIconMark
import de.paulherter.swiftly.support.ellipseGradient
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.LoginFlowRun
import de.paulherter.swiftly.R
import de.paulherter.swiftly.ServerKind
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.asJson
import de.paulherter.swiftly.rememberHeaderRow
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

/**
 * **The Android TV sign-in, drawn from the core's `LoginFlowState`** (design `Design-Arbeit/login/tv-login.html`, twin of the
 * phone's `LoginFlowPage`). Step, title, line, note, account and error come from the core; the page only labels its buttons.
 * One designed layout per step. Focus starts on the first sensible control of every step; Back goes one step back in the
 * core, and the step it returns to puts focus on what was pressed there (`cameFrom`).
 */
@Composable
fun TvLoginFlowPage(app: SwiftlyApplication, entry: LoginFlowEntry, otherKind: (ServerKind) -> Unit,
                    back: () -> Unit, finished: () -> Unit) {
    val scope = rememberCoroutineScope()
    val run = remember { LoginFlowRun(app, entry, scope, finished) }
    DisposableEffect(Unit) { onDispose { run.close() } }
    val s = run.state
    val send: (LoginFlowIntent) -> Unit = { run.send(it) }
    val firstWelcome = s.step == LoginFlowStep.WELCOME && entry == LoginFlowEntry.FirstRun
    val canGoBack = s.step != LoginFlowStep.WELCOME_IN && s.step != LoginFlowStep.DONE && s.step != LoginFlowStep.SAVE_FAILED
    /** What was pressed on the welcome step; Back from the next step puts focus there again. */
    var cameFrom by rememberSaveable { mutableStateOf<String?>(null) }
    /** The picture of the person who just signed in, shown on "Hallo, <Name>". */
    var helloImage by remember { mutableStateOf<String?>(null) }
    BackHandler(enabled = !firstWelcome) {
        if (s.step == LoginFlowStep.WELCOME) back() else if (canGoBack) send(LoginFlowIntent.Back)
    }
    LaunchedEffect(s.step) {
        if (s.step == LoginFlowStep.FOUND) { delay(700); send(LoginFlowIntent.FoundShown) }
        if (s.step == LoginFlowStep.WELCOME_IN) {
            // The picture the "Wer schaut?" page showed for the picked person, else the signed-in account's own (tvOS-less).
            helloImage = s.publicUsers.firstOrNull { it.name == s.user }?.image ?: run.helloImage(384)
            delay(1200); send(LoginFlowIntent.Shown)
        }
    }
    val kind = (s.wrongKind ?: s.kind ?: s.serverCard?.kind).toShell()
    val showPill = s.step in setOf(LoginFlowStep.ADDRESS, LoginFlowStep.CHECKING, LoginFlowStep.FOUND, LoginFlowStep.INSECURE, LoginFlowStep.WRONG_KIND,
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE, LoginFlowStep.WHO, LoginFlowStep.PASSWORD, LoginFlowStep.CODE, LoginFlowStep.SIGN_IN_AGAIN)
    val palette = app.looks.palette.value
    // Quick Connect beside "Wer schaut?" and the password (Jellyfin): the code waits without a key press (design `.qcp`).
    val sideOn = (s.step == LoginFlowStep.WHO || s.step == LoginFlowStep.PASSWORD) && kind == ServerKind.Jellyfin
    LaunchedEffect(sideOn) { run.setSideCode(sideOn) }
    val panel = sideOn && s.code != null
    val onWelcome = s.step == LoginFlowStep.WELCOME
    val onHello = s.step == LoginFlowStep.WELCOME_IN || s.step == LoginFlowStep.DONE
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page's light (design `.glow`): the look's colour from the top centre, the kind's tint from the right edge.
        TvLoginGlow(palette.glowColor, if (showPill) kind.tint else null, if (firstWelcome) 0.32f else 0.20f, Modifier.align(Alignment.TopCenter))
        // "Hallo, <Name>": the picture of the person who signed in above the greeting (phone `LoginHelloPage`), the block alone in a
        // box that fills the screen, so its middle is the screen's middle ("nicht mittig").
        if (onHello) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Column(Modifier.width(TvSpec.messageWidth), horizontalAlignment = Alignment.CenterHorizontally) {
                AccountCircle(s.user, helloImage, 80.dp)
                if (s.title.isNotEmpty()) Text(s.title, style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp),
                                               color = Theme.font, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 20.dp))
                s.line?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
                }
            }
        }
        if (!onHello) BoxWithConstraints(Modifier.fillMaxSize()) {
            val minH = maxHeight
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = minH).padding(horizontal = 40.dp, vertical = 30.dp),
                   horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(60.dp)) {
                Column(Modifier.width(if (onWelcome) TvSpec.wideWidth else TvSpec.messageWidth), horizontalAlignment = Alignment.CenterHorizontally) {
                    // tvOS header: the app's mark on the welcome page, the server's chip (kind and name) above "Wer schaut" and the
                    // password, the kind's pill elsewhere.
                    if (onWelcome) AppIconMark(56.dp)
                    else if (s.step == LoginFlowStep.WHO || s.step == LoginFlowStep.PASSWORD) TvKindPill(kind, s.serverCard?.name)
                    else if (showPill) TvKindPill(kind)
                    if (s.step == LoginFlowStep.PASSWORD && !s.userEditable)
                        Box(Modifier.padding(top = 16.dp)) { AccountCircle(s.user, s.publicUsers.firstOrNull { it.name == s.user }?.image, 56.dp) }
                    if (s.title.isNotEmpty()) Text(s.title, style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp),
                                                   color = Theme.font, textAlign = TextAlign.Center,
                                                   modifier = Modifier.padding(top = if (onWelcome) 16.dp else if (showPill) 14.dp else 0.dp))
                    // tvOS order: the account under the title, then the line; the problem card carries both itself.
                    val problemCard = s.step == LoginFlowStep.CERTIFICATE || s.step == LoginFlowStep.UNREACHABLE
                    s.account?.takeIf { it.isNotEmpty() && !problemCard && s.step != LoginFlowStep.PLEX_PIN }?.let {
                        Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
                    }
                    s.line?.takeIf { it.isNotEmpty() && !problemCard }?.let {
                        Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
                    }
                    Column(Modifier.padding(top = if (onWelcome) 28.dp else 22.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally,
                           verticalArrangement = Arrangement.spacedBy(if (onWelcome) 0.dp else 14.dp)) {
                        key(s.step) { Body(run, send, otherKind, cameFrom) { cameFrom = it } }
                    }
                    // The password page shows its error in the form, above "Anmelden"; the problem card and a code that gave up carry their own.
                    s.error?.takeIf { it.isNotEmpty() && s.step != LoginFlowStep.PASSWORD && !problemCard && s.code?.gaveUp != true }?.let {
                        Text(it, style = TvTheme.small, color = Theme.error, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 18.dp))
                    }
                    s.note?.takeIf { it.isNotEmpty() && !problemCard }?.let {
                        Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 16.dp))
                    }
                }
                if (panel) TvQuickConnectPanel(s, send)
                }
            }
        }
    }
}

private fun de.paulherter.swiftly.rustcore.ServerKind?.toShell(): ServerKind = when (this) {
    de.paulherter.swiftly.rustcore.ServerKind.PLEX -> ServerKind.Plex
    de.paulherter.swiftly.rustcore.ServerKind.EMBY -> ServerKind.Emby
    else -> ServerKind.Jellyfin
}

/** Design `.glow`: 320 dp tall, 1.5 times the screen wide; strength `bright` .32 on the first page, `soft` .20 after. */
@Composable
internal fun TvLoginGlow(color: Color, tint: Color?, strength: Float, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(320.dp).drawBehind {
        val w = size.width
        val ry = 160.dp.toPx()
        ellipseGradient(Offset(w / 2, 0f), w * 0.75f, ry,
            0f to color.copy(alpha = strength), 0.35f to color.copy(alpha = 0.62f * strength), 0.7f to color.copy(alpha = 0.22f * strength), 1f to color.copy(alpha = 0f))
        if (tint != null) ellipseGradient(Offset(w * 1.25f, 0f), w * 0.9f, 192.dp.toPx(),
            0f to tint.copy(alpha = 0.36f), 0.5f to tint.copy(alpha = 0.16f), 1f to tint.copy(alpha = 0f))
    })
}

/** The wordmark of a kind at the given heights, the brands' own files (`brand_*`), never redrawn. */
@Composable
internal fun KindWordmark(kind: ServerKind, jellyfin: Dp, plex: Dp, emby: Dp) {
    when (kind) {
        ServerKind.Jellyfin -> Image(painterResource(R.drawable.brand_jellyfin), null, Modifier.height(jellyfin))
        ServerKind.Plex -> Image(painterResource(R.drawable.brand_plex), null, Modifier.height(plex))
        ServerKind.Emby -> Image(painterResource(R.drawable.brand_emby_word), null, Modifier.height(emby))
    }
}

/**
 * The kind of server the page is about: the brand's wordmark and, when the server has a name, the name beside it, both directly
 * on the page. **No capsule, no fill, no border and no clip** ("keinen extra Hintergrund, das ist cleaner"; a clip
 * cut the logo's corner).
 */
@Composable
internal fun TvKindPill(kind: ServerKind, name: String? = null) {
    Row(Modifier.height(28.dp).semantics { contentDescription = kind.displayName },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        KindWordmark(kind, 26.dp, 20.dp, 18.dp)
        if (!name.isNullOrEmpty()) Text(name, style = TvTheme.tile, color = Theme.fontQuiet, maxLines = 1)
    }
}

@Composable
private fun Body(run: LoginFlowRun, send: (LoginFlowIntent) -> Unit, otherKind: (ServerKind) -> Unit,
                 cameFrom: String?, remember: (String) -> Unit) {
    val s = run.state
    val first = firstFocus()
    when (s.step) {
        LoginFlowStep.WELCOME -> {
            // Focus: the card that was pressed before, else a server in the WLAN (one press), else the first kind.
            val landing = cameFrom ?: s.found.firstOrNull()?.let { "found:${it.address}" } ?: "kind:swiftly"
            val focusFor = { id: String -> if (landing == id) Modifier.focusRequester(first) else Modifier }
            if (s.found.isNotEmpty()) TvOverline(translated("Im WLAN gefunden"))
            s.found.forEach { card ->
                val id = "found:${card.address}"
                TvChoiceCard(focusFor(id), card.name, listOfNotNull("Jellyfin", card.version).joinToString(" ") + " \u00b7 " + translated("im WLAN"), true) {
                    remember(id); send(LoginFlowIntent.PickFound(card))
                }
            }
            if (s.needsSignIn.isNotEmpty()) TvOverline(translated("Neu anmelden"), Modifier.padding(top = if (s.found.isEmpty()) 0.dp else 22.dp))
            s.needsSignIn.forEach { n ->
                val id = "again:${n.address}"
                TvChoiceCard(focusFor(id), n.user, n.address, false) {
                    remember(id); send(LoginFlowIntent.PickNeedsSignIn(n.user, n.address, n.kind))
                }
            }
            if (s.found.isNotEmpty() || s.needsSignIn.isNotEmpty()) TvOverline(translated("Oder selbst wählen"), Modifier.padding(top = 22.dp))
            // tvOS `kindTiles`: two rows of two, the Swiftly Engine first, then Jellyfin; Plex and Emby below.
            Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    TvKindTile(null, focusFor("kind:swiftly")) {
                        remember("kind:swiftly"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY))
                    }
                    TvKindTile(ServerKind.Jellyfin, focusFor("kind:${ServerKind.Jellyfin.raw}")) {
                        remember("kind:${ServerKind.Jellyfin.raw}"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN))
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    // Emby takes the same address page as Jellyfin, in the core's flow (tvOS `pickKind(.emby)`); Plex keeps its page.
                    TvKindTile(ServerKind.Plex, focusFor("kind:${ServerKind.Plex.raw}")) { remember("kind:${ServerKind.Plex.raw}"); otherKind(ServerKind.Plex) }
                    TvKindTile(ServerKind.Emby, focusFor("kind:${ServerKind.Emby.raw}")) {
                        remember("kind:${ServerKind.Emby.raw}"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.EMBY))
                    }
                }
            }
        }
        LoginFlowStep.ADDRESS -> {
            var address by rememberSaveable { mutableStateOf(s.address) }
            val headers = rememberHeaderRow()
            fun connect() { run.syncHeaders(headers); send(LoginFlowIntent.Connect) }
            TvField(address, { address = it; send(LoginFlowIntent.EditAddress(it)) }, "${s.kind.toShell().raw}.beispiel.de",
                    Modifier.width(TvSpec.formWidth).focusRequester(first), imeAction = ImeAction.Go, keyboardAction = { connect() },
                    icon = Glyph.Globe, rest = Theme.raised)
            TvAdvanced(headers, modifier = Modifier.width(TvSpec.formWidth), intro = s.headersIntro)
            TvButton(translated(if (s.working) "Verbinden…" else "Verbinden"), modifier = Modifier.width(TvSpec.formWidth).padding(top = 6.dp), wide = true) { connect() }
        }
        LoginFlowStep.CHECKING, LoginFlowStep.PLEX_OPENING, LoginFlowStep.PLEX_LOADING ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                de.paulherter.swiftly.Spinner(TvSpec.valueIcon)
                Text(translated("Moment…"), style = TvTheme.body, color = Theme.fontQuiet)
            }
        LoginFlowStep.FOUND -> s.serverCard?.let { card ->
            Row(Modifier.width(TvSpec.formWidth).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.area).padding(20.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Symbol(Glyph.CheckmarkCircle, 22.dp, color = Theme.accent)
                Column {
                    Text(card.name, style = TvTheme.button, color = Theme.font, maxLines = 1)
                    Text(card.version ?: card.address, style = TvTheme.small, color = Theme.fontQuiet)
                }
            }
        }
        // tvOS: the question stands on the page itself (title and line above), "Verbinden" is the primary choice.
        LoginFlowStep.INSECURE -> Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            TvButton(translated("Abbrechen")) { send(LoginFlowIntent.Answer(false)) }
            TvButton(translated("Verbinden"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.Answer(true)) }
        }
        // tvOS `problemCardView`: the server in a card with the reason, then "Noch mal versuchen" and the quiet "Adresse ändern".
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE -> {
            Column(Modifier.width(TvSpec.formWidth).padding(vertical = 8.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).padding(16.dp),
                   verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(Modifier.size(56.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.raised), contentAlignment = Alignment.Center) {
                        Symbol(if (s.step == LoginFlowStep.CERTIFICATE) Glyph.Info else Glyph.WlanDisruption, 26.dp, color = Theme.font)
                    }
                    // Server data, not catalog text.
                    Text(s.certificateHost ?: s.serverCard?.name ?: s.address, style = TvTheme.button.copy(fontWeight = FontWeight.SemiBold), color = Theme.font, maxLines = 2,
                         modifier = Modifier.weight(1f))
                }
                (s.line ?: s.error)?.takeIf { it.isNotEmpty() }?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                TvButton(translated("Noch mal versuchen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.Retry) }
                TvButton(translated("Adresse ändern"), quiet = true) { send(LoginFlowIntent.OtherAddress) }
            }
        }
        LoginFlowStep.WRONG_KIND -> {
            TvButton(translated("Noch mal versuchen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.Retry) }
            TvButton(translated("Andere Adresse")) { send(LoginFlowIntent.OtherAddress) }
            TvButton(translated("Weiter")) { send(LoginFlowIntent.SwitchKind) }
        }
        LoginFlowStep.PLEX_FAILED -> TvButton(translated("Erneut versuchen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.PlexSearchAgain) }
        LoginFlowStep.SAVE_FAILED -> TvButton(translated("Erneut versuchen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.Retry) }
        LoginFlowStep.WHO -> {
            Row(horizontalArrangement = Arrangement.spacedBy(28.dp), verticalAlignment = Alignment.Top) {
                s.publicUsers.forEachIndexed { i, u ->
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        TvPickCircle(u.name, u.image, 88.dp, Modifier.then(if (i == 0) Modifier.focusRequester(first) else Modifier)) { send(LoginFlowIntent.PickUser(u.id)) }
                        Text(u.name, style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1, modifier = Modifier.widthIn(max = 120.dp))
                    }
                }
                // Design `addBtn`: "Andere Person" is a circle with a plus, last in the row of people.
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    TvPickCircle(translated("Andere Person"), null, 88.dp, Modifier.then(if (s.publicUsers.isEmpty()) Modifier.focusRequester(first) else Modifier),
                                 custom = { Box(Modifier.size(88.dp).background(Theme.raised), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, 34.dp, color = Theme.font) } }) { send(LoginFlowIntent.OtherUser) }
                    Text(translated("Andere Person"), style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1, modifier = Modifier.widthIn(max = 120.dp))
                }
            }
        }
        LoginFlowStep.PASSWORD -> {
            var user by rememberSaveable { mutableStateOf(s.user) }
            var password by remember { mutableStateOf("") }
            val passwordFocus = remember { FocusRequester() }
            // With a chosen person the password is the first thing to type; with a free name the name is.
            LaunchedEffect(Unit) { if (!s.userEditable) { withFrameNanosWait(); runCatching { passwordFocus.requestFocus() } } }
            if (s.userEditable) {
                TvField(user, { user = it; send(LoginFlowIntent.EditUser(it)) }, translated("Benutzername"),
                        Modifier.width(TvSpec.formWidth).focusRequester(first), content = FieldContent.Username)
            }
            // The field brings its own eye (it only switches the mask), so there is exactly one.
            TvField(password, { password = it; send(LoginFlowIntent.EditPassword(it)) }, translated("Passwort"),
                    Modifier.width(TvSpec.formWidth).focusRequester(passwordFocus), secret = true, imeAction = ImeAction.Go,
                    keyboardAction = { send(LoginFlowIntent.SignIn) }, content = FieldContent.Password, icon = Glyph.Padlock, rest = Theme.raised)
            s.error?.takeIf { it.isNotEmpty() }?.let {
                Text(it, style = TvTheme.small, color = Theme.error, modifier = Modifier.width(TvSpec.formWidth))
            }
            TvButton(translated(if (s.working) "Anmelden…" else "Anmelden")) { send(LoginFlowIntent.SignIn) }
            // tvOS: "Quick Connect" under "Anmelden" while the code is not beside the page.
            if (s.code == null) TvButton(translated("Quick Connect")) { send(LoginFlowIntent.UseQuickConnect) }
        }
        LoginFlowStep.CODE -> {
            val c = s.code
            if (c != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    c.code.orEmpty().forEachIndexed { i, ch ->
                        if (i == 3) Spacer(Modifier.width(10.dp))
                        Box(Modifier.size(58.dp, 78.dp).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.area), contentAlignment = Alignment.Center) {
                            Text(ch.toString(), style = TvTheme.titleLarge.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp), color = Theme.font)
                        }
                    }
                }
                Text(c.remaining, style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet)
                if (c.gaveUp) TvButton(translated("Neuen Code holen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.UseQuickConnect) }
            }
        }
        LoginFlowStep.SIGN_IN_AGAIN -> TvButton(translated("Anmelden"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.Continue) }
        else -> Unit
    }
}

/** Design `.qcp`: the code waits beside the page, nothing to press; only when no new code can be fetched there is a button. */
@Composable
private fun TvQuickConnectPanel(s: de.paulherter.swiftly.rustcore.LoginFlowState, send: (LoginFlowIntent) -> Unit) {
    val c = s.code ?: return
    Column(Modifier.width(300.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).padding(horizontal = 12.dp, vertical = 24.dp),
           horizontalAlignment = Alignment.CenterHorizontally) {
        if (c.gaveUp) {
            Symbol(Glyph.History, 28.dp, color = Theme.fontQuiet)
            Text(translated("Kein neuer Code"), style = TvTheme.titleLarge.copy(fontSize = 20.sp, lineHeight = 24.sp), color = Theme.font, modifier = Modifier.padding(top = 12.dp))
            Text(translated("Swiftly konnte keinen neuen Code holen. Prüf deine Verbindung und versuch es noch mal."), style = TvTheme.body.copy(fontSize = 13.sp, lineHeight = 18.sp),
                 color = Theme.fontVeryQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 8.dp, start = 12.dp, end = 12.dp))
            TvButton(translated("Neuen Code holen"), modifier = Modifier.padding(top = 16.dp)) { send(LoginFlowIntent.UseQuickConnect) }
            return@Column
        }
        Text("Quick Connect", style = TvTheme.small.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.6.sp), color = Theme.fontVeryQuiet)
        Text(translated("Dein Code"), style = TvTheme.titleLarge.copy(fontSize = 20.sp, lineHeight = 24.sp), color = Theme.font, modifier = Modifier.padding(top = 8.dp))
        val digits = c.code ?: "      "
        // Design `.ring`: a rounded track around the code with the accent share running down with the seconds left.
        var total by remember(c.code) { mutableLongStateOf(c.secondsLeft.coerceAtLeast(1L)) }
        if (c.secondsLeft > total) total = c.secondsLeft
        val share = if (c.code == null) 0f else (c.secondsLeft.toFloat() / total).coerceIn(0f, 1f)
        val trackColor = Theme.selected; val progColor = Theme.accent
        Box(Modifier.padding(top = 16.dp).drawBehind {
            val w = 3.dp.toPx(); val inset = w / 2
            val rect = androidx.compose.ui.geometry.Rect(inset, inset, size.width - inset, size.height - inset)
            val path = de.paulherter.swiftly.design.smoothRoundRectPath(rect.topLeft, rect.size, 15.dp.toPx())
            drawPath(path, trackColor, style = androidx.compose.ui.graphics.drawscope.Stroke(w))
            if (share > 0f) {
                val len = androidx.compose.ui.graphics.PathMeasure().apply { setPath(path, false) }
                val seg = androidx.compose.ui.graphics.Path()
                len.getSegment(0f, len.length * share, seg, true)
                drawPath(seg, progColor, style = androidx.compose.ui.graphics.drawscope.Stroke(w, cap = androidx.compose.ui.graphics.StrokeCap.Round))
            }
        }.padding(8.dp)) {
            Row(Modifier.clearAndSetSemantics { contentDescription = translated("Code") + " " + digits.trim().toList().joinToString(" ") },
                horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                digits.forEachIndexed { i, ch ->
                    if (i == 3) Spacer(Modifier.width(3.dp))
                    Box(Modifier.size(36.dp, 48.dp).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.raised), contentAlignment = Alignment.Center) {
                        Text(ch.toString().trim(), style = TvTheme.titleLarge.copy(fontSize = 27.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"), color = Theme.font)
                    }
                }
            }
        }
        Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (c.code != null) Box(Modifier.size(6.dp).clip(CircleShape).background(Theme.accent))
            Text(if (c.code == null) translated("Code wird geholt")
                 else c.waitLine,
                 style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet)
        }
        Text(c.hint, style = TvTheme.body.copy(fontSize = 13.sp, lineHeight = 18.sp),
             color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 16.dp))
    }
}

private suspend fun withFrameNanosWait() { androidx.compose.runtime.withFrameNanos { }; delay(2 * TvTheme.focusDeadline) }

/** Design `.t-over`: the small caps label above a group of choices, left aligned on the wide page. */
@Composable
private fun TvOverline(text: String, modifier: Modifier = Modifier) {
    Text(text.uppercase(), style = TvTheme.small.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 1.54.sp),
         color = Theme.fontVeryQuiet, modifier = modifier.fillMaxWidth().padding(bottom = 8.dp))
}

/** Design `.rc`: a server found in the WLAN or an account to sign in again, one press. The plate carries the brand's own icon. */
@Composable
private fun TvChoiceCard(modifier: Modifier, name: String, under: String, live: Boolean, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = TvTheme.focusMagnifierWide, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).background(tvFocusSurface(focus))
                .padding(start = 12.dp, end = 16.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.size(48.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Color(0xFF17181B)), contentAlignment = Alignment.Center) {
                if (live) Image(painterResource(R.drawable.brand_jellyfin_icon), null, Modifier.size(30.dp))
                else Symbol(Glyph.Person, 22.dp, color = Theme.fontQuiet)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(name, style = TvTheme.button.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.136).sp), color = Theme.font, maxLines = 1)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (live) Box(Modifier.size(7.dp).clip(CircleShape).background(Theme.accent))
                    Text(under, style = TvTheme.small.copy(fontSize = 12.sp), color = Theme.fontVeryQuiet, maxLines = 1)
                }
            }
            Symbol(Glyph.AngleRight, 17.dp, color = if (focus) Theme.font else Theme.fontVeryQuiet, strength = Strength.Semibold)
        }
    }
}

/** Design `.kt`: one of three server kinds as a tile with the brand's own wordmark; Plex and Emby carry the Beta chip. */
@Composable
private fun TvKindTile(kind: ServerKind?, modifier: Modifier, perform: () -> Unit) {
    // `null` is the Swiftly Engine (tvOS `TVKindWordmark(.swiftly)`: the engine's tile mark, 92 pt high). The brands' own files, no badge.
    FocusArea(modifier.size(200.dp, 100.dp).semantics { contentDescription = kind?.shownName ?: "Swiftly Engine" }, magnifier = TvTheme.focusMagnifierWide, perform = perform) { focus ->
        Box(Modifier.fillMaxSize().clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).background(tvFocusSurface(focus)),
            contentAlignment = Alignment.Center) {
            if (kind == null) Image(painterResource(R.drawable.brand_engine), null, Modifier.height(46.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
            else KindWordmark(kind, 46.dp, 35.dp, 38.dp)
        }
    }
}
