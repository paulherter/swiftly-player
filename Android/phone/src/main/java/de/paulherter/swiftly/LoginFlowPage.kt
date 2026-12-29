package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import androidx.lifecycle.repeatOnLifecycle
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyAskDialog
import de.paulherter.swiftly.design.parts.SwiftlyCode
import de.paulherter.swiftly.design.parts.SwiftlyFieldKind
import de.paulherter.swiftly.design.parts.SwiftlyKindChoice
import de.paulherter.swiftly.design.parts.SwiftlyKindGrid
import de.paulherter.swiftly.design.parts.SwiftlyLoginAvatar
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlyServerCard
import de.paulherter.swiftly.design.parts.SwiftlyServerCardStatus
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import de.paulherter.swiftly.design.parts.SwiftlySwitcher
import de.paulherter.swiftly.design.parts.SwiftlySwitcherMode
import de.paulherter.swiftly.design.parts.SwiftlySwitcherOther
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import de.paulherter.swiftly.design.parts.swiftlyShake
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowState
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.ServerCardInfo
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import androidx.compose.ui.graphics.asImageBitmap
import coil3.request.allowHardware
import coil3.toBitmap
import kotlinx.coroutines.delay

/**
 * **The sign-in of every server kind, drawn from the core's `LoginFlowState`** (twin of `LoginFlowView.swift` / `LoginPages.swift`).
 * One `when` over the core's step, every step its own page on the form frame (`Subpage(app, form = …)`): the glow, one big thing
 * (the server card, the code, the people), one short line and the buttons in the dock. Title, line, note, account and error come
 * from the core, the page only labels its buttons. Built from the design parts: `SwiftlyField`, `SwiftlyButton`, `SwiftlyServerCard`,
 * `SwiftlyCode`, `SwiftlySwitcher`, `SwiftlyKindGrid`, `SwiftlyLoginTitle`, `SwiftlyAskDialog`.
 * [startKind]: the kind is known but its address is not (Plex has none), so the flow opens on that kind's first page and the arrow there leaves it. [unreadable]: what a tap on an account the core
 * could not read does (first start only; its rows stand above the kinds, iOS `UnreadableAccountsSection`).
 */
@Composable
fun LoginFlowPage(app: SwiftlyApplication, entry: LoginFlowEntry, back: () -> Unit, finished: () -> Unit,
                  startKind: de.paulherter.swiftly.rustcore.ServerKind? = null, unreadable: ((ServerKind, String?, String?) -> Unit)? = null) {
    val scope = rememberCoroutineScope()
    val run = remember { LoginFlowRun(app, entry, scope, finished, startKind) }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { run.close() } }
    LaunchedEffect(run) { run.begin() }
    SearchNetworkWhileChoosing(run)
    val s = run.state
    val send: (LoginFlowIntent) -> Unit = { run.send(it) }
    val firstWelcome = s.step == LoginFlowStep.WELCOME && entry == LoginFlowEntry.FirstRun
    val canGoBack = s.step != LoginFlowStep.WELCOME_IN && s.step != LoginFlowStep.DONE
    fun leave() = when {
        s.step == LoginFlowStep.WELCOME -> if (!firstWelcome) back() else Unit
        !canGoBack -> Unit
        else -> run.back(back)  // nothing earlier in the core: the arrow leaves the flow (iOS `LoginFlowView.page`)
    }
    BackHandler(enabled = !firstWelcome) { leave() }
    // The greeting as it stood while "Hallo, <Name>" showed (iOS `LoginFlowView.hello`): drawn unchanged through the hand-over, so
    // name and picture do not change under the fade.
    var hello by remember { mutableStateOf<HelloShot?>(null) }
    val context = androidx.compose.ui.platform.LocalContext.current
    LaunchedEffect(s.step) {
        if (s.step == LoginFlowStep.FOUND) { delay(700); send(LoginFlowIntent.FoundShown) }
        if (s.step == LoginFlowStep.WELCOME_IN) {
            // The picture the "Wer schaut?" page showed for the picked person, else the signed-in account's own (iOS `helloImage`).
            val address = s.publicUsers.firstOrNull { it.name == s.user }?.image ?: run.helloImage(384)
            // The picture is fetched before the greeting shows, so it stands in the first frame (iOS reads it from the image cache the
            // sign-in page filled). A picture that does not arrive within a second is left out; the initial stays.
            val picture = address?.let { a ->
                kotlinx.coroutines.withTimeoutOrNull(1000) {
                    kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                        (coil3.SingletonImageLoader.get(context).execute(coil3.request.ImageRequest.Builder(context).data(a).size(384).allowHardware(false).build())
                            as? coil3.request.SuccessResult)?.image?.toBitmap()?.asImageBitmap()?.let { androidx.compose.ui.graphics.painter.BitmapPainter(it) }
                    }
                }
            }
            hello = HelloShot(s, picture)
            delay(1200); send(LoginFlowIntent.Shown)
        }
    }
    // Opened from Settings the flow is a subpage like the others: its title, and its first arrow leaves it (iOS `LoginFlowView.title(for:)`).
    val chromeTitle = when (entry) {
        LoginFlowEntry.AddServer -> translated("Server hinzufügen")
        is LoginFlowEntry.AddAccount -> translated("Konto hinzufügen")
        else -> null
    }
    val headers = rememberHeaderRow()
    LaunchedEffect(run.headersLeft) { if (run.headersLeft > 0) headers.clear() }
    val page = LoginPageContext(app, run, s, send, chromeTitle, headers, if (canGoBack && !firstWelcome) ({ leave() }) else null)
    when (s.step) {
        LoginFlowStep.WELCOME -> page.Welcome(firstWelcome, unreadable)
        LoginFlowStep.ADDRESS -> page.Address()
        LoginFlowStep.CHECKING, LoginFlowStep.FOUND, LoginFlowStep.INSECURE -> page.Check()
        LoginFlowStep.WRONG_KIND, LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE, LoginFlowStep.PLEX_FAILED, LoginFlowStep.SAVE_FAILED -> page.Problem()
        LoginFlowStep.WHO -> page.Who()
        LoginFlowStep.PASSWORD -> page.Password()
        LoginFlowStep.CODE -> page.Code()
        // Until the picture has been fetched the page stays empty rather than showing the initial first.
        LoginFlowStep.WELCOME_IN, LoginFlowStep.DONE -> if (hello != null || s.step == LoginFlowStep.DONE) page.Hello(hello?.state ?: s, hello?.picture) else Box(Modifier.fillMaxSize())
        LoginFlowStep.SIGN_IN_AGAIN -> page.SignInAgain()
        LoginFlowStep.PLEX_OPENING, LoginFlowStep.PLEX_LINK, LoginFlowStep.PLEX_LOADING, LoginFlowStep.PLEX_PROFILES, LoginFlowStep.PLEX_PIN,
        LoginFlowStep.PLEX_SERVERS -> LoginPlexPage(app, run, s, send, chromeTitle, page.leave)
    }
}

/** Searches the local network while the first page of the sign-in stands on screen, on phone, tablet and TV; not in the background. */
@Composable
internal fun SearchNetworkWhileChoosing(run: LoginFlowRun) {
    val choosing = run.state.step == LoginFlowStep.WELCOME
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(run, choosing, lifecycle) {
        if (choosing) lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) { run.searchNetwork() }
    }
}

private fun de.paulherter.swiftly.rustcore.ServerKind?.toShell(): ServerKind = when (this) {
    de.paulherter.swiftly.rustcore.ServerKind.PLEX -> ServerKind.Plex
    de.paulherter.swiftly.rustcore.ServerKind.EMBY -> ServerKind.Emby
    else -> ServerKind.Jellyfin
}

/** The core's name of a kind. */
internal fun ServerKind.toCore(): de.paulherter.swiftly.rustcore.ServerKind = when (this) {
    ServerKind.Plex -> de.paulherter.swiftly.rustcore.ServerKind.PLEX
    ServerKind.Emby -> de.paulherter.swiftly.rustcore.ServerKind.EMBY
    ServerKind.Jellyfin -> de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN
}

/** Spacing of the pages, all from the design's spacing tokens (iOS `Gap`). */
internal object Gap {
    val title get() = SwiftlyTokens.Spacing.blockGap.dp
    val block get() = SwiftlyTokens.Spacing.cardGap.dp
    val small get() = SwiftlyTokens.Spacing.sm.dp
    val big get() = SwiftlyTokens.Spacing.xl.dp
    val field get() = SwiftlyTokens.Spacing.md.dp
}

/**
 * **One image slot at the top of every sign-in page** (iOS `LoginSlot`, LoginPages.swift:66): the avatar, the app mark or the
 * server's logo sits in it, a page without one leaves it empty, so the title stands at the same height on every page.
 */
@Composable
internal fun LoginSlot(content: @Composable () -> Unit = {}) {
    Box(Modifier.fillMaxWidth().height(112.dp), contentAlignment = androidx.compose.ui.Alignment.Center) { content() }
}

/** The kind's logo in the slot, only when the core names a kind (iOS `if let kind = s.kind { AppParts.kindPill(kind) }`). */
@Composable
private fun KindSlotMark(kind: de.paulherter.swiftly.rustcore.ServerKind?) {
    when (kind) {
        null -> {}
        de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY -> EnginePill()
        else -> KindPill(kind.toShell())
    }
}

/** What every page of the flow shares: the core's state, the way to send an intent, the frame's title and arrow. */
private class LoginPageContext(
    val app: SwiftlyApplication, val run: LoginFlowRun, val s: LoginFlowState, val send: (LoginFlowIntent) -> Unit,
    val chromeTitle: String?, val headers: androidx.compose.runtime.snapshots.SnapshotStateList<HeaderRow>, val leave: (() -> Unit)?,
) {
    private val kind: ServerKind get() = (s.wrongKind ?: s.kind ?: s.serverCard?.kind).toShell()

    /** The headline block; the subpage header already says "Server hinzufügen", so the headline would only repeat it. */
    @Composable
    private fun Title(text: String = s.title, line: String? = s.line, note: String? = s.note, account: String? = s.account, modifier: Modifier = Modifier) =
        SwiftlyLoginTitle(text.takeIf { it != chromeTitle }, modifier, line, account, note, AppLogin.look)

    /** The server card of a step: the kind's mark, what is known about the server, one dot with a word. */
    @Composable
    private fun ServerCardOf(kind: ServerKind, info: ServerCardInfo?, address: String, modifier: Modifier = Modifier) {
        val place = info?.let { if (it.reachedLocal) translated("im WLAN") else translated("über das Internet") }
        val host = listOfNotNull(address.takeIf { it.isNotEmpty() }, info?.version, place).joinToString(" \u00b7 ")
        val status = info?.let {
            if (it.insecureBadge) SwiftlyServerCardStatus(translated("Nicht verschlüsselt"), SwiftlyServerCardStatus.Tone.Warning)
            else if (it.https) SwiftlyServerCardStatus(translated("Verschlüsselt")) else null
        }
        SwiftlyServerCard({ ServerKindLogo(kind) }, info?.name, host, modifier, status, look = AppLogin.look)
    }

    /** First start / "Server hinzufügen": which server. Servers found on the network come first, then the kinds as a grid. */
    @Composable
    fun Welcome(firstRun: Boolean, unreadable: ((ServerKind, String?, String?) -> Unit)?) {
        val hasFound = s.found.isNotEmpty()
        Subpage(app, form = chromeTitle, glow = LookGlow.Bright, back = leave,
                // The quiet way in for a Swiftly Engine server (iOS `LoginDock.quiet`): straight to the address.
                dock = { LoginDock.Quiet(translated("Adresse eingeben")) { send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY)) } }) {
            LoginSlot { if (firstRun) AppIconMark(if (hasFound) 56.dp else 72.dp) }
            Title(modifier = Modifier.padding(top = Gap.title))
            if (s.found.isNotEmpty()) SettingGroup(translated("Im WLAN gefunden")) {
                s.found.forEach { card ->
                    SwiftlyRow(SwiftlyRowMode.Navigation, card.name, icon = AppRow.icon(Glyph.Server), look = AppRow.look,
                               under = listOfNotNull(card.kind.toShell().displayName, card.version).joinToString(" "),
                               action = { send(LoginFlowIntent.PickFound(card)) })
                }
            }
            // Saved accounts the core could not read (u7-1b): a row leads to that server's sign-in.
            if (unreadable != null) UnreadableAccountsAtStart(app, unreadable)
            KindGrid(hasFound) { kind -> send(LoginFlowIntent.PickKind(kind.toCore())) }
        }
    }

    /**
     * The kinds as a grid: each tile shows the kind's own logo at the tile's mark height (the pill's height scaled up, so the
     * brands keep their weight against each other). Emby ships a mark alone, so its name stands under it; the Jellyfin and Plex
     * files are wordmarks. Plex signs in with the account, no address; its tile says so for TalkBack.
     */
    @Composable
    private fun KindGrid(hasFound: Boolean, pick: (ServerKind) -> Unit) {
        // Engine tile K3 first (iOS `kindChoice(.swiftly)`): the bare mark and its wordmark in their own colours, one drawing, 42 high.
        val engine = SwiftlyKindChoice(
            id = "Swiftly",
            mark = { Image(painterResource(R.drawable.brand_engine), null, Modifier.height(42.dp), contentScale = ContentScale.Fit) },
            name = null, label = "Swiftly Engine", identifier = "login-kind-swiftly",
            onClick = { send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.SWIFTLY)) },
        )
        val choices = listOf(engine) + listOf(ServerKind.Jellyfin, ServerKind.Plex, ServerKind.Emby).map { kind ->
            val wordmark = kind != ServerKind.Emby
            SwiftlyKindChoice(
                id = kind.displayName,
                mark = { Image(painterResource(kind.brand()), null, Modifier.height((kind.pillHeight * TILE_MARK_SCALE).dp), contentScale = ContentScale.Fit) },
                name = if (wordmark) null else kind.displayName,
                label = if (kind == ServerKind.Plex) translated("Plex-Konto") else kind.displayName,
                identifier = "login-kind-${kind.displayName.lowercase()}", onClick = { pick(kind) },
            )
        }
        SwiftlyKindGrid(choices, title = if (hasFound) translated("Oder selbst wählen") else null, look = AppLogin.look)
    }

    /** "Wo steht dein Server?": one big field, the Erweitert fold, Verbinden at the bottom. */
    @Composable
    fun Address() {
        var address by remember { mutableStateOf(s.address) }
        fun connect() { run.syncHeaders(headers); send(LoginFlowIntent.Connect) }
        Subpage(app, form = chromeTitle, back = leave, dock = { LoginDock.Primary(translated("Verbinden"), busy = s.working) { connect() } }) {
            // iOS `AddressPage`: `if let kind = s.kind { kindPill(kind) }`; the core's kind, the Engine mark for Swiftly, nothing
            // before a kind is known (pruefer runde5 s17b: Android showed the Jellyfin pill there).
            LoginSlot { KindSlotMark(s.kind) }
            Title(modifier = Modifier.padding(top = Gap.title))
            LoginField(address, { address = it; send(LoginFlowIntent.EditAddress(it)) }, Glyph.Globe, translated("Adresse"), address = true,
                       modifier = Modifier.padding(top = Gap.block).swiftlyShake(s.shake.toInt())) { connect() }
            SwiftlyLoginText(s.error?.takeIf { it.isNotEmpty() }, SwiftlyLoginTextRole.Error, look = AppLogin.look)
            AdvancedSection(headers, intro = s.headersIntro, modifier = Modifier.padding(top = Gap.small))
        }
    }

    /** Checking, found and the http question share one page, so the card fills in and the dialog opens over it. */
    @Composable
    fun Check() {
        val checking = s.step == LoginFlowStep.CHECKING
        val insecure = s.step == LoginFlowStep.INSECURE
        Box(Modifier.fillMaxSize()) {
            Subpage(app, form = chromeTitle, glow = if (checking) LookGlow.Bright else LookGlow.Soft, back = leave,
                    dock = {
                        if (s.step == LoginFlowStep.FOUND) LoginDock.Primary(translated("Weiter")) { send(LoginFlowIntent.FoundContinue) }
                        else LoginDock.Primary(translated("Verbinden"), busy = true) {}
                    }) {
                LoginSlot()
                Title(if (insecure) "" else s.title, modifier = Modifier.padding(top = Gap.title).alpha(if (insecure) 0f else 1f))
                ServerCardOf(kind, if (checking) null else s.serverCard, s.insecureHost ?: s.address, Modifier.padding(top = Gap.block))
            }
            if (insecure) SwiftlyAskDialog(
                title = s.title, cancel = translated("Abbrechen"), confirm = translated("Verbinden"), text = s.error?.takeIf { it.isNotEmpty() },
                look = AppLogin.look, buttons = AppLogin.buttons,
                onCancel = { send(LoginFlowIntent.Answer(false)) }, onConfirm = { send(LoginFlowIntent.Answer(true)) })
        }
    }

    /** Not reachable, certificate, wrong kind, Plex failed, not saved: the cause on a card, what to do at the bottom. */
    @Composable
    fun Problem() {
        val cardHoldsCause = causeOnCard(s)
        val head = s.certificateHost ?: s.serverCard?.name ?: if (s.address.isEmpty()) s.user else s.address
        val symbol = when (s.step) { LoginFlowStep.UNREACHABLE -> Glyph.WlanDisruption; LoginFlowStep.CERTIFICATE -> Glyph.Warning; else -> Glyph.CircleAlert }
        Subpage(app, form = chromeTitle, back = leave,
                dock = {
                    when (s.step) {
                        LoginFlowStep.WRONG_KIND -> {
                            LoginDock.Primary(translated("Weiter")) { send(LoginFlowIntent.SwitchKind) }
                            LoginDock.Quiet(translated("Andere Adresse")) { send(LoginFlowIntent.OtherAddress) }
                        }
                        LoginFlowStep.PLEX_FAILED -> LoginDock.Primary(translated("Erneut versuchen")) { send(LoginFlowIntent.PlexSearchAgain) }
                        LoginFlowStep.SAVE_FAILED -> LoginDock.Primary(translated("Erneut versuchen")) { send(LoginFlowIntent.Retry) }
                        else -> {
                            // The design's text link for unreachable and certificate: "Adresse ändern" in the accent colour.
                            LoginDock.Primary(translated("Erneut versuchen")) { send(LoginFlowIntent.Retry) }
                            LoginDock.Quiet(translated("Adresse ändern"), accent = true) { send(LoginFlowIntent.OtherAddress) }
                        }
                    }
                }) {
            // plex.tv failed before a server was known: the page still says whose sign-in it is (iOS `LoginProblemPage`).
            LoginSlot { KindSlotMark(s.wrongKind ?: s.kind ?: de.paulherter.swiftly.rustcore.ServerKind.PLEX.takeIf { s.step == LoginFlowStep.PLEX_FAILED }) }
            // Unreachable, certificate and Plex failed: the cause sits inside the card (design), so the title stands alone.
            Title(line = if (cardHoldsCause) null else s.line, note = if (cardHoldsCause) null else s.note, modifier = Modifier.padding(top = Gap.title))
            if (s.step == LoginFlowStep.WRONG_KIND && s.serverCard != null) ServerCardOf(kind, s.serverCard, s.address, Modifier.padding(top = Gap.block))
            else SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.padding(top = Gap.block), SwiftlyStatusPlacement.Card,
                                   symbol = AppLogin.glyph(symbol), title = head.ifEmpty { null },
                                   text = if (cardHoldsCause) (s.line ?: s.error) else s.error, look = AppLogin.status)
        }
    }

    /** "Wer schaut?": the people as round pictures; Quick Connect sits at the bottom for Jellyfin. */
    @Composable
    fun Who() {
        Subpage(app, form = chromeTitle, back = leave) {
            LoginSlot { KindSlotMark(s.kind) }
            Title(modifier = Modifier.padding(top = Gap.title))
            SwiftlySwitcher(
                SwiftlySwitcherMode.Screen, s.publicUsers.map { SwiftlySwitcherPerson(it.id, it.name, image = it.image) },
                Modifier.padding(top = Gap.block), other = SwiftlySwitcherOther(translated("Andere Person"), AppLogin.glyph(Glyph.Plus, 26f)) { send(LoginFlowIntent.OtherUser) },
                accent = Theme.accent, line = Theme.line, pick = { send(LoginFlowIntent.PickUser(it)) })
            // The same control in the same place as on the password page: one accent link directly under the people (LoginPages.swift:376).
            if (s.quickConnect) Box(Modifier.padding(top = Gap.big)) {
                LoginDock.Quiet(translated("Mit Quick Connect anmelden"), accent = true) { send(LoginFlowIntent.UseQuickConnect) }
            }
        }
    }

    /** Name and password. A known person shows as a big avatar; for a typed name the page has a name field too. */
    @Composable
    fun Password() {
        var user by remember { mutableStateOf(s.user) }
        var password by remember { mutableStateOf("") }
        var jumpUser by remember { mutableIntStateOf(0) }
        var jumpPassword by remember { mutableIntStateOf(0) }
        /** An empty tap is never dead: the core names what is missing and the cursor jumps there. */
        fun jump() { if (s.userEditable && user.isBlank()) jumpUser += 1 else if (password.isEmpty()) jumpPassword += 1 }
        fun signIn() { send(LoginFlowIntent.SignIn); jump() }
        LaunchedEffect(s.error) { if (!s.error.isNullOrEmpty()) jump() }
        Subpage(app, form = chromeTitle, back = leave, dock = { LoginDock.Primary(translated("Anmelden"), busy = s.working) { signIn() } }) {
            // The slot holds the big avatar for a known person, the kind's logo for a typed name (LoginPages.swift:398).
            LoginSlot { if (s.userEditable) KindSlotMark(s.kind) else SwiftlyLoginAvatar(s.user, size = 112f, look = AppLogin.look) }
            if (s.userEditable) {
                Title(modifier = Modifier.padding(top = Gap.title))
                LoginField(user, { user = it; send(LoginFlowIntent.EditUser(it)) }, Glyph.Person, translated("Benutzername"), SwiftlyFieldKind.Username,
                           focus = jumpUser, modifier = Modifier.padding(top = Gap.block).formFirstField())
            } else {
                Title(s.user, null, null, null, Modifier.padding(top = Gap.title))
            }
            LoginField(password, { password = it; send(LoginFlowIntent.EditPassword(it)) }, Glyph.Padlock, translated("Passwort"), SwiftlyFieldKind.Password,
                       secret = true, focus = jumpPassword, enabled = !s.working,
                       modifier = Modifier.padding(top = if (s.userEditable) Gap.field else Gap.big).then(if (s.userEditable) Modifier else Modifier.formFirstField()).swiftlyShake(s.shake.toInt())) { signIn() }
            SwiftlyLoginText(s.error?.takeIf { it.isNotEmpty() }, SwiftlyLoginTextRole.Error, look = AppLogin.look)
            if (s.quickConnect) Box(Modifier.padding(top = Gap.small)) {
                LoginDock.Quiet(translated("Mit Quick Connect anmelden"), accent = true) { send(LoginFlowIntent.UseQuickConnect) }
            }
        }
    }

    /**
     * Quick Connect: one group, the code row in the vertical middle of the page (iOS `LoginCodePage`, `middleRow`): the slot, the title,
     * the code with its wait line and "Code kopieren" right under it; nothing pinned to the bottom while the code waits.
     */
    @Composable
    fun Code() {
        val c = s.code
        val clip = LocalClipboardManager.current
        Subpage(app, form = chromeTitle, glow = LookGlow.Bright, back = leave, middleRow = true, dock = {
            if (c?.gaveUp == true) {
                LoginDock.Primary(translated("Neuen Code holen")) { send(LoginFlowIntent.UseQuickConnect) }
                LoginDock.Quiet(translated("Anmelden")) { send(LoginFlowIntent.Back) }
            }
        }) {
            // The core names no kind on this step: the slot stays empty as on the iPhone.
            LoginSlot { KindSlotMark(s.kind) }
            // The hint under the title and the wait line under the code come from `state.code` (the page's own line/note repeat them).
            Title(line = c?.takeIf { !it.gaveUp }?.hint ?: s.line, note = null, modifier = Modifier.padding(top = Gap.title))
            if (c != null && !c.gaveUp) {
                Column(Modifier.padding(top = Gap.block).fillMaxWidth(), horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                       verticalArrangement = Arrangement.spacedBy(Gap.title)) {
                    Box(Modifier.loginMiddle()) { SwiftlyCode(c.code.orEmpty().toList(), slots = 6, split = 3, look = AppLogin.look) }
                    SwiftlyLoginText(c.waitLine, SwiftlyLoginTextRole.Hint, look = AppLogin.look)
                }
                // `.buttonStyle(.secondary())` with "doc.on.doc", a block gap under the code (LoginPages.swift:449).
                if (c.code != null) Box(Modifier.padding(top = Gap.block).fillMaxWidth()) {
                    LoginDock.Secondary(translated("Code kopieren"), Glyph.Rectangles) { clip.setText(AnnotatedString(c.code.orEmpty())) }
                }
            } else SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.padding(top = Gap.block), SwiftlyStatusPlacement.Card,
                                     symbol = AppLogin.glyph(Glyph.CircleAlert), title = s.title, text = s.error, look = AppLogin.status)
        }
    }

    /**
     * "Hallo, <Name>": the one moment after sign-in, then the core hands the session over. [h] is the state as it stood on the greeting,
     * [image] the person's picture (the initial stays under it while it loads or when there is none).
     */
    @Composable
    fun Hello(h: LoginFlowState, picture: androidx.compose.ui.graphics.painter.Painter?) {
        // Only what the core names: no kind fallback, so a greeting without server facts has no line (iOS `LoginHelloPage.line`).
        val line = h.line?.takeIf { it.isNotEmpty() } ?: listOfNotNull(h.serverCard?.name, (h.serverCard?.kind ?: h.kind)?.toShell()?.displayName)
            .joinToString(" \u00b7 ").takeIf { it.isNotEmpty() }
        Subpage(app, form = chromeTitle, glow = LookGlow.Bright, blockCentred = true) {
            SwiftlyLoginAvatar(h.user, image = picture?.let { drawn -> { m -> Image(drawn, null, m, contentScale = ContentScale.Crop) } },
                               size = 128f, look = AppLogin.look)
            SwiftlyLoginTitle(h.title.takeIf { it != chromeTitle }, Modifier.padding(top = Gap.big), line, h.account, h.note, AppLogin.look)
        }
    }

    /** "Anmelden" again after the server dropped the sign-in. */
    @Composable
    fun SignInAgain() {
        Subpage(app, form = chromeTitle, back = leave, dock = { LoginDock.Primary(translated("Anmelden")) { send(LoginFlowIntent.Continue) } }) {
            LoginSlot { KindSlotMark(s.kind) }
            Title(modifier = Modifier.padding(top = Gap.title))
            SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.padding(top = Gap.block), SwiftlyStatusPlacement.Card,
                              symbol = AppLogin.glyph(Glyph.Person), title = s.user.ifEmpty { s.address }, text = s.address.takeIf { s.user.isNotEmpty() }, look = AppLogin.status)
        }
    }
}

/** The greeting as it stood when it opened: the state and the person's picture, already decoded. */
private class HelloShot(val state: LoginFlowState, val picture: androidx.compose.ui.graphics.painter.Painter?)

/** The welcome tile's mark against the pill's height: the brands keep their weight against each other, a little larger (iOS `AppParts.tileMarkScale`). */
private const val TILE_MARK_SCALE = KIND_MARK_SCALE
