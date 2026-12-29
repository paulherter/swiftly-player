package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.LoginPinInput
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.border
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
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
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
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
import de.paulherter.swiftly.ProgressBar
import de.paulherter.swiftly.R
import de.paulherter.swiftly.ServerKind
import de.paulherter.swiftly.Spinner
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.UnreadableAccounts
import de.paulherter.swiftly.rememberHeaderRow
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowState
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.LoginPlexLink
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

/**
 * **The Android TV sign-in, drawn from the core's `LoginFlowState`** (design `Design-Arbeit/login/tv-login.html`, twin of the
 * phone's `LoginFlowPage`). Step, title, line, note, account and error come from the core; the page only labels its buttons.
 * One designed layout per step. Focus starts on the first sensible control of every step; Back goes one step back in the
 * core, and every step puts focus on what was pressed there last (`picks`).
 */
@Composable
fun TvLoginFlowPage(app: SwiftlyApplication, entry: LoginFlowEntry, back: () -> Unit, finished: () -> Unit,
                    startKind: de.paulherter.swiftly.rustcore.ServerKind? = null,
                    /** Servers whose sign-in ran out: their rows stand on the first page, above the kinds. */
                    refused: UnreadableAccounts? = null, signInAgain: (ServerKind, String?, String?) -> Unit = { _, _, _ -> }) {
    val scope = rememberCoroutineScope()
    val run = remember { LoginFlowRun(app, entry, scope, finished, startKind).also { it.setPinInput(LoginPinInput.ANDROID_TV_REMOTE) } }
    // The first checks of an entry (a known server, a kind picked before) are queued in the core until the page stands.
    LaunchedEffect(run) { run.begin() }
    de.paulherter.swiftly.SearchNetworkWhileChoosing(run)
    DisposableEffect(Unit) { onDispose { run.close() } }
    val s = run.state
    val send: (LoginFlowIntent) -> Unit = { run.send(it) }
    val firstWelcome = s.step == LoginFlowStep.WELCOME && entry == LoginFlowEntry.FirstRun
    val canGoBack = s.step != LoginFlowStep.WELCOME_IN && s.step != LoginFlowStep.DONE && s.step != LoginFlowStep.SAVE_FAILED
    /** What was pressed on each step; a step that comes back puts focus there again (tvOS `picks`). */
    var picks by rememberSaveable { mutableStateOf(emptyMap<String, String>()) }
    /** The picture of the person who just signed in, shown on "Hallo, <Name>". */
    var helloImage by remember { mutableStateOf<String?>(null) }
    BackHandler(enabled = !firstWelcome) {
        if (s.step == LoginFlowStep.WELCOME) back() else if (canGoBack) run.back(back)
    }
    LaunchedEffect(s.step) {
        if (s.step == LoginFlowStep.FOUND) { delay(700); send(LoginFlowIntent.FoundShown) }
        if (s.step == LoginFlowStep.WELCOME_IN) {
            // The picture the "Wer schaut?" page showed for the picked person, else the signed-in account's own (tvOS-less).
            helloImage = s.publicUsers.firstOrNull { it.name == s.user }?.image ?: run.helloImage(384)
            delay(1200); send(LoginFlowIntent.Shown)
        }
    }
    val kind = tvPageKind(s); val engine = tvPageIsEngine(s)
    val showPill = s.step in setOf(LoginFlowStep.ADDRESS, LoginFlowStep.CHECKING, LoginFlowStep.FOUND, LoginFlowStep.INSECURE, LoginFlowStep.WRONG_KIND,
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE, LoginFlowStep.WHO, LoginFlowStep.PASSWORD, LoginFlowStep.CODE, LoginFlowStep.SIGN_IN_AGAIN,
        LoginFlowStep.PLEX_OPENING, LoginFlowStep.PLEX_LINK, LoginFlowStep.PLEX_LOADING, LoginFlowStep.PLEX_PROFILES, LoginFlowStep.PLEX_PIN,
        LoginFlowStep.PLEX_SERVERS, LoginFlowStep.PLEX_FAILED)
    val palette = app.looks.palette.value
    // Quick Connect beside "Wer schaut?" and the password (Jellyfin): the code waits without a key press (design `.qcp`).
    val sideOn = (s.step == LoginFlowStep.WHO || s.step == LoginFlowStep.PASSWORD) && kind == ServerKind.Jellyfin
    LaunchedEffect(sideOn) { run.setSideCode(sideOn) }
    val panel = sideOn && s.code != null
    val onWelcome = s.step == LoginFlowStep.WELCOME
    val onHello = s.step == LoginFlowStep.WELCOME_IN || s.step == LoginFlowStep.DONE
    // Only the new step fades in; the one that leaves is gone at once, so the focus can never land on it.
    val calm = motionReduced()
    val opened = remember { booleanArrayOf(false) }
    val fade = remember(if (onHello) LoginFlowStep.DONE else s.step) { Animatable(if (calm || !opened[0]) 1f else 0f) }
    LaunchedEffect(fade) { opened[0] = true; fade.animateTo(1f, tween(TV_STEP_FADE_MS)) }
    // `ModulateAlpha`: no offscreen buffer, which would cut the focus ring at the column's edge.
    val fadeIn = Modifier.graphicsLayer { alpha = fade.value; compositingStrategy = CompositingStrategy.ModulateAlpha }
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page's light (design `.glow`): the look's colour from the top centre, the same for every kind of server (tvOS `LookGlowLayer`).
        TvLoginGlow(palette.glowColor, if (firstWelcome) 0.32f else 0.20f, Modifier.align(Alignment.TopCenter))
        // "Hallo, <Name>": the picture of the person who signed in above the greeting (phone `LoginHelloPage`), the block alone in a
        // box that fills the screen, so its middle is the screen's middle ("nicht mittig").
        if (onHello) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Column(fadeIn.width(TvSpec.messageWidth), horizontalAlignment = Alignment.CenterHorizontally) {
                AccountCircle(s.user, helloImage, 80.dp)
                if (s.title.isNotEmpty()) Text(s.title, style = TvTheme.titleLarge.copy(fontSize = (SwiftlyTokens.TV.Metrics.titleSize * 0.5f).sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp),
                                               color = Theme.fontText, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 20.dp))
                s.line?.takeIf { it.isNotEmpty() }?.let {
                    Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs)))
                }
            }
        }
        if (!onHello) BoxWithConstraints(Modifier.fillMaxSize()) {
            val minH = maxHeight; val pageWidth = maxWidth - 80.dp
            // A row of people takes the whole page, so seven circles stand side by side; beside the Quick Connect code it keeps to its column.
            val peopleWide = !panel && (s.step == LoginFlowStep.WHO || s.step == LoginFlowStep.PLEX_PROFILES)
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = minH).padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.page), vertical = 30.dp),
                   horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(60.dp)) {
                Column(fadeIn.width(if (onWelcome) TvSpec.wideWidth else if (peopleWide) pageWidth else TvSpec.messageWidth), horizontalAlignment = Alignment.CenterHorizontally) {
                    // tvOS header: the app's mark on the welcome page, the server's chip (kind and name) above "Wer schaut" and the
                    // password, the kind's pill elsewhere.
                    if (onWelcome) AppIconMark(56.dp)
                    else if (s.step == LoginFlowStep.WHO || s.step == LoginFlowStep.PASSWORD) TvKindPill(kind, s.serverCard?.name, engine)
                    // The PIN page has the person's picture instead of the wordmark.
                    else if (showPill && s.step != LoginFlowStep.PLEX_PIN) TvKindPill(kind, engine = engine)
                    if (s.step == LoginFlowStep.PASSWORD && !s.userEditable)
                        Box(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.lg))) { AccountCircle(s.user, s.publicUsers.firstOrNull { it.name == s.user }?.image, 80.dp) }
                    // tvOS PIN page: the profile's picture with a ring and the lock mark above its name.
                    if (s.step == LoginFlowStep.PLEX_PIN) Box(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                        AccountCircle(s.title, null, 80.dp)
                        Box(Modifier.size(80.dp).border(2.dp, Theme.font, CircleShape))
                        Box(Modifier.align(Alignment.TopEnd)) { TvLockMark(22.dp) }
                    }
                    if (s.title.isNotEmpty()) Text(s.title, style = TvTheme.titleLarge.copy(fontSize = (SwiftlyTokens.TV.Metrics.titleSize * 0.5f).sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp),
                                                   color = Theme.fontText, textAlign = TextAlign.Center,
                                                   modifier = Modifier.padding(top = if (onWelcome) tvDp(SwiftlyTokens.TV.Spacing.lg) else if (showPill) 14.dp else 0.dp))
                    // tvOS order: the account under the title, then the line; the problem card carries both itself.
                    val problemCard = tvProblemCard(s)
                    s.account?.takeIf { it.isNotEmpty() && !problemCard && s.step != LoginFlowStep.PLEX_PIN }?.let {
                        Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs)))
                    }
                    // A wrong PIN is said above the boxes, in the line's place: the number keyboard covers what stands under them.
                    val pinError = s.pin?.takeIf { s.step == LoginFlowStep.PLEX_PIN }?.let(::tvPinError)
                    if (pinError != null) Text(pinError, style = TvTheme.body, color = Theme.error, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs)))
                    // On the Plex code page the first sentence stands beside the code.
                    else s.line?.takeIf { it.isNotEmpty() && !problemCard && s.step != LoginFlowStep.PLEX_LINK }?.let {
                        Text(it, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs)))
                    }
                    Column(Modifier.padding(top = if (onWelcome) 28.dp else 22.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally,
                           verticalArrangement = Arrangement.spacedBy(if (onWelcome) 0.dp else 14.dp)) {
                        key(s.step) { Body(run, send, picks[s.step.name], refused, signInAgain) { picks = picks + (s.step.name to it) } }
                    }
                    // The password page shows its error in the form, above "Anmelden"; the problem card and a code that gave up carry their own.
                    s.error?.takeIf { it.isNotEmpty() && it != s.line && s.step != LoginFlowStep.PASSWORD && !problemCard && s.code?.gaveUp != true }?.let {
                        Text(it, style = TvTheme.small, color = Theme.error, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 18.dp))
                    }
                    s.note?.takeIf { it.isNotEmpty() && !problemCard }?.let {
                        Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.lg)))
                    }
                    if (s.bannerOffline) Text(translated("Kein Netz"), style = TvTheme.small, color = Theme.fontVeryQuiet, textAlign = TextAlign.Center,
                                              modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm)))
                }
                if (panel) TvQuickConnectPanel(s, send)
                }
            }
        }
    }
}

/** How long a new step fades in. */
private const val TV_STEP_FADE_MS = 280
/** The least width of a second choice under the primary button (tvOS `button`: 320 pt and its padding). */
private val secondWidth = 196.dp

/** The control a step gives the focus to: the one pressed there before while it still stands, else the step's first. */
internal fun tvLoginLanding(pressed: String?, shown: Collection<String>, first: String): String = pressed?.takeIf { it in shown } ?: first

/** The kind the page is about. The core names none on the Plex steps. */
internal fun tvPageKind(s: LoginFlowState): ServerKind = when (s.step) {
    LoginFlowStep.PLEX_OPENING, LoginFlowStep.PLEX_LINK, LoginFlowStep.PLEX_LOADING, LoginFlowStep.PLEX_PROFILES, LoginFlowStep.PLEX_PIN,
    LoginFlowStep.PLEX_SERVERS, LoginFlowStep.PLEX_FAILED -> ServerKind.Plex
    else -> (s.wrongKind ?: s.kind ?: s.serverCard?.kind).toShell()
}

/** The page is about a Swiftly Engine: the shell's kind has no case for it, so the header asks here before it draws a brand. */
internal fun tvPageIsEngine(s: LoginFlowState): Boolean =
    tvPageKind(s) != ServerKind.Plex && (s.wrongKind ?: s.kind ?: s.serverCard?.kind) == de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY

/** The pages whose cause sits on a card and not under the title (tvOS `problemCard`): not reachable, certificate and the two Plex problems. */
internal fun tvProblemCard(s: LoginFlowState): Boolean =
    s.step == LoginFlowStep.CERTIFICATE || s.step == LoginFlowStep.UNREACHABLE || s.step == LoginFlowStep.PLEX_FAILED ||
        s.step == LoginFlowStep.PLEX_SERVERS && s.servers.isEmpty()

private fun de.paulherter.swiftly.rustcore.ServerKind?.toShell(): ServerKind = when (this) {
    de.paulherter.swiftly.rustcore.ServerKind.PLEX -> ServerKind.Plex
    de.paulherter.swiftly.rustcore.ServerKind.EMBY -> ServerKind.Emby
    else -> ServerKind.Jellyfin
}

/** Design `.glow`: 320 dp tall, 1.5 times the screen wide; strength `bright` .32 on the first page, `soft` .20 after. */
@Composable
internal fun TvLoginGlow(color: Color, strength: Float, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(320.dp).drawBehind {
        val w = size.width
        val ry = 160.dp.toPx()
        ellipseGradient(Offset(w / 2, 0f), w * 0.75f, ry,
            0f to color.copy(alpha = strength), 0.35f to color.copy(alpha = 0.62f * strength), 0.7f to color.copy(alpha = 0.22f * strength), 1f to color.copy(alpha = 0f))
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
internal fun TvKindPill(kind: ServerKind, name: String? = null, engine: Boolean = false) {
    Row(Modifier.height(28.dp).semantics { contentDescription = if (engine) "Swiftly" else kind.displayName },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
        if (engine) Image(painterResource(R.drawable.brand_engine), null, Modifier.height(26.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
        else KindWordmark(kind, 26.dp, 20.dp, 18.dp)
        if (!name.isNullOrEmpty()) Text(name, style = TvTheme.tile, color = Theme.fontQuiet, maxLines = 1)
    }
}

@Composable
private fun Body(run: LoginFlowRun, send: (LoginFlowIntent) -> Unit, pressed: String?, refused: UnreadableAccounts?,
                 signInAgain: (ServerKind, String?, String?) -> Unit, remember: (String) -> Unit) {
    val s = run.state
    // The code page has nothing to focus until no new code comes.
    val first = firstFocus(s.step != LoginFlowStep.CODE || s.code?.gaveUp == true)
    val space = SwiftlyTokens.TV.Spacing
    /** The marker of the control that takes the focus, of the ones this step shows. */
    fun spots(start: String, vararg others: String): (String) -> Modifier {
        val landing = tvLoginLanding(pressed, others.toList() + start, start)
        return { id -> if (id == landing) Modifier.focusRequester(first) else Modifier }
    }
    val press = { id: String, intent: LoginFlowIntent -> remember(id); send(intent) }
    when (s.step) {
        LoginFlowStep.WELCOME -> {
            // Focus: what was pressed before, else a server in the WLAN (one press), else the first kind (tvOS `focusFirst`).
            val focusFor = spots(s.found.firstOrNull()?.let { "found:${it.address}" } ?: "kind:swiftly",
                *(s.found.map { "found:${it.address}" } + refused?.rows.orEmpty().indices.map { "again:$it" } +
                    listOf("kind:swiftly") + ServerKind.entries.map { "kind:${it.raw}" }).toTypedArray())
            // Rows stand above the tiles: lower tiles keep the page on one screen.
            val low = s.found.isNotEmpty() || refused != null
            if (s.found.isNotEmpty()) TvOverline(translated("Im WLAN gefunden"))
            s.found.forEach { card -> key(card.rowKey) {
                val id = "found:${card.address}"
                TvChoiceCard(focusFor(id), card.name, listOfNotNull(card.kind.toShell().displayName, card.version).joinToString(" ") + " \u00b7 " + translated("im WLAN"), card.kind.toShell(), true) {
                    press(id, LoginFlowIntent.PickFound(card))
                }
            } }
            if (refused != null) {
                TvOverline(translated("Neu anmelden"), Modifier.padding(top = if (s.found.isNotEmpty()) 22.dp else 0.dp))
                TvSignInAgainRows(refused, { focusFor("again:$it") }, { remember("again:$it") }, signInAgain)
            }
            if (s.found.isNotEmpty()) TvOverline(translated("Oder selbst wählen"), Modifier.padding(top = 22.dp))
            else if (refused != null) Spacer(Modifier.height(22.dp))
            // tvOS `kindTiles`: two rows of two, the Swiftly Engine first, then Jellyfin; Plex and Emby below.
            Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    TvKindTile(null, low, focusFor("kind:swiftly")) {
                        remember("kind:swiftly"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY))
                    }
                    TvKindTile(ServerKind.Jellyfin, low, focusFor("kind:${ServerKind.Jellyfin.raw}")) {
                        remember("kind:${ServerKind.Jellyfin.raw}"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN))
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    TvKindTile(ServerKind.Plex, low, focusFor("kind:${ServerKind.Plex.raw}")) {
                        remember("kind:${ServerKind.Plex.raw}"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.PLEX))
                    }
                    TvKindTile(ServerKind.Emby, low, focusFor("kind:${ServerKind.Emby.raw}")) {
                        remember("kind:${ServerKind.Emby.raw}"); send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.EMBY))
                    }
                }
            }
        }
        LoginFlowStep.ADDRESS -> {
            var address by rememberSaveable { mutableStateOf(s.address) }
            val headers = rememberHeaderRow()
            val focusFor = spots("address", "primary")
            fun connect() { run.syncHeaders(headers); send(LoginFlowIntent.Connect) }
            TvField(address, { address = it; send(LoginFlowIntent.EditAddress(it)) }, "${s.kind.toShell().raw}.beispiel.de",
                    Modifier.width(TvSpec.formWidth).then(focusFor("address")), imeAction = ImeAction.Go, keyboardAction = { connect() },
                    icon = Glyph.Globe, rest = Theme.raised)
            TvAdvanced(headers, modifier = Modifier.width(TvSpec.formWidth), intro = s.headersIntro)
            TvWaitButton(translated("Verbinden"), s.working, Modifier.padding(top = 6.dp), focusFor("primary")) { remember("primary"); connect() }
        }
        LoginFlowStep.CHECKING, LoginFlowStep.PLEX_OPENING, LoginFlowStep.PLEX_LOADING ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                Spinner(TvSpec.valueIcon)
                Text(translated("Moment…"), style = TvTheme.body, color = Theme.fontQuiet)
            }
        LoginFlowStep.FOUND -> s.serverCard?.let { card ->
            Row(Modifier.width(TvSpec.formWidth).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.area).padding(20.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.lg))) {
                Symbol(Glyph.CheckmarkCircle, 22.dp, color = Theme.accent)
                Column {
                    Text(card.name, style = TvTheme.button, color = Theme.fontText, maxLines = 1)
                    Text(card.version ?: card.address, style = TvTheme.small, color = Theme.fontQuiet)
                }
            }
        }
        // tvOS: the question stands on the page itself (title and line above), "Verbinden" is the primary choice.
        LoginFlowStep.INSECURE -> {
            val focusFor = spots("primary", "b:cancel")
            // The pair is wider than the page's text column and stands centred over it.
            Row(Modifier.wrapContentWidth(unbounded = true), horizontalArrangement = Arrangement.spacedBy(tvDp(space.md))) {
                TvButton(translated("Abbrechen"), modifier = focusFor("b:cancel").width(secondWidth), wide = true) { press("b:cancel", LoginFlowIntent.Answer(false)) }
                TvButton(translated("Verbinden"), modifier = focusFor("primary").width(TvSpec.formWidth), wide = true) { press("primary", LoginFlowIntent.Answer(true)) }
            }
        }
        // tvOS `problemCardView`: the server in a card with the reason, then "Erneut versuchen" and the quiet "Adresse ändern".
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE -> {
            val focusFor = spots("primary", "b:link")
            TvProblemCard(s)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.lg))) {
                TvButton(translated("Erneut versuchen"), modifier = focusFor("primary")) { press("primary", LoginFlowIntent.Retry) }
                TvButton(translated("Adresse ändern"), modifier = focusFor("b:link"), quiet = true) { press("b:link", LoginFlowIntent.OtherAddress) }
            }
        }
        LoginFlowStep.WRONG_KIND -> {
            val focusFor = spots("primary", "b:address", "b:switch")
            TvButton(translated("Erneut versuchen"), modifier = focusFor("primary").width(TvSpec.formWidth), wide = true) { press("primary", LoginFlowIntent.Retry) }
            TvButton(translated("Andere Adresse"), modifier = focusFor("b:address").width(secondWidth), wide = true) { press("b:address", LoginFlowIntent.OtherAddress) }
            TvButton(translated("Weiter"), modifier = focusFor("b:switch").width(secondWidth), wide = true) { press("b:switch", LoginFlowIntent.SwitchKind) }
        }
        LoginFlowStep.PLEX_FAILED -> {
            TvProblemCard(s)
            TvButton(translated("Erneut versuchen"), modifier = Modifier.focusRequester(first).width(TvSpec.formWidth), wide = true) { send(LoginFlowIntent.PlexSearchAgain) }
        }
        LoginFlowStep.SAVE_FAILED -> TvButton(translated("Erneut versuchen"), modifier = Modifier.focusRequester(first).width(TvSpec.formWidth), wide = true) { send(LoginFlowIntent.Retry) }
        LoginFlowStep.WHO -> {
            val people = s.publicUsers.map { "user:${it.rowKey}" }
            val focusFor = spots(people.firstOrNull() ?: "other", "other", *people.toTypedArray())
            // More people than fit scroll with the focus (as the Plex profiles do); "Andere Person" is always reached at the end.
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(tvDp(SwiftlyTokens.TV.Spacing.sm)), horizontalArrangement = Arrangement.spacedBy(if (s.code != null) tvDp(SwiftlyTokens.TV.Spacing.lg) else 20.dp), verticalAlignment = Alignment.Top) {
                s.publicUsers.forEach { u -> key(u.rowKey) {
                    TvPerson(u.name) { TvPickCircle(u.name, u.image, personSize, focusFor("user:${u.rowKey}")) { press("user:${u.rowKey}", LoginFlowIntent.PickUser(u.id)) } }
                } }
                // Design `addBtn`: "Andere Person" is a circle with a plus, last in the row of people.
                TvPerson(translated("Andere Person")) {
                    TvPickCircle(translated("Andere Person"), null, personSize, focusFor("other"),
                                 custom = { Box(Modifier.size(personSize).background(Theme.area), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, tvDp(SwiftlyTokens.TV.Metrics.titleSize), color = Theme.font) } }) {
                        press("other", LoginFlowIntent.OtherUser)
                    }
                }
            }
        }
        LoginFlowStep.PASSWORD -> {
            var user by rememberSaveable { mutableStateOf(s.user) }
            var password by remember { mutableStateOf("") }
            // With a chosen person the password is the first thing to type; with a free name the name is.
            val focusFor = if (s.userEditable) spots("user", "primary", "b:quick") else spots("password", "primary", "b:quick")
            if (s.userEditable) {
                TvField(user, { user = it; send(LoginFlowIntent.EditUser(it)) }, translated("Benutzername"),
                        Modifier.width(TvSpec.formWidth).then(focusFor("user")), content = FieldContent.Username, icon = Glyph.Person, rest = Theme.raised)
            }
            // The field brings its own eye (it only switches the mask), so there is exactly one.
            TvField(password, { password = it; send(LoginFlowIntent.EditPassword(it)) }, translated("Passwort"),
                    Modifier.width(TvSpec.formWidth).then(focusFor("password")), secret = true, imeAction = ImeAction.Go,
                    keyboardAction = { send(LoginFlowIntent.SignIn) }, content = FieldContent.Password, icon = Glyph.Padlock, rest = Theme.raised)
            s.error?.takeIf { it.isNotEmpty() }?.let {
                Text(it, style = TvTheme.small, color = Theme.error, modifier = Modifier.width(TvSpec.formWidth))
            }
            TvWaitButton(translated("Anmelden"), s.working, focus = focusFor("primary")) { press("primary", LoginFlowIntent.SignIn) }
            // tvOS: "Quick Connect" under "Anmelden" while the code is not beside the page and the server has it switched on.
            if (s.quickConnect) TvButton(translated("Quick Connect"), modifier = focusFor("b:quick").width(secondWidth), wide = true) { press("b:quick", LoginFlowIntent.UseQuickConnect) }
        }
        LoginFlowStep.CODE -> {
            val c = s.code
            if (c != null) {
                TvCodeBoxes(c.code.orEmpty(), split = 3, slots = 6)
                ProgressBar(c.fraction, Modifier.width(300.dp), round = true)
                if (c.gaveUp) TvButton(translated("Neuen Code holen"), modifier = Modifier.focusRequester(first).padding(top = tvDp(space.sm)).width(TvSpec.formWidth), wide = true) { send(LoginFlowIntent.UseQuickConnect) }
            }
        }
        LoginFlowStep.PLEX_LINK -> {
            s.plexLink?.let { TvPlexCode(it) }
            TvButton(translated("Neuen Code holen"), modifier = Modifier.focusRequester(first)) { send(LoginFlowIntent.PlexOtherAccount) }
        }
        LoginFlowStep.PLEX_PROFILES -> {
            val people = s.profiles.map { "profile:${it.rowKey}" }
            // Back from the PIN or the servers lands on the profile that was picked.
            val focusFor = spots(people.firstOrNull().orEmpty(), *people.toTypedArray())
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(8.dp), horizontalArrangement = Arrangement.spacedBy(tvDp(space.tileGap)), verticalAlignment = Alignment.Top) {
                s.profiles.forEach { p -> key(p.rowKey) {
                    TvPerson(p.name) {
                        TvPickCircle(p.name, p.image, personSize, focusFor("profile:${p.rowKey}"),
                                     description = if (p.protected) p.name + ", " + translated("Mit PIN") else p.name,
                                     overlay = { if (p.protected) TvLockMark(18.dp) }) { press("profile:${p.rowKey}", LoginFlowIntent.PlexPickProfile(p.id)) }
                    }
                } }
            }
        }
        LoginFlowStep.PLEX_PIN -> s.pin?.let { TvPinEntry(it, send) }
        LoginFlowStep.PLEX_SERVERS ->
            if (s.servers.isEmpty()) {
                val focusFor = spots("primary", "b:link")
                TvProblemCard(s)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.lg))) {
                    TvButton(translated("Noch mal suchen"), modifier = focusFor("primary")) { press("primary", LoginFlowIntent.PlexSearchAgain) }
                    TvButton(translated("Anderes Plex-Konto"), modifier = focusFor("b:link"), quiet = true) { press("b:link", LoginFlowIntent.PlexOtherAccount) }
                }
            } else Column(Modifier.width(TvSpec.formWidth)) {
                val rows = s.servers.map { "server:${it.rowKey}" }
                val focusFor = spots(rows.first(), *rows.toTypedArray())
                s.servers.forEachIndexed { i, server -> key(server.rowKey) {
                    // The tapped row stays focusable while it is tried, so the focus stays on it; only the others are locked.
                    TvPlexServerRow(server, s.servers.none { it.connecting } || server.connecting, focusFor(rows[i])) {
                        press(rows[i], LoginFlowIntent.PlexTapServer(i.toUInt()))
                    }
                } }
            }
        LoginFlowStep.SIGN_IN_AGAIN -> {
            TvAccountCard(s)
            TvButton(translated("Anmelden"), modifier = Modifier.focusRequester(first).width(TvSpec.formWidth), wide = true) { send(LoginFlowIntent.Continue) }
        }
        else -> Unit
    }
}

/**
 * tvOS `button(busy:)`, the primary button of the address and the password page: while it waits a spinner stands before its word.
 * The button keeps its size and the focus; its own word makes room for the two.
 */
@Composable
private fun TvWaitButton(text: String, busy: Boolean, modifier: Modifier = Modifier, focus: Modifier = Modifier, perform: () -> Unit) {
    var lit by remember { mutableStateOf(false) }
    Box(modifier.width(TvSpec.formWidth), contentAlignment = Alignment.Center) {
        TvButton(text, modifier = if (busy) focus.fillMaxWidth().semantics { contentDescription = text } else focus.fillMaxWidth(),
                 wide = true, wordsPending = busy, focusChanged = { lit = it }, perform = perform)
        if (busy) Row(Modifier.clearAndSetSemantics { }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
            val ink = if (lit) Theme.reason else SwiftlyTokens.Colors.textOnGlass.color
            Spinner(16.dp, ink)
            Text(text, style = TvTheme.button, color = ink, maxLines = 1)
        }
    }
}

/** tvOS `plexCode`: the QR code of the link for the phone in hand, beside it where to type the code, the code and the time left. */
@Composable
internal fun TvPlexCode(link: LoginPlexLink) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvSpec.plexWaitingGap)) {
        // The sentence and the code beside it say the same to a screen reader.
        if (link.url.isNotEmpty()) Box(Modifier.clearAndSetSemantics { }) { QrCode(link.url, TvSpec.plexQrSize, description = "", frame = TvSpec.plexQrInset * 2) }
        Column(verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md))) {
            Text(translated("Geh auf %s und gib diesen Code ein.", "plex.tv/link"), style = TvTheme.body, color = Theme.fontText)
            link.code?.takeIf { it.isNotEmpty() }?.let { TvCodeBoxes(it) }
            Text(plexWaitLine(link.secondsLeft), style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontVeryQuiet)
        }
    }
}

/** "Warte auf Plex · noch 14:05", without the time while it is not known. */
internal fun plexWaitLine(secondsLeft: Long?): String {
    val left = secondsLeft?.coerceAtLeast(0L) ?: return translated("Warte auf Plex")
    return translated("Warte auf Plex · noch %d:%s", left / 60, (left % 60).toString().padStart(2, '0'))
}

/** tvOS `problemCardView`: whose problem it is (the server, else the Plex account; data, not catalog text) and below it the reason. */
@Composable
private fun TvProblemCard(s: LoginFlowState) {
    val glyph = if (s.step == LoginFlowStep.CERTIFICATE) Glyph.Info else Glyph.WlanDisruption
    val head = s.certificateHost ?: s.serverCard?.name ?: s.address.ifEmpty { s.account.orEmpty() }
    TvLoginCard(glyph, head) {
        (s.line ?: s.error)?.takeIf { it.isNotEmpty() }?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
    }
}

/** Whose sign-in is gone on the page that signs a known account in again (tvOS `accountCard`): the person with the address below, else the address. */
@Composable
private fun TvAccountCard(s: LoginFlowState) {
    val name = s.user.ifEmpty { s.address }
    if (name.isNotEmpty()) TvLoginCard(Glyph.Person, name, under = s.address.takeIf { s.user.isNotEmpty() && it.isNotEmpty() })
}

/** The card of the sign-in pages: a symbol on its plate, a name with [under] below it, then [content] over the whole width. */
@Composable
private fun TvLoginCard(glyph: Glyph, head: String, under: String? = null, content: @Composable ColumnScope.() -> Unit = {}) {
    Column(Modifier.width(TvSpec.formWidth).padding(vertical = 8.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).padding(tvDp(SwiftlyTokens.TV.Spacing.lg)),
           verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md))) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.md))) {
            Box(Modifier.size(56.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.raised), contentAlignment = Alignment.Center) {
                Symbol(glyph, 26.dp, color = Theme.font)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.guideCellGap))) {
                Text(head, style = TvTheme.button.copy(fontWeight = FontWeight.SemiBold), color = Theme.fontText, maxLines = 2)
                if (under != null) Text(under, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 2)
            }
        }
        content()
    }
}

/** The circles of "Wer schaut?" and the Plex profiles (tvOS 120 pt). */
private val personSize = 60.dp

/** A person of the sign-in: the circle and the name under it, two lines at most. */
@Composable
private fun TvPerson(name: String, circle: @Composable () -> Unit) {
    Column(Modifier.width(80.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
        circle()
        Text(name, style = TvTheme.small.copy(fontWeight = FontWeight.Medium), color = Theme.fontQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis,
             textAlign = TextAlign.Center)
    }
}

/** One box per character of a code, with a wider gap after [split]; [slots] boxes at least, empty while the code is fetched. Read out as one code, letter by letter. */
@Composable
internal fun TvCodeBoxes(code: String, split: Int = 0, slots: Int = 0) {
    Row(Modifier.clearAndSetSemantics { contentDescription = translated("Code") + " " + code.toList().joinToString(" ") },
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        for (i in 0 until maxOf(slots, code.length)) {
            if (split > 0 && i == split) Spacer(Modifier.width(10.dp))
            Box(Modifier.size(58.dp, 78.dp).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.area), contentAlignment = Alignment.Center) {
                Text(code.getOrNull(i)?.toString().orEmpty(), style = TvTheme.codeLetter, color = Theme.fontText)
            }
        }
    }
}

/** On a picture's upper right edge: a small field, not a circle (round is only what is a picture). */
@Composable
private fun TvLockMark(size: Dp) {
    Box(Modifier.size(size).background(Theme.area, smoothRoundedShape(TvTheme.cornerSmall)), contentAlignment = Alignment.Center) {
        Symbol(Glyph.Padlock, size / 2, color = Theme.font, strength = Strength.Medium)
    }
}

/** tvOS `serverChoice`: a server of the Plex account as a settings row, under the name whose it is and where it is reached; while it is tried a spinner, and when it did not answer the row says so. */
@Composable
private fun TvPlexServerRow(server: de.paulherter.swiftly.rustcore.LoginPlexServer, enabled: Boolean, modifier: Modifier, perform: () -> Unit) {
    TvSettingsRow(modifier, enabled = enabled, spacing = 12.dp, perform = perform) { focus ->
        val ink = if (focus) Theme.reason else Theme.font
        Symbol(Glyph.Server, TvSpec.rowSymbol, color = ink, strength = Strength.Medium)
        Column(Modifier.weight(1f).padding(vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(server.name, style = SettingsLook.rowText, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // On the white focus surface the error keeps the dark ink, as every row there.
            Text(de.paulherter.swiftly.plexServerLine(server), style = TvTheme.small, color = if (server.unreachable) (if (focus) ink else Theme.error) else ink.copy(alpha = 0.7f),
                 maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (server.connecting) Spinner(16.dp, ink)
    }
}

/** Design `.qcp`: the code waits beside the page, nothing to press; only when no new code can be fetched there is a button. */
@Composable
private fun TvQuickConnectPanel(s: de.paulherter.swiftly.rustcore.LoginFlowState, send: (LoginFlowIntent) -> Unit) {
    val c = s.code ?: return
    Column(Modifier.width(300.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.md), vertical = tvDp(SwiftlyTokens.TV.Spacing.xl)),
           horizontalAlignment = Alignment.CenterHorizontally) {
        if (c.gaveUp) {
            Box(Modifier.size(100.dp).clip(CircleShape).background(Theme.area), contentAlignment = Alignment.Center) { Symbol(Glyph.History, 44.dp, color = Theme.fontQuiet) }
            Text(translated("Kein neuer Code"), style = TvTheme.titleLarge.copy(fontSize = 20.sp, letterSpacing = TvTheme.groupTitle.letterSpacing, lineHeight = 24.sp), color = Theme.fontText, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.tileGap)))
            Text(translated("Swiftly konnte keinen neuen Code holen. Prüf deine Verbindung und versuch es noch mal."), style = TvTheme.body.copy(fontSize = 13.sp, lineHeight = 18.sp),
                 color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm), start = tvDp(SwiftlyTokens.TV.Spacing.md), end = tvDp(SwiftlyTokens.TV.Spacing.md)))
            TvButton(translated("Neuen Code holen"), modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xl))) { send(LoginFlowIntent.UseQuickConnect) }
            return@Column
        }
        Text("Quick Connect", style = TvTheme.small.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.6.sp), color = Theme.fontVeryQuiet)
        Text(translated("Dein Code"), style = TvTheme.titleLarge.copy(fontSize = (SwiftlyTokens.TV.Metrics.stateTitle * 0.5f).sp, letterSpacing = TvTheme.groupTitle.letterSpacing, lineHeight = 24.sp), color = Theme.fontText, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm)))
        val digits = c.code ?: "      "
        // While a code is fetched the empty boxes breathe (tvOS `SwiftlyMotion.breath`).
        val breath = if (c.code == null && !motionReduced()) rememberInfiniteTransition(label = "code").animateFloat(1f, 0.45f,
            infiniteRepeatable(tween((SwiftlyTokens.Motion.skeleton.response * 1000).toInt(), easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "code")
            else remember { mutableFloatStateOf(1f) }
        // Design `.ring`: a rounded track around the code with the accent share running down with the seconds left.
        var total by remember(c.code) { mutableLongStateOf(c.secondsLeft.coerceAtLeast(1L)) }
        if (c.secondsLeft > total) total = c.secondsLeft
        val share = if (c.code == null) 0f else (c.secondsLeft.toFloat() / total).coerceIn(0f, 1f)
        val trackColor = Theme.selected; val progColor = Theme.accent
        Box(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.lg)).drawBehind {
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
        }.padding(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
            Row(Modifier.graphicsLayer { alpha = breath.value }.clearAndSetSemantics { contentDescription = translated("Code") + " " + digits.trim().toList().joinToString(" ") },
                horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                digits.forEachIndexed { i, ch ->
                    if (i == 3) Spacer(Modifier.width(3.dp))
                    Box(Modifier.size(36.dp, 48.dp).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.raised), contentAlignment = Alignment.Center) {
                        Text(ch.toString().trim(), style = TvTheme.titleLarge.copy(fontSize = 27.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"), color = Theme.fontText)
                    }
                }
            }
        }
        Row(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.md)), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (c.code != null) Box(Modifier.size(6.dp).clip(CircleShape).background(Theme.accent))
            Text(if (c.code == null) translated("Code wird geholt")
                 else c.waitLine,
                 style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet)
        }
        Text(c.hint, style = TvTheme.body.copy(fontSize = (SwiftlyTokens.TV.Metrics.tileFont * 0.5f).sp, lineHeight = 18.sp),
             color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.lg)))
    }
}

/** Design `.t-over`: the small caps label above a group of choices, left aligned on the wide page. */
@Composable
private fun TvOverline(text: String, modifier: Modifier = Modifier) {
    Text(text.uppercase(), style = TvTheme.small.copy(fontSize = (SwiftlyTokens.TV.Metrics.groupFont * 0.5f).sp, fontWeight = FontWeight.SemiBold, letterSpacing = 1.54.sp),
         color = Theme.fontVeryQuiet, modifier = modifier.fillMaxWidth().padding(bottom = tvDp(SwiftlyTokens.TV.Spacing.sm)))
}

/** One card per server whose sign-in ran out, the core's sentence under them (tvOS `TVLoginFlowView`); a press opens that server's sign-in
 *  with the address and user name the core kept, never the password. */
@Composable
internal fun TvSignInAgainRows(found: UnreadableAccounts, modifierOf: (Int) -> Modifier = { Modifier }, pressed: (Int) -> Unit = {}, open: (ServerKind, String?, String?) -> Unit) {
    found.rows.forEachIndexed { index, row ->
        val kind = ServerKind.from(row.kind)
        TvChoiceCard(modifierOf(index), kind.displayName, row.under, kind, false) { pressed(index); open(kind, row.address, row.user) }
    }
    found.notice?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.fillMaxWidth().padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm))) }
}

/** Design `.rc`: a server found in the WLAN or an account to sign in again, one press. The plate carries the brand's own icon. */
@Composable
private fun TvChoiceCard(modifier: Modifier, name: String, under: String, kind: ServerKind, live: Boolean, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).background(tvFocusSurface(focus))
                .padding(start = tvDp(SwiftlyTokens.TV.Spacing.md), end = tvDp(SwiftlyTokens.TV.Spacing.lg), top = tvDp(SwiftlyTokens.TV.Spacing.md), bottom = tvDp(SwiftlyTokens.TV.Spacing.md)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            TvKindPlate(kind)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(name, style = TvTheme.button.copy(fontSize = (SwiftlyTokens.TV.Metrics.catFont * 0.5f).sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.136).sp), color = Theme.fontText, maxLines = 1)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (live) Box(Modifier.size(7.dp).clip(CircleShape).background(Theme.accent))
                    Text(under, style = TvTheme.small.copy(fontSize = (SwiftlyTokens.TV.Metrics.capFont * 0.5f).sp), color = Theme.fontVeryQuiet, maxLines = 1)
                }
            }
            Symbol(Glyph.AngleRight, 17.dp, color = if (focus) Theme.font else Theme.fontVeryQuiet, strength = Strength.Semibold)
        }
    }
}

/** The dark plate with a kind's own mark on a server's row (tvOS `TVKindPlate`). */
@Composable
internal fun TvKindPlate(kind: ServerKind, size: Dp = 48.dp) {
    Box(Modifier.size(size).clip(smoothRoundedShape(TvTheme.cornerArea)).background(SwiftlyTokens.Colors.surfaceMark.color), contentAlignment = Alignment.Center) {
        when (kind) {
            ServerKind.Jellyfin -> Image(painterResource(R.drawable.brand_jellyfin_icon), null, Modifier.height(size * 0.62f))
            ServerKind.Plex -> Image(painterResource(R.drawable.brand_plex), null, Modifier.width(size * 0.7f))
            ServerKind.Emby -> Image(painterResource(R.drawable.brand_emby), null, Modifier.height(size * 0.62f))
        }
    }
}

/** Design `.kt`: one of three server kinds as a tile with the brand's own wordmark; Plex and Emby carry the Beta chip. */
@Composable
private fun TvKindTile(kind: ServerKind?, low: Boolean, modifier: Modifier, perform: () -> Unit) {
    // `null` is the Swiftly Engine (tvOS `TVKindWordmark(.swiftly)`: the engine's tile mark, 92 pt high). The brands' own files, no badge.
    FocusArea(modifier.size(200.dp, if (low) 80.dp else 100.dp).semantics { contentDescription = kind?.shownName ?: "Swiftly Engine" }, magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        Box(Modifier.fillMaxSize().clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.groupsArea).background(tvFocusSurface(focus)),
            contentAlignment = Alignment.Center) {
            if (kind == null) Image(painterResource(R.drawable.brand_engine), null, Modifier.height(46.dp), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
            else KindWordmark(kind, 46.dp, 35.dp, 38.dp)
        }
    }
}
