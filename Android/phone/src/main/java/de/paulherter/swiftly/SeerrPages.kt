package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.rustcore.SeerrMode
import de.paulherter.swiftly.rustcore.SeerrLinkStart
import de.paulherter.swiftly.rustcore.SeerrPasswordSource
import de.paulherter.swiftly.rustcore.seerrIsAccountName
import de.paulherter.swiftly.rustcore.seerrModeFromSetting
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import de.paulherter.swiftly.rustcore.PrimaryKind
import de.paulherter.swiftly.rustcore.LinkState
import de.paulherter.swiftly.rustcore.SeerrLinkInfo
import de.paulherter.swiftly.rustcore.SeerrSetupInfo
import de.paulherter.swiftly.rustcore.seerrModeSetting
import de.paulherter.swiftly.design.parts.SwiftlySpinner
import de.paulherter.swiftly.rustcore.SeerrSetupScreen
import de.paulherter.swiftly.rustcore.SeerrTitleInfo
import de.paulherter.swiftly.rustcore.SeerrTitleScreen
import de.paulherter.swiftly.rustcore.SetupEntry
import de.paulherter.swiftly.rustcore.SetupPhase
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.TitleLoad
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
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

/** The [password] typed for the sign-in that gave [session]. No data class: nothing may print it. */
internal class TypedPassword(val session: String, val user: String, val password: String)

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
    /** What the settings page's status row and mode picker show (the core's `link()`, read after every await). */
    var link by mutableStateOf<SeerrLinkInfo?>(null)
    /** The first `startLinked` has returned: only then does the page know whether it asks for the address. */
    var opened by mutableStateOf(false)
    /** A call is on its way; the page shows the loading line instead of the form. */
    var working by mutableStateOf(false)
    /** The ways in as rows; "Mit Plex" only where the host has a plex.tv token, as on Apple (`SeerrSetupFlow.methods`). */
    fun methodsOf(i: SeerrSetupInfo) = i.methods.filter { it.method != SignInMethod.PLEX || app.plexAccountToken() != null }
    val connected: Boolean get() = info?.phase == SetupPhase.CONNECTED
    private var signing: kotlinx.coroutines.Job? = null
    /** "Adresse ändern" next to what the Swiftly Engine answers itself: the form shows, and the Engine goes on until a sign-in there worked. */
    private var besideEngine = false
    private val configKey: String get() = "seerrServer|" + app.seerrServer()

    /** What the core now says; a connection it hands back is stored (and the server's address config with it). [byHand]: a person signed in. */
    private fun settle(s: SeerrSetupScreen, byHand: Boolean = false) {
        val now = s.info()
        info = now
        link = s.link()
        if (now.phase == SetupPhase.CONNECTED) besideEngine = false
        app.seerrCarries.value = now.phase == SetupPhase.CONNECTED || besideEngine
        if (now.phase == SetupPhase.CONNECTED) {
            val connection = s.connection()
            if (connection != null) {
                val access = SeerrScreens.accessOf(connection)
                // The Engine's own session is the account's: neither it nor its address is kept.
                if (app.seerrIsEngineSession(access)) return app.seerrState()
                if (access == app.seerrStored()) app.seerrState()
                else if (!app.seerrMoveState.takeMoved(s)) app.seerrRemember(access, byApp = !byHand)
            }
            now.serverConfig?.let { if (app.store.rememberValue(configKey) != it) app.store.remember(configKey, it) }
        }
    }

    /**
     * Is the signed-in media server account an administrator? Only an admin types the Seerr address (the core's
     * `NotSetUp` rule). As on Apple (`isMediaServerAdmin`): Plex counts as yes, no policy as no. No answer is not "no": what the
     * server said last stands ([ManagementEntry.administrator]), and [askAgain] asks once more.
     */
    private suspend fun mediaServerAdmin(): Boolean {
        val account = app.rk.account() ?: return true
        if (account.serverKind != ServerKind.JELLYFIN) return true
        return ManagementEntry.administrator(app) ?: false
    }

    /** Whether the form was last opened for an administrator. */
    private var openedForAdmin = true

    /**
     * After [open] or [openLinked], as long as the page is there: a server that did not say whether the account administers it is asked
     * again, and the form opens once more when it was opened for somebody who does not.
     */
    suspend fun askAgain(mode: SeerrMode = this.mode) {
        val s = screen ?: return
        ManagementEntry.askAgain(app, app.accountId()) {
            val admin = ManagementEntry.administrator(app)
            if (screen === s && seerrOpensAgain(admin, openedForAdmin, connected || besideEngine || signing?.isActive == true)) startLinked(s, mode)
        }
    }

    /** The profile's mode for this server (`seerrModus`, synced; automatic until a person chose), as on Apple. */
    private val mode: SeerrMode get() = seerrModeFromSetting(storedMode())
    /** The core looks for Seerr next to the media server: the pages say so until it has ended. */
    var looking by mutableStateOf(false)
        private set

    /** Opens the screen with the stored session; the core checks it and either connects or shows the form. */
    suspend fun open() {
        val s = made(byHand = true)
        startLinked(s, mode)
        method = method ?: methodsOf(s.info()).firstOrNull()?.method
    }

    /** "auto" or "manual": the profile's own choice, kept per media server and synced with the profile (`seerrModus` + the server). */
    private val modeKey: String get() = "seerrModus|" + app.settings.serverKey()
    fun storedMode(): String = app.store.rememberValue(modeKey) ?: "auto"
    fun storeMode(raw: String) { if (app.store.rememberValue(modeKey) != raw) app.store.remember(modeKey, raw) }

    /**
     * Opens the settings page in a mode, as `SeerrSetupFlow.openLinked`: the stored session is checked, Seerr is looked for next to the
     * media server (automatic, nothing set up yet) and signed in with the media server account; the core's status says how it ended.
     * [byHand]: a person opened the page, so the next start may try the move to https again; not for the check behind the profile page.
     */
    suspend fun openLinked(mode: SeerrMode, byHand: Boolean = true) {
        val s = made(byHand)
        working = true
        opened = false
        info = s.info(); link = s.link()
        startLinked(s, mode)
        method = method ?: if (app.plexAccountToken() != null) SignInMethod.PLEX else methodsOf(s.info()).firstOrNull()?.method
    }

    private suspend fun made(byHand: Boolean): SeerrSetupScreen {
        val s = withContext(Dispatchers.IO) {
            if (byHand) app.seerrMoveRetry(app.seerrUserName().orEmpty())
            app.rk.core().seerrSetup(Texts.language, null)
        }
        screen = s
        return s
    }

    /**
     * The core gets the media server's address, so it decides itself where the password may go and which stored session or
     * address is of no use any more (`forgetSession`, `forgetServerConfig`): those are deleted here, when the stored session is
     * still the one it was asked about. As on Apple the media server account's name, the password kept on this device (secret
     * store, read only when a sign-in is needed) and the plex.tv token of a Plex account go in; not when [alone] (after a
     * disconnect): then the core only looks.
     */
    private suspend fun startLinked(s: SeerrSetupScreen, mode: SeerrMode, alone: Boolean = false) {
        looking = mode == SeerrMode.AUTO
        besideEngine = false
        val admin = mediaServerAdmin()
        openedForAdmin = admin
        // A disconnect is on record: the page asks, the stored password is not used.
        val disconnected = app.seerrDisconnected()
        val password = if (alone || disconnected) null else app.seerrPasswordSource()
        var stored: String? = null
        val now = try {
            forStoredSession({ app.seerrKey() to app.seerrAccess() }) { access ->
                stored = access
                withContext(Dispatchers.IO) {
                    try {
                        s.startLinked(SeerrLinkStart(mode, app.seerrServer().ifEmpty { null }, admin, app.store.rememberValue(configKey),
                                                     stored?.let { SeerrScreens.connectionOf(it) }, if (alone) null else app.seerrUserName(),
                                                     if (disconnected) null else app.plexAccountToken(), app.seerrMoveState.engine, app.seerrAsksFirst()), password)
                    } catch (e: CancellationException) { throw e } catch (_: Exception) {}
                }
                s.info()
            }
        } finally { looking = false }
        // Disconnected on another device while Seerr was answering: nobody asked for this connection any more.
        if (!disconnected && app.seerrDisconnected()) return startLinked(s, mode, alone)
        working = false
        opened = true
        if (now == null) { info = s.info(); link = s.link(); return }
        // The automatic mode did not trust what was stored (no origin, or an address of this device, e.g. left by a test run and carried
        // here by the settings sync): delete it, also for the sync, and the session that belongs to it.
        if (now.forgetServerConfig) app.store.forgetSynced(configKey)
        // Opened with the Engine's own session: a refusal there says nothing about the stored one.
        if (now.forgetSession && stored?.let(app::seerrIsEngineSession) != true) app.seerrDrop()
        settle(s)
        app.seerrOpened(connected, silent = link?.state == LinkState.UNREACHABLE)
    }

    /** The automatic mode's one field or button: the media server account signs in (name from the account, password stored or typed). */
    fun signInAuto(address: String, password: String, done: () -> Unit) {
        val s = screen ?: return
        if (signing?.isActive == true) return
        val name = app.seerrUserName().orEmpty()
        val word = password.ifEmpty { app.seerrPasswordSource()?.password().orEmpty() }
        val account = app.seerrKey()
        signing = run.launch {
            working = true
            val call = launch(Dispatchers.IO) { try { s.signInJellyfin(address, emptyList(), name, word) } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
            while (call.isActive) { info = s.info(); link = s.link(); delay(150) }
            working = false
            // Another profile is active by now: the answer is not for it.
            if (app.seerrKey() != account) { info = s.info(); link = s.link(); return@launch }
            settle(s, byHand = true)
            if (connected) { app.seerrPasswordRemember(name, word); app.seerrOwnAccount = false; done() }
        }
    }

    /** One sign-in at a time; the core shows its busy line while it works. `done` runs afterwards (clear the password). */
    fun signIn(address: String, headersJson: String, user: String, email: String, password: String, done: () -> Unit) {
        val s = screen ?: return
        val i = info ?: return
        if (signing?.isActive == true) return
        val typed = if (i.entry == SetupEntry.ASK_ADDRESS) address else i.address.orEmpty()
        val own = SeerrScreens.headersOf(headersJson)
        val account = app.seerrKey()
        signing = run.launch {
            this@SeerrSetupHost.working = true
            val way = method
            val working = launch(Dispatchers.IO) {
                try {
                    when (way) {
                        SignInMethod.LOCAL -> s.signInLocal(typed, own, email, password)
                        SignInMethod.PLEX -> s.signInPlex(typed, own, app.plexAccountToken().orEmpty())
                        else -> s.signInJellyfin(typed, own, user, password)
                    }
                } catch (e: CancellationException) { throw e } catch (_: Exception) {}
            }
            while (working.isActive) { info = s.info(); delay(150) }
            this@SeerrSetupHost.working = false
            // Another profile is active by now: the answer is not for it.
            if (app.seerrKey() == account) {
                settle(s, byHand = true)
                // As on Apple: the password is kept only once Seerr took it (the automatic sign-in needs it later).
                // Another name's Jellyfin account is not this one's either.
                val others = way != SignInMethod.PLEX && !seerrIsAccountName(app.seerrUserName().orEmpty(), user)
                if (connected) app.seerrOwnAccount = way == SignInMethod.LOCAL || others
                if (seerrKeepsPassword(connected, way, app.seerrUserName(), user)) app.seerrPasswordRemember(user, password)
            } else { info = s.info(); link = s.link() }
            done()
        }
    }

    /** "Adresse ändern": the form asks for the address. A session in use stays until a sign-in elsewhere worked. */
    fun editAddress() {
        val s = screen ?: return
        val beside = connected && app.seerrAnsweredByEngine
        if (s.editAddress()) besideEngine = beside
        settle(s)
    }

    /** "Verbindung trennen" on the settings page: the core's status moves, the stored session and the password go (as `SeerrSetupFlow.disconnect`). */
    fun disconnectLinked(done: () -> Unit) {
        val s = screen ?: return
        s.disconnect(); app.seerrDisconnect(); app.seerrPasswordSource()?.forget(); done()
        info = s.info(); link = s.link()
        // The Engine answers again: the page opens on that.
        if (app.seerrAnsweredByEngine) { working = true; run.launch { startLinked(s, mode) } }
    }

    private var leaving: kotlinx.coroutines.Job? = null

    /** Forgets the connection (core, vault, platform cookies) and shows the form again. One at a time: a second start on the same screen would drop the first one's answer. */
    fun disconnect(done: () -> Unit) {
        val s = screen ?: return
        if (leaving?.isActive == true) return
        s.disconnect(); app.seerrDisconnect(); app.seerrPasswordSource()?.forget(); done()
        leaving = run.launch { startLinked(s, mode, alone = true) }
    }
}

/** Whether the Seerr form opens once more: the server now says [admin], it was not opened for one, and nobody is [busy] or signed in. */
internal fun seerrOpensAgain(admin: Boolean?, openedForAdmin: Boolean, busy: Boolean): Boolean = admin == true && !openedForAdmin && !busy

@Composable
fun rememberSeerrSetup(app: SwiftlyApplication): SeerrSetupHost {
    val run = rememberCoroutineScope()
    val host = remember { SeerrSetupHost(app, run) }
    LaunchedEffect(app.seerrServer()) { host.open(); host.askAgain() }
    return host
}

/** The settings page's host: no `open()` of its own, the page opens it in a mode (`openLinked`). */
@Composable
fun rememberSeerrLinkHost(app: SwiftlyApplication): SeerrSetupHost {
    val run = rememberCoroutineScope()
    return remember { SeerrSetupHost(app, run) }
}

/** The glyph of the status row's state (iOS `SeerrSettingsView.symbol`; `person.crop.circle.badge.xmark` has no Lucide twin here: the person). */
private fun linkGlyph(state: LinkState): Glyph = when (state) {
    LinkState.SIGNED_IN -> Glyph.CheckmarkCircle
    LinkState.UNREACHABLE -> Glyph.WlanDisruption
    LinkState.DETECTING -> Glyph.Magnifier
    LinkState.FAILED, LinkState.MANUAL -> Glyph.Person
    LinkState.NEEDS_PASSWORD -> Glyph.Padlock
    LinkState.NEEDS_ADDRESS -> Glyph.Chain
}

/**
 * Mirrors `SeerrSettingsView`: the core's sign-in screen decides what shows (`SeerrSetupHost`). Automatic (the default): a status
 * row says how it went (the core's `SeerrLinkInfo`), plus the one field or button it needs. Manual: the address and the login.
 */
@Composable
fun SeerrSettingsPage(app: SwiftlyApplication, back: () -> Unit) {
    val host = rememberSeerrLinkHost(app)
    var address by remember { mutableStateOf("") }
    /** The Jellyfin name or the Seerr e-mail, whichever way is chosen. */
    var user by remember { mutableStateOf(app.username().takeIf { it != "?" }.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var modeRaw by remember { mutableStateOf(host.storedMode()) }
    /** "Erneut versuchen": counts up, the page opens again. */
    var retry by remember { mutableIntStateOf(0) }
    /** "Advanced": custom headers for a service in front of Seerr. They end up in the credentials, i.e. the vault. */
    val headers = rememberHeaderRow()
    val mode = seerrModeFromSetting(modeRaw)
    LaunchedEffect(modeRaw, retry, app.seerrServer()) { host.openLinked(mode); host.askAgain(mode) }
    val link = host.link
    val wide = LocalWide.current
    val edge = Theme.edgeSpacing
    val xl = SwiftlyTokens.Spacing.xl.dp

    SettingPage("Seerr", back) {
        // `formWidth`, centred in a wide window, at the start on the phone (iOS SeerrSettingsView `content`).
        Column(Modifier.fillMaxWidth().wrapContentWidth(if (wide) Alignment.CenterHorizontally else Alignment.Start).widthIn(max = Theme.formWidth)) {
            Text(translated("Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen."),
                 style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet,
                 modifier = Modifier.padding(horizontal = edge).padding(top = SwiftlyTokens.Spacing.sm.dp))

            // Until the first automatic attempt has ended the page says "Sucht Seerr…", never a half-way state.
            if (link != null && host.opened) {
                // Status: what the core found out, checked live.
                Spacer(Modifier.height(xl))
                SettingGroup(translated("Status")) {
                    ValueRow(linkGlyph(link.state), translated("Anmeldung"), value = link.status)
                    if (link.state == LinkState.UNREACHABLE || (link.mode == SeerrMode.AUTO && link.state == LinkState.FAILED)) {
                        SwiftlyRow(SwiftlyRowMode.Action, translated("Erneut versuchen"), icon = AppRow.icon(Glyph.Reload), look = AppRow.look,
                                   action = { retry++ })
                    }
                }
                // Why it did not work: a sentence under the row, not squeezed next to the value.
                link.detail?.let {
                    Text(it, style = Theme.footnote, color = Theme.fontQuiet,
                         modifier = Modifier.padding(horizontal = edge).padding(top = SwiftlyTokens.Spacing.sm.dp))
                }
                // Automatic mode asks only for what is missing: the address when no Seerr was found, the password when none is stored.
                if (link.mode == SeerrMode.AUTO && (link.asksAddress || link.asksPassword)) {
                    Column(Modifier.padding(horizontal = edge).padding(top = SwiftlyTokens.Spacing.md.dp),
                           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                        if (link.asksAddress) LoginField(address, { address = it }, Glyph.Chain, translated("seerr.example.de"), address = true)
                        // Nobody types a password for an address the page does not show.
                        if (link.asksPassword) link.address?.let { Text(it, style = Theme.body, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) }
                        if (link.asksPassword) LoginField(password, { password = it }, Glyph.Padlock, translated("Passwort"), secret = true)
                        host.info?.error?.let { Text(it, style = Theme.footnote, color = Theme.error) }
                        if ((!link.asksAddress || address.isNotEmpty()) && (!link.asksPassword || password.isNotEmpty())) {
                            LoginDock.Primary(translated("Anmelden")) { host.signInAuto(address, if (link.asksPassword) password else "") { password = ""; address = "" } }
                        }
                    }
                }
                Spacer(Modifier.height(xl))
                SettingGroup(translated("Modus")) {
                    link.modes.forEach { row ->
                        SwiftlyRow(SwiftlyRowMode.ListEntry, row.title, selected = link.mode == row.mode, look = AppRow.look,
                                   action = { modeRaw = seerrModeSetting(row.mode); host.storeMode(modeRaw) })
                    }
                }
            } else {
                Row(Modifier.padding(horizontal = edge).padding(top = xl), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                    SwiftlySpinner()
                    Text(translated("Sucht Seerr…"), style = Theme.body, color = Theme.fontQuiet)
                }
            }

            // Automatic mode is one status line, plus the one field or button it needs, and what is connected can be disconnected there too
            // (F-589). Not where the Engine answers itself: another address belongs to the manual mode.
            // Also while Seerr does not answer: what is stored can be disconnected all the same.
            val own = app.seerrConnected.value && !app.seerrAnsweredByEngine
            if (mode == SeerrMode.MANUAL || link != null && host.opened && !app.seerrAnsweredByEngine && (host.connected || own)) {
                if (host.connected || own) {
                    Spacer(Modifier.height(xl))
                    SettingGroup(translated("Verbunden")) {
                        ValueRow(Glyph.Chain, app.seerrAddress().orEmpty())
                        // Not "Sign out" but "Disconnect": on Seerr's side everything stays as it is.
                        if (app.seerrAnsweredByEngine) {
                            ValueRow(Glyph.Chain, translated("Adresse ändern")) { host.editAddress() }
                        } else {
                            ValueRow(Glyph.CrossCircle, translated("Verbindung trennen")) {
                                host.disconnectLinked { address = ""; password = "" }
                            }
                        }
                    }
                    if (mode == SeerrMode.MANUAL) Spacer(Modifier.height(xl))
                    if (mode == SeerrMode.MANUAL) SettingGroup(translated("Home")) {
                        ChoiceRow(Glyph.BellDot, translated("Ankunft-Hinweise anzeigen"), null, seerrArrivalOn(app)) {
                            seerrArrivalSet(app, it)
                        }
                    }
                } else {
                    SeerrSignInForm(host, address, { address = it }, user, { user = it }, password, { password = it }, headers, app.username().takeIf { it != "?" }.orEmpty())
                }
            }
            Spacer(Modifier.height(40.dp))
        }
    }
}

/** What the core's sign-in screen shows: loading, one sentence (not set up), or the form with the ways it offers (iOS `formSheet`). */
@Composable
private fun SeerrSignInForm(host: SeerrSetupHost, address: String, setAddress: (String) -> Unit, user: String, setUser: (String) -> Unit,
                            password: String, setPassword: (String) -> Unit, headers: SnapshotStateList<HeaderRow>, sessionName: String) {
    val edge = Theme.edgeSpacing
    val xl = SwiftlyTokens.Spacing.xl.dp
    val i = host.info
    if (i == null || !host.opened || host.working) {
        Row(Modifier.padding(horizontal = edge).padding(top = xl), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            SwiftlySpinner()
            Text(i?.busy.orEmpty(), style = Theme.body, color = Theme.fontQuiet)
        }
        return
    }
    if (i.entry == SetupEntry.NOT_SET_UP) {
        Text(i.notSetUp.orEmpty(), style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet,
             modifier = Modifier.padding(horizontal = edge).padding(top = xl))
        return
    }
    val methods = host.methodsOf(i)
    val chosen = methods.firstOrNull { it.method == host.method } ?: methods.firstOrNull()
    val ready = chosen != null && (i.entry != SetupEntry.ASK_ADDRESS || address.isNotEmpty()) &&
        (chosen.userLabel == null || user.isNotEmpty()) && (!chosen.passwordRequired || password.isNotEmpty())
    Column(Modifier.padding(top = xl)) {
        Column(Modifier.padding(horizontal = edge), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            // The address: asked once per server of the admin only. Everyone else sees it as a line.
            if (i.entry == SetupEntry.ASK_ADDRESS) {
                LoginField(address, setAddress, Glyph.Chain, translated("seerr.example.de"), address = true)
                AdvancedSection(headers)
            } else if (i.address != null) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(i.address.orEmpty(), style = Theme.body, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                         modifier = Modifier.weight(1f, fill = false))
                    Spacer(Modifier.width(12.dp))
                    if (i.canEditAddress) Text(translated("Adresse ändern"), style = Theme.body, color = Theme.font,
                                               modifier = Modifier.pressRow { host.editAddress() })
                }
            }
            // The ways the core offers, one row each with a tick on the chosen one (iOS `signInForm`).
            if (methods.size > 1) SettingGroup(translated("Anmelden")) {
                methods.forEach { m ->
                    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).pressRow {
                        host.method = m.method
                        // The Jellyfin name is the media server's; an e-mail is typed.
                        setUser(if (m.method == SignInMethod.JELLYFIN) sessionName else "")
                    }.padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                        Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) {
                            if (m.method == chosen?.method) Symbol(Glyph.Checkmark, 17.dp, color = Theme.font)
                        }
                        Text(m.title, style = Theme.body, color = Theme.font)
                    }
                }
            }
            if (chosen != null) {
                chosen.userLabel?.let { LoginField(user, setUser, Glyph.Person, it) }
                if (chosen.needsPassword) LoginField(password, setPassword, Glyph.Padlock, translated("Passwort"), secret = true)
            }
        }
        Column(Modifier.padding(horizontal = edge)) {
            // The sign-in failed, it is not waiting: `error`.
            i.error?.let { Text(it, style = Theme.footnote, color = Theme.error, modifier = Modifier.padding(top = SwiftlyTokens.Spacing.md.dp)) }
            // No disabled button: while nothing is entered there is nothing to do, and a gray button claims the opposite.
            if (ready) Box(Modifier.padding(top = SwiftlyTokens.Spacing.page.dp)) {
                LoginDock.Primary(translated("Anmelden")) { host.signIn(address, headers.asJson(), user, user, password) { setPassword("") } }
            }
            Text(translated("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr."), style = Theme.footnote, color = Theme.fontVeryQuiet,
                 modifier = Modifier.padding(top = SwiftlyTokens.Spacing.md.dp))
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
        val s = withContext(Dispatchers.IO) { app.seerr.ready().title(art, tmdb) }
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
        Column(Modifier.fillMaxSize().verticalScroll(scroll, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            // The page's frame stands from the first moment with what the tile knew (iOS `SeriesPageFrame`); a failure is a hint under it.
            Hero(i?.let { tmdbImage(it.backdrop ?: it.poster, 780) }, title, secondaryLine)
            when {
                i == null || i.load == TitleLoad.LOADING -> {}
                i.load != TitleLoad.CONTENT -> DisturbHint(app.seerrAddress(), null, retry = { retry++ })
                else -> {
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
                                PrimaryKind.BUSY -> PrimaryButton(i.primary.text, released = false) {}
                                PrimaryKind.REQUESTED -> PlayButton(Glyph.Checkmark, i.primary.text, an = false, main = true) {}
                                PrimaryKind.LOCKED -> Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                                    PrimaryButton(i.primary.text, released = false) {}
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
                                if (menu && sc != null) app.sheet.value = SheetRequest(translated("Staffel wählen"), emptyList(), null, content = { close ->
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
            Spacer(Modifier.navigationBarsPadding().height(32.dp))
        }
        }
    }
}

/** The cast rail (iOS `SeerrDetailView.cast`): TMDB's heads, twelve at most; a tap opens the person page. */
@Composable
private fun SeerrCast(i: SeerrTitleInfo, open: (Destination) -> Unit) {
    if (i.cast.isNotEmpty()) Segment(translated("Besetzung"), SwiftlyTokens.Spacing.md.dp) {
        tilesWithKey(i.cast.take(12), { it.name + it.role }) { p -> CastTile(WithAct(p.name, p.name, p.role, tmdbImage(p.image, 185))) { open(seerrPersonTarget(p, i.title)) } }
    }
}

/** "Ähnliche Titel" (iOS `SeerrDetailView.similarRail`). */
@Composable
private fun SeerrSimilar(app: SwiftlyApplication, i: SeerrTitleInfo, open: (Destination) -> Unit) {
    val run = rememberCoroutineScope()
    val wide = LocalWide.current
    if (i.similar.isNotEmpty()) Segment(translated("Ähnliche Titel"), Theme.tileSpacing) {
        tilesWithKey(i.similar, { it.key }) { t -> SeerrCardTile(t, Modifier.width(Theme.railsWidth(wide))) { run.launch { openSeerrCard(app, t, open) } } }
    }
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
