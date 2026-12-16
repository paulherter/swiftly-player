package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import de.paulherter.swiftly.rustcore.SeerrPasswordSource
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.shared.InputField
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import de.paulherter.swiftly.rustcore.PrimaryKind
import de.paulherter.swiftly.rustcore.SeerrSetupInfo
import de.paulherter.swiftly.rustcore.SeerrSetupScreen
import de.paulherter.swiftly.rustcore.SeerrTitleInfo
import de.paulherter.swiftly.rustcore.SeerrTitleScreen
import de.paulherter.swiftly.rustcore.SetupEntry
import de.paulherter.swiftly.rustcore.SetupPhase
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.TitleLoad
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.design.parts.SwiftlyNoticeLine
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySettingGroup
import de.paulherter.swiftly.design.parts.SwiftlyStatusAction
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import androidx.compose.foundation.horizontalScroll
import kotlinx.coroutines.isActive

/** Heading of a result block with count, e.g. "On your server", "Can be requested". */
@Composable
fun BlockTitle(title: String, count: Int, modifier: Modifier = Modifier) {
    // `blockTitle`: `Theme.rail` heading, the count on the heading's baseline, 16 above, 10 below.
    Row(modifier.fillMaxWidth().padding(top = 16.dp, bottom = 10.dp)) {
        Text(title, style = Theme.rail, color = Theme.font, modifier = Modifier.weight(1f).alignByBaseline())
        if (count > 0) CountMark(count, Modifier.alignByBaseline())
    }
}

/**
 * The Jellyfin account's password for the automatic Seerr sign-in, in the same Keystore-sealed vault as the session
 * (`Store.vaultRead/vaultWrite`). One slot per server and user (`seerrPasswordSlot`, the core's name); written at the
 * password sign-in, read only when a Seerr sign-in is needed, deleted at sign-out and when Seerr refuses it.
 */
class VaultSeerrPassword(private val store: Store, server: String, user: String) : SeerrPasswordSource {
    private val slot = seerrPasswordSlot(server.lowercase().trimEnd('/'), user)
    override fun password(): String? = store.vaultRead(slot)
    override fun remember(password: String) = store.vaultWrite(slot, password)
    override fun forget() = store.vaultWrite(slot, null)
}

/**
 * The host side of the core's `SeerrSetupScreen`, shared by the phone page and the TV page (`TvSeerrPage`): it opens the
 * screen, hands a connection the core returns to the vault and keeps the address config (`seerrServer|<server>`). What
 * is asked, which ways in exist, what is busy and which sentence a failure gets stay the core's; the two pages only draw it.
 */
class SeerrSetupHost(private val app: SwiftlyApplication, private val run: kotlinx.coroutines.CoroutineScope) {
    var screen by mutableStateOf<SeerrSetupScreen?>(null)
    var info by mutableStateOf<SeerrSetupInfo?>(null)
    var method by mutableStateOf<SignInMethod?>(null)
    /** The ways in as rows; "Mit Plex" only where the host has a plex.tv token, as on Apple (`SeerrSetupFlow.methods`). */
    fun methodsOf(i: SeerrSetupInfo) = i.methods.filter { it.method != SignInMethod.PLEX || app.plexAccountToken() != null }
    val connected: Boolean get() = info?.phase == SetupPhase.CONNECTED
    private var signing: kotlinx.coroutines.Job? = null
    private val configKey: String get() = "seerrServer|" + app.seerrServer()

    /** What the core now says; a connection it hands back is stored (and the server's address config with it). */
    private fun settle(s: SeerrSetupScreen) {
        val now = s.info()
        info = now
        if (now.phase == SetupPhase.CONNECTED) {
            val connection = s.connection()
            if (connection != null) {
                val access = SeerrScreens.accessOf(connection)
                if (access != app.seerrStored()) app.seerrRemember(access) else app.seerrConnected.value = true
            }
            now.serverConfig?.let { app.store.remember(configKey, it) }
        }
    }

    /**
     * Is the signed-in media server account an administrator? Only an admin types the Seerr address (the core's
     * `NotSetUp` rule). As on Apple (`isMediaServerAdmin`): Plex, no answer or no policy count as yes, so nobody is left
     * with no way in.
     */
    private suspend fun mediaServerAdmin(): Boolean {
        val account = app.rk.account() ?: return true
        if (account.serverKind != ServerKind.JELLYFIN) return true
        return try { app.rk.core().isAdministrator(account) } catch (e: CancellationException) { throw e } catch (_: Exception) { true }
    }

    /** Opens the screen with the stored session; the core checks it and either connects or shows the form. */
    suspend fun open() {
        val s = withContext(Dispatchers.IO) { app.rk.core().seerrSetup(Texts.language, null) }
        screen = s
        val stored = app.seerrStored()?.let { SeerrScreens.connectionOf(it) }
        // As on Apple: the media server account's name, the password kept on this device (secret store, read only when a
        // sign-in is needed) and the plex.tv token of a Plex account go in; the core signs in by itself where Seerr allows it.
        withContext(Dispatchers.IO) { try { s.start(mediaServerAdmin(), app.store.rememberValue(configKey), stored, app.seerrUserName(), app.seerrPasswordSource(), app.plexAccountToken()) } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        settle(s)
        method = method ?: methodsOf(s.info()).firstOrNull()?.method
    }

    /** One sign-in at a time; the core shows its busy line while it works. `done` runs afterwards (clear the password). */
    fun signIn(address: String, headersJson: String, user: String, email: String, password: String, done: () -> Unit) {
        val s = screen ?: return
        val i = info ?: return
        if (signing?.isActive == true) return
        val typed = if (i.entry == SetupEntry.ASK_ADDRESS) address else i.address.orEmpty()
        val own = SeerrScreens.headersOf(headersJson)
        signing = run.launch {
            val working = launch(Dispatchers.IO) {
                try {
                    when (method) {
                        SignInMethod.LOCAL -> s.signInLocal(typed, own, email, password)
                        SignInMethod.PLEX -> s.signInPlex(typed, own, app.plexAccountToken().orEmpty())
                        else -> { s.signInJellyfin(typed, own, user, password); app.seerrPasswordRemember(user, password) }
                    }
                } catch (e: CancellationException) { throw e } catch (_: Exception) {}
            }
            while (working.isActive) { info = s.info(); delay(150) }
            settle(s); done()
        }
    }

    fun editAddress() { screen?.let { s -> s.editAddress(); settle(s) } }

    /** Forgets the connection (core, vault, platform cookies) and shows the form again. */
    fun disconnect(done: () -> Unit) {
        val s = screen ?: return
        s.disconnect(); app.seerrDisconnect(); app.seerrPasswordSource()?.forget(); done()
        run.launch { withContext(Dispatchers.IO) { runCatching { s.start(mediaServerAdmin(), app.store.rememberValue(configKey), null, null, null, app.plexAccountToken()) } }; settle(s) }
    }
}

@Composable
fun rememberSeerrSetup(app: SwiftlyApplication): SeerrSetupHost {
    val run = rememberCoroutineScope()
    val host = remember { SeerrSetupHost(app, run) }
    LaunchedEffect(app.seerrServer()) { host.open() }
    return host
}

/**
 * Mirrors `SeerrSettingsView`: draws the core's `SeerrSetupScreen` through `SeerrSetupHost`, which the TV page uses as well.
 */
@Composable
fun SeerrSettingsPage(app: SwiftlyApplication, back: () -> Unit) {
    val host = rememberSeerrSetup(app)
    var address by remember { mutableStateOf("") }
    var user by remember { mutableStateOf(app.username().takeIf { it != "?" }.orEmpty()) }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var arrival by remember { mutableStateOf(seerrArrivalOn(app)) }
    /** "Advanced": custom headers for a service in front of Seerr. They end up in the credentials, i.e. the vault. */
    val headers = rememberHeaderRow()
    val info = host.info
    val connected = host.connected
    val method = host.method
    fun signIn() = host.signIn(address, headers.asJson(), user, email, password) { password = "" }

    SettingPage("Seerr", back) {
        // `formWidth`, centred in a wide window, at the start on the phone (iOS SeerrSettingsView `content`).
        Column(Modifier.fillMaxWidth().wrapContentWidth(if (LocalWide.current) Alignment.CenterHorizontally else Alignment.Start).widthIn(max = Theme.formWidth)) {
            Text(translated("Jellyseerr oder Overseerr. Dann zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen."),
                 style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet,
                 modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.sm.dp))
            val i = info
            if (i != null && connected) {
                // Each group one `xl` below the part above it (iOS `.padding(.top, Spacing.xl)`).
                Spacer(Modifier.height(SwiftlyTokens.Spacing.xl.dp))
                SettingGroup(translated("Verbunden")) {
                    // The core only reports "connected" after it checked the session, so there is no separate "expired" state to draw.
                    ValueRow(Glyph.Chain, app.seerrAddress().orEmpty(), value = translated("Aktiv"))
                    SeparatorLine()
                    ValueRow(Glyph.CrossCircle, translated("Verbindung trennen")) {
                        host.disconnect { password = "" }
                    }
                }
                Spacer(Modifier.height(SwiftlyTokens.Spacing.xl.dp))
                SettingGroup(translated("Home")) {
                    ChoiceRow(Glyph.BellDot, translated("Ankunft-Hinweise anzeigen"), translated("Auf Home steht, wenn ein angefragter Titel da ist."), arrival) {
                        arrival = it; seerrArrivalSet(app, it)
                    }
                }
            } else if (i != null) {
                val methods = host.methodsOf(i)
                val chosen = methods.firstOrNull { it.method == method } ?: methods.firstOrNull()
                Column(Modifier.padding(top = 26.dp)) {
                    Column(Modifier.padding(horizontal = Theme.edgeSpacing), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        i.notSetUp?.let { Text(it, style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet) }
                        when (i.entry) {
                            SetupEntry.ASK_ADDRESS -> {
                                LoginField(address, { address = it }, Glyph.Chain, translated("seerr.example.de"), address = true)
                                AdvancedSection(headers, designRows = true)
                            }
                            SetupEntry.KNOWN_ADDRESS -> {
                                ValueRow(Glyph.Chain, i.address.orEmpty())
                                if (i.canEditAddress) ValueRow(Glyph.Chain, translated("Adresse ändern")) { host.editAddress() }
                            }
                            SetupEntry.NOT_SET_UP -> {}
                        }
                        if (i.entry != SetupEntry.NOT_SET_UP) {
                            // The ways the core offers, one row each with a tick on the chosen one (iOS `signInForm`).
                            if (methods.size > 1) SettingGroup(translated("Anmelden")) {
                                methods.forEach { m ->
                                    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).pressRow { host.method = m.method }.padding(horizontal = 16.dp),
                                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                                        Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) {
                                            if (m.method == chosen?.method) Symbol(Glyph.Checkmark, 17.dp, color = Theme.font)
                                        }
                                        Text(m.title, style = Theme.body, color = Theme.font)
                                    }
                                }
                            }
                            if (chosen != null) {
                                if (chosen.method == SignInMethod.LOCAL) LoginField(email, { email = it }, Glyph.Person, chosen.userLabel ?: translated("E-Mail"))
                                else if (chosen.method == SignInMethod.JELLYFIN) LoginField(user, { user = it }, Glyph.Person, chosen.userLabel ?: translated("Name"))
                                if (chosen.needsPassword) LoginField(password, { password = it }, Glyph.Padlock, translated("Passwort"), secret = true) { signIn() }
                            }
                        }
                    }
                    Column(Modifier.padding(horizontal = Theme.edgeSpacing)) {
                        i.error?.let { Box(Modifier.padding(top = 12.dp)) { SwiftlyNoticeLine(it, glyph = AppLogin.glyph(Glyph.Warning, 14f)) } }
                        val ready = i.entry != SetupEntry.NOT_SET_UP && methods.isNotEmpty() && (i.entry != SetupEntry.ASK_ADDRESS || address.isNotBlank()) &&
                            (chosen?.passwordRequired != true || password.isNotBlank())
                        // No disabled button: it appears as soon as everything is there.
                        when {
                            i.busy != null -> Text(i.busy.orEmpty(), style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = 20.dp))
                            ready -> Box(Modifier.padding(top = 20.dp)) { LoginDock.Primary(translated("Anmelden")) { signIn() } }
                        }
                        if (i.entry != SetupEntry.NOT_SET_UP) {
                            Text(translated("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr."), style = Theme.small, color = Theme.fontVeryQuiet,
                                 modifier = Modifier.padding(top = 12.dp))
                        }
                    }
                }
            }
        }
    }
}

/**
 * Mirrors `SeerrDetailView`: draws the core's `SeerrTitleScreen` (page, season rows, request sheet). The state line, the one
 * primary button, the quota and every sentence come from the core; the host only draws them and forwards the taps.
 */
@Composable
fun SeerrDetailPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    val art = target.id.substringBefore(':')
    val tmdb = target.id.substringAfter(':').toLongOrNull()
    if (tmdb == null) { LaunchedEffect(Unit) { back() }; return }
    var screen by remember(target.id) { mutableStateOf<SeerrTitleScreen?>(null) }
    var info by remember(target.id) { mutableStateOf<SeerrTitleInfo?>(null) }
    var retry by remember { mutableIntStateOf(0) }
    /** The season the person picked for the episode list; which one shows is the core's rule (`seerrEpisodeSeasons`). */
    var picked by remember(target.id) { mutableStateOf<Long?>(null) }
    /** The tab of a series ("Staffel N", cast, similar). */
    var tab by remember(target.id) { mutableIntStateOf(0) }
    val run = rememberCoroutineScope()
    val jerk = rememberJerk()
    LaunchedEffect(target.id, retry) {
        val s = withContext(Dispatchers.IO) { app.seerr.title(art, tmdb) }
        screen = s
        info = withContext(Dispatchers.IO) { try { s.load() } catch (e: CancellationException) { throw e } catch (_: Exception) { s.info() } }
    }
    val scroll = rememberScrollState()
    val density = LocalDensity.current.density
    val i = info
    // Debug builds only (`testSheet`): the request sheet opens by itself once the page stands.
    LaunchedEffect(i?.load) {
        if (!BuildConfig.DEBUG || !app.debugSheet || i?.load != TitleLoad.CONTENT || i.primary.kind != PrimaryKind.REQUEST) return@LaunchedEffect
        app.debugSheet = false
        kotlinx.coroutines.delay(1500)
        screen?.let { s -> seerrSheetShow(app, s, null) { info = s.info() } }
    }
    // An empty name from Seerr falls back to the hit's name, an empty line to the kind (iOS SeerrDetailView `title`, `secondaryLine`).
    val title = i?.title?.takeIf { it.isNotEmpty() } ?: target.name
    val secondaryLine = i?.secondaryLine?.takeIf { it.isNotEmpty() } ?: translated(if (art == "tv") "Serie" else "Film")
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page is the header's haze source (`HeaderAndContent`): the header and a sheet over the page blur what lies under them.
        HeaderAndContent(header = {
            // The share button on the header's right, the back arrow's twin: the title's TMDB page (iOS `ShareTitleLink(tmdb:series:name:)`).
            DetailHeader(title, { ((scroll.value / density - 150f) / 70f).coerceIn(0f, 1f) }, back,
                         right = shareRight(title, "https://www.themoviedb.org/${if (art == "tv") "tv" else "movie"}/$tmdb"))
        }) { _ ->
        Column(Modifier.fillMaxSize().verticalScroll(scroll)) {
            when {
                i == null || i.load == TitleLoad.LOADING -> Box(Modifier.fillMaxWidth().height(420.dp), contentAlignment = Alignment.Center) { Spinner(28.dp) }
                i.load != TitleLoad.CONTENT -> Box(Modifier.fillMaxWidth().height(420.dp)) {
                    SwiftlyStatusPage(SwiftlyStatusMode.Error, Modifier.fillMaxSize(), SwiftlyStatusPlacement.Page,
                        symbol = AppLogin.glyph(Glyph.WlanDisruption), title = i.error ?: translated("Seerr antwortet gerade nicht."),
                        text = translated("Deine Bibliothek läuft normal."), look = AppLogin.status,
                        primary = SwiftlyStatusAction(translated("Erneut versuchen")) { retry++ })
                }
                else -> {
                    Hero(tmdbImage(i.backdrop ?: i.poster, 780), title, secondaryLine)
                    // The library title page's frame (iOS `SeriesPageFrame`): `xs` on top, `blockGap` between the blocks, 8 under the button block.
                    // Wide: the text column stands at the form width, the button at the play button's share (iOS `titleColumn`, `titleActionBlock`).
                    val wide = LocalWide.current
                    Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 4.dp).titleColumn(wide), verticalArrangement = Arrangement.spacedBy(Theme.blockGap)) {
                        // The same `ProofRow` as on the title page, with the core's state line as free-form evidence.
                        ProofRow(true, false, false, null, i.rating?.takeIf { it > 0 }, null,
                                   own = i.badge?.let { b -> Triple(SeerrBadgeMark.glyph(b.kind), b.line, SeerrBadgeMark.color(b.kind)) })
                        // **A status is not a button** (iOS `SeerrDetailView.primaryBlock`): the one primary button, stretched; what
                        // is asked for already stands as the same button, disabled, with its tick ("✓ Angefragt").
                        // The quota line stands under the button (iOS `QuotaLine`): its row is there even while it is empty, so the page
                        // below does not move when the number arrives.
                        val quota by produceState<String?>(null, art, i.primary.kind) {
                            value = if (i.primary.kind == PrimaryKind.REQUEST || i.primary.kind == PrimaryKind.LOCKED)
                                withContext(Dispatchers.IO) { runCatching { app.seerr.hub().quotaLine(art) }.getOrNull() } else null
                        }
                        Column(Modifier.padding(bottom = 8.dp).titleActionBlock(wide)) {
                            when (i.primary.kind) {
                                PrimaryKind.REQUEST -> Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                                    PlayButton(Glyph.Plus, i.primary.text, an = i.primary.enabled, main = true) {
                                        jerk(Jerk.Medium)
                                        screen?.let { s -> seerrSheetShow(app, s, null) { info = s.info() } }
                                    }
                                    QuotaLine(quota, warning = false)
                                }
                                PrimaryKind.BUSY -> PlayButton(Glyph.Plus, i.primary.text, an = false, main = true) {
                                    jerk(Jerk.Medium)
                                    screen?.let { s -> seerrSheetShow(app, s, null) { info = s.info() } }
                                }
                                PrimaryKind.REQUESTED -> PlayButton(Glyph.Checkmark, i.primary.text, an = false, main = true) {}
                                PrimaryKind.LOCKED -> Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                                    HintBox(i.primary.text)
                                    QuotaLine(quota, warning = true)
                                }
                                PrimaryKind.HIDDEN -> {}
                            }
                        }
                        i.overview?.let { CollapsibleText(it) }
                    }
                    if (art == "tv") {
                        // **The library series page's tab row** (iOS `seriesTabRow`): "Staffel N" with its chevron (a menu of the seasons),
                        // cast, similar; under "Staffel N" the episodes of that season.
                        val episodes = seerrEpisodeSeasons(screen, i, picked)
                        val picker = remember(i) { screen?.seasonPicker().orEmpty() }
                        val menu = picker.isNotEmpty()
                        Spacer(Modifier.height(22.dp))
                        PageTab(listOf(translated("Folgen"), translated("Besetzung"), translated("Ähnliches")), tab,
                            firstLabel = episodes?.current?.title ?: (if (menu) translated("Staffel") else null),
                            firstChevron = menu, chevronOpen = app.sheet.value?.title == translated("Staffel wählen"),
                            onReselect = {
                                val sc = screen
                                if (menu && sc != null) app.sheet.value = SheetRequest(translated("Staffel wählen"), emptyList(), null, carrier = true, content = { close ->
                                    // No library seasons here: every row asks for a request, as `SeasonPickerHost(library: [])` on iOS.
                                    SeerrSeasonPicker(picker, emptyList(), null, select = { close() }, cancel = close, request = { number ->
                                        close(); picked = number
                                        seerrSheetShow(app, sc, number) { info = sc.info() }
                                    })
                                }) {}
                            }) { tab = it }
                        when (tab) {
                            0 -> if (episodes != null) Column(Modifier.readColumn(wide, Theme.margin(wide))) { SeerrEpisodesBlock(episodes, chrome = false) { n -> picked = n } }
                                 // The page's first answer carries the episodes; without any the area says so instead of standing empty.
                                 else Text(translated("Zu dieser Serie sind noch keine Folgen bekannt."), style = Theme.body, color = Theme.fontQuiet,
                                           modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.md.dp))
                            1 -> SeerrCast(i, open)
                            else -> SeerrSimilar(app, i, open)
                        }
                    } else {
                        SeerrCast(i, open)
                        SeerrSimilar(app, i, open)
                    }
                }
            }
            Spacer(Modifier.navigationBarsPadding().height(30.dp))
        }
        }
    }
}

/** The cast rail (iOS `SeerrDetailView.cast`): TMDB's heads, twelve at most; a tap opens the person page. */
@Composable
private fun SeerrCast(i: SeerrTitleInfo, open: (Destination) -> Unit) {
    if (i.cast.isNotEmpty()) Segment(translated("Besetzung"), 14.dp) {
        tilesWithKey(i.cast.take(12), { it.name + it.role }) { p -> CastTile(WithAct(p.name, p.name, p.role, tmdbImage(p.image, 185))) { open(seerrPersonTarget(p, i.title)) } }
    }
}

/** "Ähnliche Titel" (iOS `SeerrDetailView.similarRail`). */
@Composable
private fun SeerrSimilar(app: SwiftlyApplication, i: SeerrTitleInfo, open: (Destination) -> Unit) {
    val run = rememberCoroutineScope()
    if (i.similar.isNotEmpty()) Segment(translated("Ähnliche Titel"), Theme.tileSpacing) {
        tilesWithKey(i.similar, { it.key }) { t -> SeerrCardTile(t, Modifier.width(Theme.tileWidth)) { run.launch { openSeerrCard(app, t, open) } } }
    }
}

@Composable
private fun HintBox(text: String) {
    SwiftlyStatusPage(SwiftlyStatusMode.Empty, Modifier, SwiftlyStatusPlacement.Card, symbol = AppLogin.glyph(Glyph.Clock), title = text, look = AppLogin.status)
}

/** The quota under the request button (iOS `QuotaLine`): one small quiet line; empty it keeps its height and is invisible. */
@Composable
private fun QuotaLine(text: String?, warning: Boolean) {
    Row(Modifier.fillMaxWidth().alpha(if (text == null) 0f else 1f), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (warning && text != null) Symbol(Glyph.Warning, 13.dp, color = Theme.warning)
        Text(text ?: " ", style = Theme.small, color = if (warning) Theme.warning else Theme.fontQuiet)
    }
}
